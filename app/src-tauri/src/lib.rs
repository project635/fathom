//! Tauri shell: exposes fathom-core to the web UI as commands.
//!
//! On the Fathom image the window runs full-screen under the `cage` kiosk
//! compositor (FATHOM_KIOSK=1). Off the image, FATHOM_SAMPLE=1 serves the
//! sample machine so the UI can be developed on any OS.

use std::sync::Mutex;

mod lockgate;
mod tools;
mod viewer;
mod winhelper;

use fathom_core::model::{SensorFrame, Snapshot};
use fathom_core::sensors::Sampler;
use tauri::Manager;

/// True when the app should serve sample data instead of reading hardware.
fn use_sample() -> bool {
    std::env::var("FATHOM_SAMPLE").is_ok_and(|v| v == "1")
}

/// Full hardware read. Runs on a worker thread so the UI never blocks.
/// In viewer mode: the newest saved hardware record (an error if none).
#[tauri::command]
async fn get_snapshot(app: tauri::AppHandle) -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if use_sample() {
            Ok(fathom_core::sample::snapshot())
        } else if viewer::active() && winhelper::available() {
            // Fathom for Windows: this PC, live. Saved records open from Saved results.
            winhelper::snapshot(&app)
        } else if viewer::active() {
            viewer::newest_snapshot(&app.state::<viewer::ViewerState>())
                .ok_or_else(|| "No saved hardware record yet.".to_string())
        } else {
            Ok(read_hardware())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Prefer fathomd (privileged: memory modules, SPD, SMART, serials); fall
/// back to an unprivileged in-process read and say so in the notes.
#[cfg(target_os = "linux")]
fn read_hardware() -> Snapshot {
    let socket = std::env::var("FATHOM_SOCKET").unwrap_or_else(|_| fathom_core::service::SOCKET.to_string());
    match fathom_core::service::request_snapshot(&socket) {
        Ok(s) => s,
        Err(e) => {
            let mut s = fathom_core::snapshot();
            s.notes.push(fathom_core::model::Note {
                area: "service".into(),
                message: format!("{e}. Showing what can be read without it."),
            });
            s
        }
    }
}

/// Off Linux there is no hardware reader; `use_sample()` is always true there.
#[cfg(not(target_os = "linux"))]
fn read_hardware() -> Snapshot {
    fathom_core::sample::snapshot()
}

/// One live sensor frame, polled by the UI every second.
#[tauri::command(async)]
fn get_sensors(app: tauri::AppHandle, sampler: tauri::State<'_, Mutex<Sampler>>) -> SensorFrame {
    if use_sample() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        return fathom_core::sample::sensors_at(now);
    }
    if viewer::active() {
        // Fathom for Windows reads this PC through the helper; a build
        // without it has nothing live (the UI shows a saved record's readings).
        return winhelper::sensors(&app);
    }
    if let Some(f) = sensors_from_service() {
        return f;
    }
    // No service: sample in-process (no RAPL power without root).
    let mut s = sampler.lock().unwrap_or_else(|p| p.into_inner());
    s.sample(&fathom_core::root::Root::live())
}

#[cfg(target_os = "linux")]
fn sensors_from_service() -> Option<SensorFrame> {
    let socket = std::env::var("FATHOM_SOCKET").unwrap_or_else(|_| fathom_core::service::SOCKET.to_string());
    fathom_core::service::request_sensors(&socket).ok()
}

#[cfg(not(target_os = "linux"))]
fn sensors_from_service() -> Option<SensorFrame> {
    None
}

/// Queue the Fathom driver key for enrollment (Graphics page). fathomd does
/// the work as root; the person confirms it on the firmware's blue screen.
#[tauri::command(async)]
fn enroll_driver_key() -> Result<fathom_core::model::KeyState, String> {
    if use_sample() || !kiosk() {
        return Err("The driver key can only be set up from the Fathom USB stick.".into());
    }
    enroll_via_service()
}

#[cfg(target_os = "linux")]
fn enroll_via_service() -> Result<fathom_core::model::KeyState, String> {
    let socket = std::env::var("FATHOM_SOCKET").unwrap_or_else(|_| fathom_core::service::SOCKET.to_string());
    fathom_core::service::request_enroll_key(&socket)
}

