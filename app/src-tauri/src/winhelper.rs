//! Fathom for Windows: reading this PC live through the sensor helper.
//!
//! `fathom-sensors.exe` (windows/fathom-sensors, built by CI on
//! LibreHardwareMonitor) is embedded in Fathom.exe so the portable exe works
//! on its own. On first use it is written to Fathom's local app-data folder
//! (once per helper build), then:
//!   - `snapshot` gives the full hardware report (fathom_core::winlive turns
//!     it into the same Snapshot the stick produces);
//!   - `watch` runs in the background printing one sensor frame per second;
//!     get_sensors returns the newest one;
//!   - `install-pawnio` is the one-click install of the sensor-chip driver.
//!
//! Builds without the helper (Linux, or a Windows build without
//! FATHOM_SENSORS_EXE) compile to stubs: Fathom for Windows then shows saved
//! results only, as in 1.1.

use fathom_core::model::{SensorFrame, Snapshot};
use fathom_core::winlive::{PawnIoInstall, PawnIoStatus};

/// True when this build can read the PC it runs on.
pub fn available() -> bool {
    imp::AVAILABLE
}

pub fn snapshot(app: &tauri::AppHandle) -> Result<Snapshot, String> {
    imp::snapshot(app)
}

/// The newest live frame (starts the watcher on first call).
pub fn sensors(app: &tauri::AppHandle) -> SensorFrame {
    imp::sensors(app)
}

#[tauri::command(async)]
pub fn pawnio_status(app: tauri::AppHandle) -> Result<PawnIoStatus, String> {
    imp::pawnio_status(&app)
}

/// Download PawnIO's signed installer from its official release page, check
/// the signature, install. The watcher restarts so the new readings appear.
#[tauri::command(async)]
pub fn pawnio_install(app: tauri::AppHandle) -> Result<PawnIoInstall, String> {
    imp::pawnio_install(&app)
}

#[cfg(all(windows, fathom_helper))]
mod imp {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex, OnceLock};
    use tauri::Manager;

    use fathom_core::winlive::{frame_from, snapshot_from, HelperFrame, HelperSnapshot};

    pub const AVAILABLE: bool = true;

    static HELPER: &[u8] = include_bytes!(env!("FATHOM_SENSORS_PATH"));
    /// No console window flashing up for the helper.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// Write the embedded helper out once; the name carries its size and a
    /// hash so a newer Fathom never runs an older helper.
    fn exe(app: &tauri::AppHandle) -> Result<PathBuf, String> {
        static PATH: OnceLock<PathBuf> = OnceLock::new();
        if let Some(p) = PATH.get() {
            return Ok(p.clone());
        }
        let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let hash = HELPER.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        let path = dir.join(format!("fathom-sensors-{:016x}.exe", hash));
        let fresh = std::fs::metadata(&path).is_ok_and(|m| m.len() == HELPER.len() as u64);
        if !fresh {
            let part = path.with_extension("part");
            std::fs::write(&part, HELPER).map_err(|e| format!("Could not write the sensor helper: {e}"))?;
            std::fs::rename(&part, &path).map_err(|e| format!("Could not place the sensor helper: {e}"))?;
            // Older helpers from earlier Fathom versions.
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with("fathom-sensors-") && e.path() != path {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
        Ok(PATH.get_or_init(|| path).clone())
    }

    fn run(app: &tauri::AppHandle, mode: &str) -> Result<String, String> {
        let out = Command::new(exe(app)?)
            .arg(mode)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("The sensor helper did not start: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("The sensor helper failed: {}", err.lines().last().unwrap_or("no details")));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn snapshot(app: &tauri::AppHandle) -> Result<Snapshot, String> {
        let text = run(app, "snapshot")?;
        let h: HelperSnapshot = serde_json::from_str(text.trim()).map_err(|e| format!("Unreadable helper report: {e}"))?;
        Ok(snapshot_from(&h))
    }

    /// The background `watch` process and its newest frame.
    #[derive(Default)]
    struct Watcher {
        child: Option<Child>,
        latest: Arc<Mutex<Option<HelperFrame>>>,
    }

    fn watcher() -> &'static Mutex<Watcher> {
        static W: OnceLock<Mutex<Watcher>> = OnceLock::new();
        W.get_or_init(Default::default)
    }

    /// Start (or restart, if it exited) the watch process.
    fn ensure_watching(app: &tauri::AppHandle, w: &mut Watcher) {
        if let Some(c) = w.child.as_mut() {
            if matches!(c.try_wait(), Ok(None)) {
                return;
            }
        }
        let Ok(path) = exe(app) else { return };
        let Ok(mut child) = Command::new(path)
            .arg("watch")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        if let Some(out) = child.stdout.take() {
            let latest = w.latest.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if let Ok(f) = serde_json::from_str::<HelperFrame>(&line) {
                        *latest.lock().unwrap_or_else(|p| p.into_inner()) = Some(f);
                    }
                }
            });
        }
        w.child = Some(child);
    }

    pub fn sensors(app: &tauri::AppHandle) -> SensorFrame {
        let mut w = watcher().lock().unwrap_or_else(|p| p.into_inner());
        ensure_watching(app, &mut w);
        let latest = w.latest.lock().unwrap_or_else(|p| p.into_inner());
        latest.as_ref().map(frame_from).unwrap_or_default()
    }

    /// Stop the watcher (it restarts on the next get_sensors), so a freshly
    /// installed driver is picked up.
    fn restart_watcher() {
        let mut w = watcher().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(mut c) = w.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn pawnio_status(app: &tauri::AppHandle) -> Result<PawnIoStatus, String> {
        serde_json::from_str(run(app, "pawnio-status")?.trim()).map_err(|e| e.to_string())
    }

    pub fn pawnio_install(app: &tauri::AppHandle) -> Result<PawnIoInstall, String> {
        let r: PawnIoInstall = serde_json::from_str(run(app, "install-pawnio")?.trim()).map_err(|e| e.to_string())?;
        if r.ok {
            restart_watcher();
        }
        Ok(r)
    }

    /// Fathom is closing: do not leave the watcher running.
    pub fn shutdown() {
        restart_watcher();
    }
}

#[cfg(not(all(windows, fathom_helper)))]
mod imp {
    use super::*;

    pub const AVAILABLE: bool = false;
    const NONE: &str = "Reading this PC live needs Fathom for Windows.";

    pub fn snapshot(_: &tauri::AppHandle) -> Result<Snapshot, String> {
        Err(NONE.into())
    }
    pub fn sensors(_: &tauri::AppHandle) -> SensorFrame {
        SensorFrame::default()
    }
    pub fn pawnio_status(_: &tauri::AppHandle) -> Result<PawnIoStatus, String> {
        Err(NONE.into())
    }
    pub fn pawnio_install(_: &tauri::AppHandle) -> Result<PawnIoInstall, String> {
        Err(NONE.into())
    }
    pub fn shutdown() {}
}

pub fn shutdown() {
    imp::shutdown()
}
