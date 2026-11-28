//! Tauri shell: exposes fathom-core to the web UI as commands.
//!
//! On the Fathom image the window runs full-screen under the `cage` kiosk
//! compositor (FATHOM_KIOSK=1). Off the image, FATHOM_SAMPLE=1 serves the
//! sample machine so the UI can be developed on any OS.

use fathom_core::model::Snapshot;
use tauri::Manager;

/// True when the app should serve sample data instead of reading hardware.
fn use_sample() -> bool {
    std::env::var("FATHOM_SAMPLE").is_ok_and(|v| v == "1") || !cfg!(target_os = "linux")
}

/// Full hardware read. Runs on a worker thread so the UI never blocks.
#[tauri::command]
async fn get_snapshot() -> Snapshot {
    tauri::async_runtime::spawn_blocking(|| {
        if use_sample() {
            fathom_core::sample::snapshot()
        } else {
            fathom_core::snapshot()
        }
    })
    .await
    .unwrap_or_else(|_| fathom_core::sample::snapshot())
}

fn kiosk() -> bool {
    std::env::var("FATHOM_KIOSK").is_ok_and(|v| v == "1")
}

#[derive(serde::Serialize)]
struct AppInfo {
    version: &'static str,
    kiosk: bool,
    sample: bool,
}

/// Lets the UI pick defaults (e.g. dark theme in the kiosk) and label sample data.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo { version: env!("CARGO_PKG_VERSION"), kiosk: kiosk(), sample: use_sample() }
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

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_snapshot, app_info, power])
        .setup(|app| {
            if kiosk() {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_fullscreen(true);
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Fathom");
}