#[cfg(not(target_os = "linux"))]
fn enroll_via_service() -> Result<fathom_core::model::KeyState, String> {
    Err("Only available on the Fathom USB stick.".into())
}

// --- Benchmarks: fathomd runs them (as root, in a child process) --------------

/// Start benchmarks: ["all"], a group (["memory"]) or test ids (["cpu.aes"]).
#[tauri::command(async)]
fn bench_start(tests: Vec<String>) -> Result<(), String> {
    with_service(|s| fathom_core::service::request_bench_start(s, &tests))
}

#[tauri::command(async)]
fn bench_status() -> Result<fathom_core::bench::model::BenchStatus, String> {
    if viewer::active() {
        return Ok(Default::default()); // nothing runs in Fathom for Windows
    }
    with_service(fathom_core::service::request_bench_status)
}

#[tauri::command(async)]
fn bench_cancel() -> Result<(), String> {
    with_service(fathom_core::service::request_bench_cancel)
}

/// Saved runs from FATHOM-DATA (sample runs off the image).
#[tauri::command(async)]
fn bench_history(app: tauri::AppHandle) -> Result<Vec<fathom_core::bench::model::BenchRun>, String> {
    if use_sample() {
        return Ok(fathom_core::sample::bench_runs());
    }
    if viewer::active() {
        return Ok(viewer::bench_runs(&app.state::<viewer::ViewerState>()));
    }
    with_service(fathom_core::service::request_bench_history)
}

// --- Stability test (fathomd runs it in a child process) -------------------------

#[tauri::command(async)]
fn stress_start(parts: Vec<fathom_core::stress::model::StressPart>, minutes: u32) -> Result<(), String> {
    with_service(|s| fathom_core::service::request_stress_start(s, &parts, minutes))
}

#[tauri::command(async)]
fn stress_status() -> Result<fathom_core::stress::model::StressStatus, String> {
    if viewer::active() {
        return Ok(Default::default()); // nothing runs in Fathom for Windows
    }
    with_service(fathom_core::service::request_stress_status)
}

#[tauri::command(async)]
fn stress_stop() -> Result<(), String> {
    with_service(fathom_core::service::request_stress_stop)
}

/// The newest saved run (a sample run off the image).
#[tauri::command(async)]
fn stress_last(app: tauri::AppHandle) -> Result<Option<fathom_core::stress::model::StressRun>, String> {
    if use_sample() {
        return Ok(Some(fathom_core::sample::stress_run()));
    }
    if viewer::active() {
        return Ok(viewer::newest_stability(&app.state::<viewer::ViewerState>()));
    }
    with_service(fathom_core::service::request_stress_last)
}

// --- Full checkup and reports -----------------------------------------------------

#[tauri::command(async)]
fn checkup_start(kind: String, serials: bool) -> Result<(), String> {
    with_service(|s| fathom_core::service::request_checkup_start(s, &kind, serials))
}

#[tauri::command(async)]
fn checkup_status() -> Result<fathom_core::report::CheckupStatus, String> {
    if viewer::active() {
        return Ok(Default::default()); // nothing runs in Fathom for Windows
    }
    with_service(fathom_core::service::request_checkup_status)
}

#[tauri::command(async)]
fn checkup_stop() -> Result<(), String> {
    with_service(fathom_core::service::request_checkup_stop)
}

#[tauri::command(async)]
fn report_save(serials: bool) -> Result<fathom_core::report::ReportSummary, String> {
    with_service(|s| fathom_core::service::request_report_save(s, serials))
}

#[tauri::command(async)]
fn report_list() -> Result<Vec<fathom_core::report::ReportSummary>, String> {
    if use_sample() || viewer::active() {
        return Ok(Vec::new());
    }
    with_service(fathom_core::service::request_report_list)
}

#[tauri::command(async)]
fn report_html(name: String) -> Result<String, String> {
    with_service(|s| fathom_core::service::request_report_html(s, &name))
}

/// Free space on the stick's FATHOM-DATA (fathomd reads it; None off the stick).
#[tauri::command(async)]
fn stick_space() -> Option<fathom_core::library::Space> {
    if use_sample() || viewer::active() {
        return None;
    }
    with_service(fathom_core::service::request_space).ok().flatten()
}

