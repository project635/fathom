//! Running environment: kernel, distro, firmware boot mode and Secure Boot.

use crate::model::{BootMode, OsInfo};
use crate::root::Root;

/// EFI global-variable GUID that holds `SecureBoot`.
const SECURE_BOOT_VAR: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";

pub fn collect(root: &Root) -> OsInfo {
    let uefi = root.exists("/sys/firmware/efi");
    OsInfo {
        distro: root
            .read("/etc/os-release")
            .ok()
            .and_then(|t| pretty_name(&t)),
        kernel_release: root.value("/proc/sys/kernel/osrelease"),
        kernel_version: root.value("/proc/sys/kernel/version"),
        hostname: root.value("/proc/sys/kernel/hostname"),
        boot_mode: Some(if uefi {
            BootMode::Uefi
        } else {
            BootMode::Legacy
        }),
        secure_boot: if uefi { secure_boot(root) } else { None },
        uptime_secs: root
            .read("/proc/uptime")
            .ok()
            .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
            .map(|s| s as u64),
    }
}

/// efivarfs files are 4 attribute bytes followed by the value; SecureBoot is
/// a single byte (1 = enforcing).
fn secure_boot(root: &Root) -> Option<bool> {
    let bytes = root.read_bytes(SECURE_BOOT_VAR).ok()?;
    bytes.get(4).map(|b| *b == 1)
}

fn pretty_name(os_release: &str) -> Option<String> {
    os_release.lines().find_map(|l| {
        let v = l.strip_prefix("PRETTY_NAME=")?;
        Some(v.trim().trim_matches('"').to_string())
    })
}
