//! Fathom's signed drivers: what loaded at boot, and the Secure Boot key.
//!
//! `fathom-drivers.service` (image/rootfs/usr/lib/fathom/drivers-select.sh)
//! records its choices in /run/fathom-drivers/; the key state comes from
//! `mokutil`. Enrolling the key is the one action in Fathom that writes
//! anything outside FATHOM-DATA: it queues the certificate in the firmware's
//! Machine Owner Key list, and the person confirms it on the next restart.

use std::process::Command;

use crate::model::{DriverStatus, GpuDriverChoice, KeyState, SensorDriver, SensorDriverState};
use crate::root::Root;

/// The public half of the Fathom driver key, shipped on the image.
pub const CERT: &str = "/usr/share/fathom/fathom-mok.der";
/// Versions of the drivers built into the image (written by image/drivers.sh).
const DRIVERS_ENV: &str = "/usr/share/fathom/drivers.env";
const STATE_DIR: &str = "/run/fathom-drivers";
/// The password the person types once on the firmware's blue key screen.
/// Not a secret: it only confirms that someone at the keyboard wants the key.
pub const ENROLL_PASSWORD: &str = "fathom";

/// Driver status, or None when this is not a Fathom image with its drivers.
/// `secure_boot` comes from the OS collector; `key` overrides the mokutil
/// lookup (tests and fixtures pass it, the live system passes None).
pub fn collect(
    root: &Root,
    secure_boot: Option<bool>,
    key: Option<KeyState>,
) -> Option<DriverStatus> {
    let env = root.read(DRIVERS_ENV).ok()?;
    let nvidia_version = env
        .lines()
        .find_map(|l| l.strip_prefix("FATHOM_NVIDIA_VERSION="))
        .map(str::to_string);

    let gpu = root
        .value(&format!("{STATE_DIR}/gpu"))
        .and_then(|v| parse_gpu(&v));
    let sensors: Vec<SensorDriver> = root
        .read(&format!("{STATE_DIR}/sensors"))
        .map(|t| t.lines().filter_map(parse_sensor_line).collect())
        .unwrap_or_default();

    let key = if secure_boot != Some(true) {
        KeyState::NotNeeded
    } else {
        key.unwrap_or_else(|| {
            if root.is_live() {
                key_state_live()
            } else {
                KeyState::Unknown
            }
        })
    };
    let refused = gpu == Some(GpuDriverChoice::Key)
        || sensors.iter().any(|s| {
            matches!(
                s.state,
                SensorDriverState::KernelDriver | SensorDriverState::Refused
            )
        });
    Some(DriverStatus {
        nvidia_version,
        key,
        gpu,
        sensors,
        key_would_help: refused && key == KeyState::NotEnrolled,
    })
}

/// drivers-select.sh writes one word; "none" means there is no NVIDIA card.
fn parse_gpu(word: &str) -> Option<GpuDriverChoice> {
    Some(match word {
        "nvidia" => GpuDriverChoice::Nvidia,
        "disabled" => GpuDriverChoice::Disabled,
        "key" => GpuDriverChoice::Key,
        "unsupported" => GpuDriverChoice::Unsupported,
        "failed" => GpuDriverChoice::Failed,
        _ => return None,
    })
}

/// "<module> <loaded|absent|kernel-driver|refused>"
fn parse_sensor_line(line: &str) -> Option<SensorDriver> {
    let (module, state) = line.trim().split_once(' ')?;
    let state = match state.trim() {
        "loaded" => SensorDriverState::Loaded,
        "absent" => SensorDriverState::Absent,
        "kernel-driver" => SensorDriverState::KernelDriver,
        "refused" => SensorDriverState::Refused,
        _ => return None,
    };
    Some(SensorDriver {
        module: module.to_string(),
        state,
    })
}

fn key_state_live() -> KeyState {
    match Command::new("mokutil").args(["--test-key", CERT]).output() {
        Ok(out) => parse_test_key(&format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )),
        Err(_) => KeyState::Unknown,
    }
}

/// Read `mokutil --test-key` output (mokutil 0.6/0.7 wording).
pub fn parse_test_key(out: &str) -> KeyState {
    if out.contains("already in the enrollment request") {
        KeyState::Pending
    } else if out.contains("is already enrolled")
        || out.contains("already in the built-in trusted keyring")
    {
        KeyState::Enrolled
    } else if out.contains("is not enrolled") {
        KeyState::NotEnrolled
    } else {
        KeyState::Unknown
    }
}