#[cfg(target_os = "linux")]
fn with_service<T>(f: impl FnOnce(&str) -> Result<T, String>) -> Result<T, String> {
    if use_sample() || viewer::active() {
        return Err("Benchmarks run on the Fathom USB stick.".into());
    }
    let socket = std::env::var("FATHOM_SOCKET").unwrap_or_else(|_| fathom_core::service::SOCKET.to_string());
    f(&socket)
}

#[cfg(not(target_os = "linux"))]
fn with_service<T>(_f: impl FnOnce(&str) -> Result<T, String>) -> Result<T, String> {
    Err("Benchmarks run on the Fathom USB stick.".into())
}

fn kiosk() -> bool {
    std::env::var("FATHOM_KIOSK").is_ok_and(|v| v == "1")
}

#[derive(serde::Serialize)]
struct AppInfo {
    version: &'static str,
    kiosk: bool,
    sample: bool,
    /// Running inside Windows: no tests; saved results plus, with the
    /// helper, this PC live.
    viewer: bool,
    /// Fathom for Windows can read this PC live (sensor helper embedded).
    live: bool,
}

/// Lets the UI pick defaults (e.g. dark theme in the kiosk) and label sample data.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        kiosk: kiosk(),
        sample: use_sample(),
        viewer: viewer::active() && !use_sample(),
        live: viewer::active() && !use_sample() && winhelper::available(),
    }
}

/// Power actions for the kiosk (there is no desktop to log out to).
#[tauri::command]
fn power(action: String) -> Result<(), String> {
    if !kiosk() {
        return Err("Power controls are only available on the Fathom USB image.".into());
    }
    let verb = match action.as_str() {
        "reboot" => "reboot",
        "poweroff" => "poweroff",
        other => return Err(format!("unknown power action {other:?}")),
    };
    std::process::Command::new("systemctl")
        .arg(verb)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Commands the unlock screen needs; everything else waits for the unlock.
const OPEN_WHILE_LOCKED: [&str; 4] = ["app_info", "lock_status", "lock_unlock", "power"];

pub fn run() {
    let handler: Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
            get_snapshot,
            get_sensors,
            app_info,
            power,
            enroll_driver_key,
            bench_start,
            bench_status,
            bench_cancel,
            bench_history,
            stress_start,
            stress_status,
            stress_stop,
            stress_last,
            checkup_start,
            checkup_status,
            checkup_stop,
            report_save,
            report_list,
            report_html,
            stick_space,
            viewer::library_list,
            viewer::library_move,
            viewer::library_snapshot,
            viewer::library_stability,
            viewer::library_report_html,
            viewer::choose_pc_folder,
            viewer::open_pc_folder,
            viewer::hivewright_path,
            viewer::hivewright_launch,
            winhelper::pawnio_status,
            winhelper::pawnio_install,
            tools::drives_list,
            tools::drive_mount,
            tools::drive_unmount,
            tools::drive_unlock,
            tools::drive_lock,
            tools::term_open,
            tools::term_write,
            tools::term_resize,
            tools::term_close,
            tools::hw_open,
            tools::hw_close,
            tools::hw_current,
            tools::hw_scan,
            tools::hw_clean,
            tools::hw_tweaks,
            tools::hw_tweak_apply,
            tools::hw_admin_status,
            tools::hw_admin_set,
            tools::hw_editor_roots,
            tools::hw_editor_key,
            tools::hw_editor_change,
            tools::hw_undo_list,
            tools::hw_undo,
            lockgate::lock_status,
            lockgate::lock_unlock,
            lockgate::lock_now,
            lockgate::lock_pair_start,
            lockgate::lock_pair_finish,
            lockgate::lock_change_pin,
            lockgate::lock_new_recovery,
            lockgate::lock_disable
        ]);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(Sampler::new()))
        .manage(tools::Tools::default())
        .manage(lockgate::Gate::default())
        .invoke_handler(move |invoke| {
            // The lock: while it is locked, only what the unlock screen
            // needs gets through.
            let cmd = invoke.message.command();
            if !OPEN_WHILE_LOCKED.contains(&cmd) {
                let app = invoke.message.webview().app_handle().clone();
                if let Err(e) = lockgate::require(&app) {
                    invoke.resolver.reject(e);
                    return true;
                }
            }
            handler(invoke)
        })
        .setup(|app| {
            app.manage(viewer::ViewerState::load(app.handle()));
            if kiosk() {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_fullscreen(true);
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running Fathom")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                winhelper::shutdown();
            }
        });
}
