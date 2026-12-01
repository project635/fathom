//! A small made-up Windows installation, for tests and for the boot test's
//! self-check of the offline tools (examples/fake-windows.rs writes one onto
//! an NTFS partition of the test VM's disk). Not used by the app.

use std::path::Path;

use super::hivex::{reg, Hive, RawValue};

/// The two users' security ids.
pub const SID: &str = "S-1-5-21-111-222-333-1001";
pub const SID2: &str = "S-1-5-21-111-222-333-1002";

/// hivex's "minimal" test hive: a valid registry file with only a root key.
const MINIMAL: &[u8] = include_bytes!("../../tests/fixtures/hivex-minimal.hive");

fn blank(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    std::fs::write(path, MINIMAL).map_err(|e| e.to_string())
}

/// Open a hive, change it, save it.
pub fn edit(path: &Path, f: impl FnOnce(&mut Hive)) -> Result<(), String> {
    let mut h = Hive::open(path, true)?;
    f(&mut h);
    h.commit()
}

/// Set one value, creating the key.
pub fn set(h: &mut Hive, key: &str, v: RawValue) {
    let n = h.create_path(key).expect("create key");
    h.set_value(n, &v).expect("set value");
}

/// Windows 11 Pro on C:, users Sam and Alex, one installed program, one font.
pub fn base(r: &Path) -> Result<(), String> {
    for f in ["Windows/System32/config/SOFTWARE", "Windows/System32/config/SYSTEM", "Windows/System32/config/DEFAULT"] {
        blank(&r.join(f))?;
    }
    for u in ["Sam", "Alex"] {
        blank(&r.join(format!("Users/{u}/NTUSER.DAT")))?;
        blank(&r.join(format!("Users/{u}/AppData/Local/Microsoft/Windows/UsrClass.dat")))?;
    }
    let io = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(r.join("Program Files/Present")).map_err(io)?;
    std::fs::write(r.join("Program Files/Present/app.exe"), b"MZ").map_err(io)?;
    std::fs::create_dir_all(r.join("Windows/Fonts")).map_err(io)?;
    std::fs::write(r.join("Windows/Fonts/arial.ttf"), b"x").map_err(io)?;

    edit(&r.join("Windows/System32/config/SOFTWARE"), |h| {
        let cv = r"Microsoft\Windows NT\CurrentVersion";
        set(h, cv, RawValue::string("ProductName", reg::SZ, "Windows 10 Pro"));
        set(h, cv, RawValue::string("CurrentBuild", reg::SZ, "26100"));
        set(h, cv, RawValue::string("DisplayVersion", reg::SZ, "24H2"));
        set(h, cv, RawValue::string("EditionID", reg::SZ, "Professional"));
        set(h, cv, RawValue::string("SystemRoot", reg::SZ, r"C:\WINDOWS"));
        for (sid, name) in [(SID, "Sam"), (SID2, "Alex")] {
            set(h, &format!(r"{cv}\ProfileList\{sid}"), RawValue::string("ProfileImagePath", reg::EXPAND_SZ, &format!(r"C:\Users\{name}")));
        }
        set(h, &format!(r"{cv}\ProfileList\S-1-5-18"), RawValue::string("ProfileImagePath", reg::EXPAND_SZ, r"%systemroot%\system32\config\systemprofile"));
    })?;
    edit(&r.join("Windows/System32/config/SYSTEM"), |h| {
        set(h, "Select", RawValue::dword("Current", 1));
        set(h, r"ControlSet001\Control\Session Manager\Power", RawValue::dword("HiberbootEnabled", 1));
    })?;
    // A full shutdown leaves the hibernation file zeroed.
    std::fs::write(r.join("hiberfil.sys"), vec![0u8; 4096]).map_err(io)
}

/// Leftovers for the boot test to find and clean: a machine-wide and a
/// per-user startup entry for programs that are gone, plus a live one.
pub fn plant(r: &Path) -> Result<(), String> {
    let run = r"Microsoft\Windows\CurrentVersion\Run";
    edit(&r.join("Windows/System32/config/SOFTWARE"), |h| {
        set(h, run, RawValue::string("Fathom Selftest Gone", reg::SZ, r#""C:\Program Files\Gone\gone.exe" --tray"#));
        set(h, run, RawValue::string("Fathom Selftest Present", reg::SZ, r"C:\Program Files\Present\app.exe"));
    })?;
    edit(&r.join("Users/Sam/NTUSER.DAT"), |h| {
        set(h, &format!(r"Software\{run}"), RawValue::string("Sam Selftest Gone", reg::SZ, r"%LOCALAPPDATA%\Gone\g.exe"));
    })
}

/// Make it look hibernated (or shut down with Fast Startup).
pub fn hibernate(r: &Path) -> Result<(), String> {
    let mut b = b"HIBR".to_vec();
    b.resize(4096, 0);
    std::fs::write(r.join("hiberfil.sys"), b).map_err(|e| e.to_string())
}