/// Queue the Fathom key for enrollment. The firmware shows a blue "MOK
/// management" screen on the next restart; choosing Enroll MOK and typing
/// ENROLL_PASSWORD finishes it. Live system only, run as root (fathomd).
pub fn enroll_key() -> Result<KeyState, String> {
    match key_state_live() {
        KeyState::NotEnrolled => {}
        KeyState::Unknown => return Err("Could not read this PC's Secure Boot key list.".into()),
        done => return Ok(done),
    }
    // mokutil reads the password as a hash from a file, so nothing prompts.
    let hash = Command::new("mokutil")
        .arg(format!("--generate-hash={ENROLL_PASSWORD}"))
        .output()
        .map_err(|e| format!("mokutil is not available ({e})"))?;
    if !hash.status.success() || hash.stdout.is_empty() {
        return Err(format!(
            "Could not prepare the key ({})",
            String::from_utf8_lossy(&hash.stderr).trim()
        ));
    }
    let file = std::env::temp_dir().join(format!("fathom-mok-{}.hash", std::process::id()));
    std::fs::write(&file, &hash.stdout).map_err(|e| e.to_string())?;
    let import = Command::new("mokutil")
        .args(["--import", CERT, "--hash-file"])
        .arg(&file)
        .output();
    let _ = std::fs::remove_file(&file);
    let import = import.map_err(|e| e.to_string())?;
    if !import.status.success() {
        let why = format!(
            "{}{}",
            String::from_utf8_lossy(&import.stdout),
            String::from_utf8_lossy(&import.stderr)
        );
        return Err(format!(
            "The firmware did not accept the key request ({})",
            why.trim()
        ));
    }
    // Confirm the request is really queued before telling the person to restart.
    match key_state_live() {
        KeyState::Pending | KeyState::Enrolled => Ok(KeyState::Pending),
        other => Err(format!("The key request was not saved (state: {other:?}).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(d: &tempfile::TempDir, rel: &str, text: &str) {
        let f = d.path().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    /// A Fathom image root after drivers-select.sh has run.
    fn fixture(gpu: Option<&str>, sensors: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        write(
            &d,
            "usr/share/fathom/drivers.env",
            "FATHOM_KVER=7.3.4+deb13-amd64\nFATHOM_NVIDIA_VERSION=620.70.10-1\n",
        );
        if let Some(g) = gpu {
            write(&d, "run/fathom-drivers/gpu", &format!("{g}\n"));
        }
        write(&d, "run/fathom-drivers/sensors", sensors);
        d
    }

    #[test]
    fn test_key_wording() {
        let f = "/usr/share/fathom/fathom-mok.der";
        assert_eq!(
            parse_test_key(&format!("{f} is already enrolled\n")),
            KeyState::Enrolled
        );
        assert_eq!(
            parse_test_key(&format!("{f} is not enrolled\n")),
            KeyState::NotEnrolled
        );
        assert_eq!(
            parse_test_key(&format!("{f} is already in the enrollment request\n")),
            KeyState::Pending
        );
        assert_eq!(
            parse_test_key("EFI variables are not supported on this system\n"),
            KeyState::Unknown
        );
    }

    #[test]
    fn refused_nvidia_driver_asks_for_the_key() {
        let d = fixture(Some("key"), "it87 absent\nnct6687 absent\n");
        let s = collect(&Root::at(d.path()), Some(true), Some(KeyState::NotEnrolled)).unwrap();
        assert_eq!(s.nvidia_version.as_deref(), Some("620.70.10-1"));
        assert_eq!(s.gpu, Some(GpuDriverChoice::Key));
        assert_eq!(s.sensors.len(), 2);
        assert!(s.key_would_help);
    }

    #[test]
    fn refused_sensor_driver_also_asks_for_the_key() {
        let d = fixture(None, "it87 kernel-driver\nnct6687 absent\n");
        let s = collect(&Root::at(d.path()), Some(true), Some(KeyState::NotEnrolled)).unwrap();
        assert_eq!(s.gpu, None);
        assert_eq!(s.sensors[0].state, SensorDriverState::KernelDriver);
        assert!(s.key_would_help);
    }

    #[test]
    fn nothing_to_unlock_on_a_vm() {
        let d = fixture(Some("none"), "it87 absent\nnct6687 absent\n");
        let s = collect(&Root::at(d.path()), Some(true), Some(KeyState::NotEnrolled)).unwrap();
        assert_eq!(s.gpu, None);
        assert!(!s.key_would_help);
    }

    #[test]
    fn secure_boot_off_needs_no_key() {
        let d = fixture(Some("nvidia"), "nct6687 loaded\n");
        let s = collect(&Root::at(d.path()), Some(false), None).unwrap();
        assert_eq!(s.key, KeyState::NotNeeded);
        assert_eq!(s.gpu, Some(GpuDriverChoice::Nvidia));
        assert!(!s.key_would_help);
    }

    #[test]
    fn not_a_fathom_image() {
        let d = tempfile::tempdir().unwrap();
        assert!(collect(&Root::at(d.path()), Some(true), None).is_none());
    }
}
