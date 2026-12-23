//! The built-in Administrator account (RID 500), offline.
//!
//! Windows disables this account by default. It is enabled/disabled by a flag
//! in the SAM hive, not by a normal registry value, so it is not a catalog
//! tweak: the Tweaks page shows it as its own card. We clear or set the
//! ACB_DISABLED bit in the account's binary "F" value — the same thing
//! `net user Administrator /active:yes` does on a running Windows, and what
//! chntpw does offline (libntfs tools read the ACB flags at this offset).
//!
//! The edit goes through the normal `ChangeSet`, so the SAM hive is backed up
//! to FATHOM-DATA and the change shows up in the Undo Center like any other.

use serde::Serialize;

use super::hivex::{reg, RawValue};
use super::journal::ChangeSet;
use super::windows::{RegLoc, Registry, Root};
use std::path::Path;

/// The built-in Administrator (RID 500 = 0x1F4) under the SAM hive. In Windows
/// this is HKLM\SAM\SAM\Domains\Account\Users\000001F4; the first "SAM" is the
/// hive file, the rest is the path inside it.
const RID500_KEY: &str = r"SAM\SAM\Domains\Account\Users\000001F4";
/// Account names live here, each a subkey whose default value's *type* is the RID.
const NAMES_KEY: &str = r"SAM\SAM\Domains\Account\Users\Names";
/// RID of the built-in Administrator.
const ADMIN_RID: u32 = 0x1F4;

/// Offset of the account-control flags (a little-endian u16) within the "F"
/// value, and the "account disabled" bit. Stable across Windows versions;
/// the same offset chntpw uses.
const F_FLAGS_OFFSET: usize = 0x38;
const ACB_DISABLED: u16 = 0x0001;

fn rid500() -> RegLoc {
    RegLoc::new(Root::HKLM, RID500_KEY)
}

/// State of the built-in Administrator account for the UI.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct AdminAccount {
    /// The account exists in this Windows' SAM (it always should).
    pub present: bool,
    /// The account is enabled (can be used to sign in).
    pub enabled: bool,
    /// Its current name — usually "Administrator", but it can be renamed.
    pub name: String,
}

/// Read the "F" value's account-control flags, if the account is present.
fn flags(reg: &mut Registry) -> Option<(RawValue, u16)> {
    let f = reg.value(&rid500(), "F", None)?;
    let bytes = f.data.get(F_FLAGS_OFFSET..F_FLAGS_OFFSET + 2)?;
    let flags = u16::from_le_bytes([bytes[0], bytes[1]]);
    Some((f, flags))
}

/// The built-in Administrator's current name. The account's name is the subkey
/// under Names whose default value is typed with the account's RID; fall back
/// to "Administrator" when it can't be read (e.g. a minimal test hive).
fn admin_name(reg: &mut Registry) -> String {
    let names = RegLoc::new(Root::HKLM, NAMES_KEY);
    for sub in reg.subkeys(&names, None) {
        if let Some(v) = reg.value(&names.child(&sub), "", None) {
            if v.kind == ADMIN_RID {
                return sub;
            }
        }
    }
    "Administrator".to_string()
}

/// Current state of the built-in Administrator account.
pub fn read(reg: &mut Registry) -> AdminAccount {
    match flags(reg) {
        Some((_, f)) => AdminAccount { present: true, enabled: f & ACB_DISABLED == 0, name: admin_name(reg) },
        None => AdminAccount { present: false, enabled: false, name: "Administrator".to_string() },
    }
}

/// Enable or disable the built-in Administrator account. Returns the undo
/// session id, or `None` when it was already in the requested state.
pub fn set_enabled(reg: &mut Registry, data: &Path, uuid: &str, enable: bool) -> Result<Option<String>, String> {
    let (mut f, current) = flags(reg).ok_or("The built-in Administrator account was not found on this Windows.")?;
    let wanted = if enable { current & !ACB_DISABLED } else { current | ACB_DISABLED };
    if wanted == current {
        return Ok(None);
    }
    f.data[F_FLAGS_OFFSET..F_FLAGS_OFFSET + 2].copy_from_slice(&wanted.to_le_bytes());
    // Keep the type as stored (REG_BINARY); never widen or shrink the value.
    f.kind = reg::BINARY;
    let label = format!("Built-in Administrator: {}", if enable { "enabled" } else { "disabled" });
    let mut cs = ChangeSet::begin(reg, data, &label, uuid)?;
    cs.set_value(&rid500(), None, f, &label)?;
    cs.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline::fake;
    use crate::offline::windows::Windows;

    #[test]
    fn read_toggle_and_undo() {
        if !crate::offline::hivex_for_tests() {
            return; // needs libhivex (installed in CI on Linux)
        }
        let d = tempfile::tempdir().unwrap();
        let mount = d.path();
        fake::base(mount).unwrap();
        let data = mount.join("FATHOM-DATA");
        std::fs::create_dir_all(&data).unwrap();
        let win = Windows::open(mount).unwrap();

        // Starts present, disabled, named "Administrator".
        let mut reg = Registry::new(&win, false);
        let a = read(&mut reg);
        assert!(a.present && !a.enabled, "built-in admin starts present and disabled");
        assert_eq!(a.name, "Administrator");
        drop(reg);

        // Enable it: records an undo session, account now enabled.
        let mut reg = Registry::new(&win, true);
        let id = set_enabled(&mut reg, &data, "uuid-1", true).unwrap().expect("a change was made");
        assert!(read(&mut reg).enabled, "enabled after set_enabled(true)");
        // Enabling again is a no-op.
        assert!(set_enabled(&mut reg, &data, "uuid-1", true).unwrap().is_none(), "already enabled");
        drop(reg);

        // The SAM hive was backed up, and undo turns it back off.
        let session = super::super::journal::undo_dir(&data).join(&id);
        assert!(session.join("manifest.json").exists(), "undo manifest written");
        let mut reg = Registry::new(&win, true);
        super::super::journal::undo(&mut reg, &data, &id, None, "uuid-1").unwrap();
        assert!(!read(&mut reg).enabled, "disabled again after undo");
    }
}
