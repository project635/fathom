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

/// A user's everyday files, for the Terminal cheat sheet's boot test
/// (offline/cheatsheet.json runs its commands against these): text with a
/// word to grep for, a real JPEG header for `file`, a 20 KB file for
/// `find -size`, and a zip.
pub fn user_files(r: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let home = r.join("Users/Sam");
    for d in ["Documents", "Pictures", "Videos", "Desktop"] {
        std::fs::create_dir_all(home.join(d)).map_err(io)?;
    }
    std::fs::write(home.join("Documents/Tax Return 2025.txt"), b"Federal return\nRefund: 412.00\n").map_err(io)?;
    std::fs::write(home.join("Documents/notes.txt"), b"Things to back up:\n- Pictures\n- Documents\n").map_err(io)?;
    // Smallest JFIF header `file` recognises as JPEG.
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00];
    jpg.extend_from_slice(&[0xFF, 0xD9]);
    std::fs::write(home.join("Pictures/beach.jpg"), &jpg).map_err(io)?;
    std::fs::write(home.join("Videos/big.bin"), vec![0u8; 20_000]).map_err(io)?;
    std::fs::write(home.join("Documents/photos.zip"), stored_zip("a.txt", b"inside the zip\n")).map_err(io)
}

/// A one-file zip, stored (not compressed), so no zip library is needed.
fn stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
    // CRC-32 (IEEE), bit by bit; fine for a few bytes.
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    let crc = !crc;
    let (n, len) = (name.len() as u16, data.len() as u32);
    let mut z = Vec::new();
    // Local file header.
    z.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    for v in [20u16, 0, 0, 0, 0x21] { z.extend_from_slice(&v.to_le_bytes()); } // version, flags, method, time, date (1980-01-01)
    z.extend_from_slice(&crc.to_le_bytes());
    z.extend_from_slice(&len.to_le_bytes());
    z.extend_from_slice(&len.to_le_bytes());
    z.extend_from_slice(&n.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(name.as_bytes());
    z.extend_from_slice(data);
    // Central directory.
    let cd = z.len() as u32;
    z.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    for v in [20u16, 20, 0, 0, 0, 0x21] { z.extend_from_slice(&v.to_le_bytes()); }
    z.extend_from_slice(&crc.to_le_bytes());
    z.extend_from_slice(&len.to_le_bytes());
    z.extend_from_slice(&len.to_le_bytes());
    z.extend_from_slice(&n.to_le_bytes());
    for v in [0u16, 0, 0, 0] { z.extend_from_slice(&v.to_le_bytes()); } // extra, comment, disk, internal attrs
    z.extend_from_slice(&0u32.to_le_bytes()); // external attrs
    z.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    z.extend_from_slice(name.as_bytes());
    let cd_len = z.len() as u32 - cd;
    // End of central directory.
    z.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    for v in [0u16, 0, 1, 1] { z.extend_from_slice(&v.to_le_bytes()); }
    z.extend_from_slice(&cd_len.to_le_bytes());
    z.extend_from_slice(&cd.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z
}

/// Windows 11 Pro on C:, users Sam and Alex, one installed program, one font.
pub fn base(r: &Path) -> Result<(), String> {
    for f in ["Windows/System32/config/SOFTWARE", "Windows/System32/config/SYSTEM", "Windows/System32/config/DEFAULT", "Windows/System32/config/SAM"] {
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
    // The built-in Administrator (RID 500), disabled, as on a stock Windows:
    // an "F" value whose account-control flags (u16 LE at 0x38) are
    // ACB_NORMAL | ACB_DISABLED (0x0011), and a Names entry typed with the RID.
    edit(&r.join("Windows/System32/config/SAM"), |h| {
        let mut f = vec![0u8; 0x50];
        f[0x38..0x3a].copy_from_slice(&0x0011u16.to_le_bytes());
        set(h, r"SAM\Domains\Account\Users\000001F4", RawValue { name: "F".into(), kind: reg::BINARY, data: f });
        // The account name is the Names subkey whose default value is typed with the RID.
        set(h, r"SAM\Domains\Account\Users\Names\Administrator", RawValue { name: String::new(), kind: 0x1F4, data: Vec::new() });
    })?;

    // A Windows that once resumed from hibernation and was later shut down
    // fully: hiberfil.sys starts with "wake". ntfs-3g opens it read-write, so
    // the boot test checks Fathom allows changes too (1.5.0 wrongly refused).
    let mut wake = b"wake".to_vec();
    wake.resize(4096, 0);
    std::fs::write(r.join("hiberfil.sys"), wake).map_err(io)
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
