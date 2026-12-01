//! An installed Windows on a mounted partition: where its registry files
//! are, who its users are, and how Windows paths map onto the mount.
//!
//! Registry locations are written the way Windows writes them
//! (`HKLM\SOFTWARE\…`, `HKCU\Software\…`), so Hivewright's scan rules and
//! tweak catalog apply unchanged; this module maps each one to a hive file
//! and a key path inside it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::hivex::{reg, Hive, Node, RawValue};

/// A user account with a profile on the installed Windows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct WinUser {
    pub sid: String,
    /// Profile folder name (usually the account name).
    pub name: String,
    /// As Windows stores it, e.g. C:\Users\Sam.
    pub profile: String,
    /// NTUSER.DAT was found (the user's registry).
    pub has_hive: bool,
}

/// What Fathom knows about an installed Windows.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct WinInfo {
    /// e.g. "Windows 11 Pro".
    pub product: String,
    pub display_version: Option<String>,
    pub build: u32,
    pub edition_id: String,
    /// The drive letter Windows runs from (usually C).
    pub system_drive: char,
    pub users: Vec<WinUser>,
}

/// One registry root, as Windows names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Root {
    HKLM,
    HKCU,
    HKU,
}

/// A key: root, path, and the 32-bit registry view (WOW6432Node) when set.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct RegLoc {
    pub root: Root,
    pub path: String,
    #[serde(default)]
    pub view32: bool,
}

impl RegLoc {
    pub fn new(root: Root, path: &str) -> RegLoc {
        RegLoc { root, path: path.trim_matches('\\').to_string(), view32: false }
    }
    pub fn view32(mut self) -> RegLoc {
        self.view32 = true;
        self
    }
    pub fn child(&self, name: &str) -> RegLoc {
        RegLoc { root: self.root, path: format!("{}\\{}", self.path, name).trim_matches('\\').to_string(), view32: self.view32 }
    }
    /// The parent key and this key's name.
    pub fn split(&self) -> Option<(RegLoc, String)> {
        let (parent, name) = self.path.rsplit_once('\\')?;
        Some((RegLoc { root: self.root, path: parent.to_string(), view32: self.view32 }, name.to_string()))
    }
    /// Shown to people: HKLM\SOFTWARE\… (32-bit) .
    pub fn display(&self) -> String {
        format!("{:?}\\{}{}", self.root, self.path, if self.view32 { " (32-bit)" } else { "" })
    }
}

/// Which file holds a key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HiveRef {
    pub file: PathBuf,
    /// Key path inside the file ("" is its root).
    pub inner: String,
}

/// Case-insensitive path lookup under `base` (NTFS names are case-insensitive;
/// the Linux mount is not). Returns the path as it exists on disk.
pub fn find_ci(base: &Path, rel: &str) -> Option<PathBuf> {
    let mut cur = base.to_path_buf();
    for part in rel.split(['\\', '/']).filter(|p| !p.is_empty() && *p != ".") {
        let direct = cur.join(part);
        if direct.symlink_metadata().is_ok() {
            cur = direct;
            continue;
        }
        let lower = part.to_lowercase();
        let found = std::fs::read_dir(&cur).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == lower)?;
        cur = found.path();
    }
    Some(cur)
}

/// An installed Windows mounted at `mount`.
pub struct Windows {
    pub mount: PathBuf,
    pub info: WinInfo,
    config: PathBuf,
    /// SID → (NTUSER.DAT, UsrClass.dat).
    user_hives: HashMap<String, (Option<PathBuf>, Option<PathBuf>)>,
    /// SYSTEM's current control set, e.g. "ControlSet001".
    control_set: String,
}

impl Windows {
    /// True when `mount` holds an installed Windows (it has its registry files).
    pub fn detect(mount: &Path) -> bool {
        find_ci(mount, r"Windows\System32\config\SOFTWARE").is_some_and(|p| p.is_file())
    }

    pub fn open(mount: &Path) -> Result<Windows, String> {
        let config = find_ci(mount, r"Windows\System32\config").ok_or("This partition has no Windows installation.")?;
        let software = find_ci(&config, "SOFTWARE").ok_or("Windows' SOFTWARE registry file is missing.")?;
        let sw = Hive::open(&software, false)?;
        let cv = sw.find(r"Microsoft\Windows NT\CurrentVersion");
        let text = |name: &str| cv.and_then(|n| sw.value(n, name)).and_then(|v| v.as_string());
        let build: u32 = text("CurrentBuild").and_then(|b| b.trim().parse().ok()).unwrap_or(0);
        let mut product = text("ProductName").unwrap_or_else(|| "Windows".into());
        // Windows 11 still says "Windows 10" here; the build tells them apart.
        if build >= 22000 {
            product = product.replace("Windows 10", "Windows 11");
        }
        let display_version = text("DisplayVersion");
        let edition_id = text("EditionID").unwrap_or_default();
        let system_root = text("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let system_drive = system_root.chars().next().filter(|c| c.is_ascii_alphabetic()).unwrap_or('C').to_ascii_uppercase();

        // Users: ProfileList entries for real accounts (S-1-5-21-…).
        let mut users = Vec::new();
        let mut user_hives = HashMap::new();
        if let Some(pl) = sw.find(r"Microsoft\Windows NT\CurrentVersion\ProfileList") {
            for n in sw.children(pl) {
                let sid = sw.name(n);
                if !sid.starts_with("S-1-5-21-") || sid.ends_with(".bak") {
                    continue;
                }
                let Some(profile) = sw.value(n, "ProfileImagePath").and_then(|v| v.as_string()) else { continue };
                let profile = profile.replace("%SystemDrive%", &format!("{system_drive}:"));
                let dir = map_drive_path(mount, system_drive, &profile);
                let ntuser = dir.as_ref().and_then(|d| find_ci(d, "NTUSER.DAT")).filter(|p| p.is_file());
                let classes = dir.as_ref().and_then(|d| find_ci(d, r"AppData\Local\Microsoft\Windows\UsrClass.dat")).filter(|p| p.is_file());
                let name = profile.rsplit('\\').next().unwrap_or(&sid).to_string();
                users.push(WinUser { sid: sid.clone(), name, profile, has_hive: ntuser.is_some() });
                user_hives.insert(sid, (ntuser, classes));
            }
        }
        users.sort_by_key(|u| u.name.to_lowercase());
        drop(sw);

        let control_set = find_ci(&config, "SYSTEM")
            .and_then(|p| Hive::open(&p, false).ok())
            .and_then(|h| {
                let sel = h.find("Select")?;
                let n = h.value(sel, "Current")?.as_number()?;
                Some(format!("ControlSet{n:03}"))
            })
            .unwrap_or_else(|| "ControlSet001".into());

        Ok(Windows {
            mount: mount.to_path_buf(),
            info: WinInfo {
                product,
                display_version,
                build,
                edition_id,
                system_drive,
                users,
            },
            config,
            user_hives,
            control_set,
        })
    }

    pub fn user(&self, sid: &str) -> Option<&WinUser> {
        self.info.users.iter().find(|u| u.sid == sid)
    }

    /// The hive file and inner path of a key, for `user` (SID) when the root is HKCU.
    pub fn locate(&self, loc: &RegLoc, user: Option<&str>) -> Result<HiveRef, String> {
        let path = loc.path.trim_matches('\\');
        let (first, rest) = path.split_once('\\').unwrap_or((path, ""));
        match loc.root {
            Root::HKLM => {
                let hive = first.to_ascii_uppercase();
                let file = match hive.as_str() {
                    "SOFTWARE" | "SYSTEM" => find_ci(&self.config, &hive).ok_or_else(|| format!("Windows' {hive} registry file is missing."))?,
                    _ => return Err(format!("HKLM\\{first} is not available offline.")),
                };
                let mut inner = rest.to_string();
                if hive == "SYSTEM" {
                    inner = replace_first_ci(&inner, "CurrentControlSet", &self.control_set);
                }
                if hive == "SOFTWARE" && loc.view32 {
                    inner = wow64(&inner);
                }
                Ok(HiveRef { file, inner })
            }
            Root::HKU => {
                if first.eq_ignore_ascii_case(".DEFAULT") {
                    let file = find_ci(&self.config, "DEFAULT").ok_or("Windows' DEFAULT registry file is missing.")?;
                    return Ok(HiveRef { file, inner: rest.to_string() });
                }
                self.user_key(first, rest, loc.view32)
            }
            Root::HKCU => {
                let sid = user.ok_or("Choose which user's settings to change.")?;
                self.user_key(sid, path, loc.view32)
            }
        }
    }

    fn user_key(&self, sid: &str, path: &str, view32: bool) -> Result<HiveRef, String> {
        let (ntuser, classes) = self.user_hives.get(sid).ok_or_else(|| format!("No user profile {sid} on this Windows."))?;
        // HKCU\Software\Classes lives in the user's UsrClass.dat.
        let lower = path.to_ascii_lowercase();
        if lower == r"software\classes" || lower.starts_with(r"software\classes\") {
            let file = classes.clone().ok_or("This user has no UsrClass.dat (file types and classes).")?;
            let mut inner = path.get(r"software\classes".len()..).unwrap_or("").trim_matches('\\').to_string();
            if view32 {
                inner = format!("Wow6432Node\\{inner}").trim_matches('\\').to_string();
            }
            return Ok(HiveRef { file, inner });
        }
        let file = ntuser.clone().ok_or("This user's registry file (NTUSER.DAT) is missing.")?;
        let inner = if view32 { wow64(path) } else { path.to_string() };
        Ok(HiveRef { file, inner })
    }

    /// A Windows path on this installation as a path on the mount, when it is
    /// on the Windows drive. Environment variables are expanded for `user`.
    /// None: another drive, a network path, or anything not certain.
    pub fn host_path(&self, win_path: &str, user: Option<&str>) -> Option<PathBuf> {
        let p = self.expand(win_path.trim().trim_matches('"'), user);
        map_drive_path(&self.mount, self.info.system_drive, &p)
    }

    /// Expand %SystemRoot%, %ProgramFiles% and the user folders for `user`.
    /// Returns the text unchanged where a variable is unknown (callers then skip it).
    pub fn expand(&self, text: &str, user: Option<&str>) -> String {
        if !text.contains('%') {
            return text.to_string();
        }
        let d = format!("{}:", self.info.system_drive);
        let mut vars: Vec<(&str, String)> = vec![
            ("SystemRoot", format!(r"{d}\Windows")),
            ("windir", format!(r"{d}\Windows")),
            ("SystemDrive", d.clone()),
            ("ProgramFiles", format!(r"{d}\Program Files")),
            ("ProgramW6432", format!(r"{d}\Program Files")),
            ("ProgramFiles(x86)", format!(r"{d}\Program Files (x86)")),
            ("CommonProgramFiles", format!(r"{d}\Program Files\Common Files")),
            ("CommonProgramW6432", format!(r"{d}\Program Files\Common Files")),
            ("CommonProgramFiles(x86)", format!(r"{d}\Program Files (x86)\Common Files")),
            ("ProgramData", format!(r"{d}\ProgramData")),
            ("ALLUSERSPROFILE", format!(r"{d}\ProgramData")),
            ("PUBLIC", format!(r"{d}\Users\Public")),
        ];
        if let Some(u) = user.and_then(|s| self.user(s)) {
            let prof = u.profile.clone();
            vars.push(("USERPROFILE", prof.clone()));
            vars.push(("APPDATA", format!(r"{prof}\AppData\Roaming")));
            vars.push(("LOCALAPPDATA", format!(r"{prof}\AppData\Local")));
            vars.push(("TEMP", format!(r"{prof}\AppData\Local\Temp")));
            vars.push(("TMP", format!(r"{prof}\AppData\Local\Temp")));
        }
        let mut out = text.to_string();
        for (k, v) in vars {
            out = replace_all_ci(&out, &format!("%{k}%"), &v);
        }
        out
    }
}

/// "C:\Program Files\X" → <mount>/Program Files/X when C is the Windows drive.
fn map_drive_path(mount: &Path, drive: char, p: &str) -> Option<PathBuf> {
    let b = p.as_bytes();
    if b.len() < 3 || b[1] != b':' || b[2] != b'\\' || !(b[0] as char).eq_ignore_ascii_case(&drive) || p.contains('%') {
        return None;
    }
    let rel = &p[3..];
    // Existing parts resolved case-insensitively; a missing tail is kept as written.
    let mut cur = mount.to_path_buf();
    let parts: Vec<&str> = rel.split('\\').filter(|s| !s.is_empty()).collect();
    for (i, part) in parts.iter().enumerate() {
        match find_ci(&cur, part) {
            Some(next) => cur = next,
            None => {
                for rest in &parts[i..] {
                    cur.push(rest);
                }
                break;
            }
        }
    }
    Some(cur)
}

/// The 32-bit view of a SOFTWARE path: Classes keep their own Wow6432Node.
fn wow64(inner: &str) -> String {
    let lower = inner.to_ascii_lowercase();
    if lower == "classes" || lower.starts_with("classes\\") {
        let rest = inner.get("classes".len()..).unwrap_or("").trim_matches('\\');
        return format!("Classes\\Wow6432Node\\{rest}").trim_matches('\\').to_string();
    }
    if lower.starts_with("wow6432node") {
        return inner.to_string();
    }
    format!("WOW6432Node\\{inner}").trim_matches('\\').to_string()
}

fn replace_first_ci(s: &str, from: &str, to: &str) -> String {
    match s.to_ascii_lowercase().find(&from.to_ascii_lowercase()) {
        Some(i) => format!("{}{}{}", &s[..i], to, &s[i + from.len()..]),
        None => s.to_string(),
    }
}

fn replace_all_ci(s: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let lower = s.to_ascii_lowercase();
    let pat = from.to_ascii_lowercase();
    let mut i = 0;
    while let Some(j) = lower[i..].find(&pat) {
        out.push_str(&s[i..i + j]);
        out.push_str(to);
        i += j + from.len();
    }
    out.push_str(&s[i..]);
    out
}

/// Open hive files for one Windows, opened on demand and kept until commit.
pub struct Registry<'w> {
    pub win: &'w Windows,
    writable: bool,
    open: HashMap<PathBuf, Hive>,
}

impl<'w> Registry<'w> {
    pub fn new(win: &'w Windows, writable: bool) -> Registry<'w> {
        Registry { win, writable, open: HashMap::new() }
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    /// The open hive for `file`.
    pub fn hive(&mut self, file: &Path) -> Result<&mut Hive, String> {
        if !self.open.contains_key(file) {
            let h = Hive::open(file, self.writable)?;
            self.open.insert(file.to_path_buf(), h);
        }
        Ok(self.open.get_mut(file).expect("just opened"))
    }

    fn node(&mut self, loc: &RegLoc, user: Option<&str>) -> Result<Option<(PathBuf, Node)>, String> {
        let r = match self.win.locate(loc, user) {
            Ok(r) => r,
            Err(_) => return Ok(None),
        };
        let h = self.hive(&r.file)?;
        Ok(h.find(&r.inner).map(|n| (r.file, n)))
    }

    pub fn exists(&mut self, loc: &RegLoc, user: Option<&str>) -> bool {
        matches!(self.node(loc, user), Ok(Some(_)))
    }

    pub fn subkeys(&mut self, loc: &RegLoc, user: Option<&str>) -> Vec<String> {
        let Ok(Some((f, n))) = self.node(loc, user) else { return Vec::new() };
        self.open[&f].subkey_names(n)
    }

    pub fn values(&mut self, loc: &RegLoc, user: Option<&str>) -> Vec<RawValue> {
        let Ok(Some((f, n))) = self.node(loc, user) else { return Vec::new() };
        self.open[&f].values(n)
    }

    pub fn value(&mut self, loc: &RegLoc, name: &str, user: Option<&str>) -> Option<RawValue> {
        let (f, n) = self.node(loc, user).ok().flatten()?;
        self.open[&f].value(n, name)
    }

    /// A string value ("" is the default value).
    pub fn string(&mut self, loc: &RegLoc, name: &str, user: Option<&str>) -> Option<String> {
        self.value(loc, name, user).and_then(|v| v.as_string())
    }

    /// String values of a key (name, text).
    pub fn strings(&mut self, loc: &RegLoc, user: Option<&str>) -> Vec<(String, String)> {
        self.values(loc, user).into_iter().filter_map(|v| v.as_string().map(|s| (v.name, s))).collect()
    }

    /// Last write time of a key (FILETIME).
    pub fn timestamp(&mut self, loc: &RegLoc, user: Option<&str>) -> Option<i64> {
        let (f, n) = self.node(loc, user).ok().flatten()?;
        self.open[&f].timestamp(n)
    }

    /// The hive file and node of a key, creating missing keys when `create`.
    pub fn resolve(&mut self, loc: &RegLoc, user: Option<&str>, create: bool) -> Result<Option<(PathBuf, Node)>, String> {
        let r = self.win.locate(loc, user)?;
        let h = self.hive(&r.file)?;
        let n = if create { Some(h.create_path(&r.inner)?) } else { h.find(&r.inner) };
        Ok(n.map(|n| (r.file, n)))
    }

    /// Write every changed hive back to disk.
    pub fn commit(&mut self, files: &[PathBuf]) -> Result<(), String> {
        for f in files {
            if let Some(h) = self.open.get_mut(f) {
                h.commit()?;
            }
        }
        Ok(())
    }

    /// Re-read a hive from disk (after an undo restored it).
    pub fn forget(&mut self, file: &Path) {
        self.open.remove(file);
    }

    pub fn raw(&mut self, file: &Path) -> Result<&mut Hive, String> {
        self.hive(file)
    }

    /// Convenience for tests and tweaks: REG_SZ text.
    pub fn sz(name: &str, s: &str) -> RawValue {
        RawValue::string(name, reg::SZ, s)
    }
}

#[cfg(test)]
pub(crate) mod testwin {
    //! A small fake Windows installation on a temp folder, built from hivex's
    //! minimal hive, for the scan, clean, tweak and undo tests.
    use super::*;

    pub struct Fake {
        pub dir: tempfile::TempDir,
    }

    pub const SID: &str = "S-1-5-21-111-222-333-1001";
    pub const SID2: &str = "S-1-5-21-111-222-333-1002";

    fn blank(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hivex-minimal.hive"), path).unwrap();
    }

    fn with(path: &Path, f: impl FnOnce(&mut Hive)) {
        let mut h = Hive::open(path, true).unwrap();
        f(&mut h);
        h.commit().unwrap();
    }

    pub fn set(h: &mut Hive, key: &str, v: RawValue) {
        let n = h.create_path(key).unwrap();
        h.set_value(n, &v).unwrap();
    }

    impl Fake {
        pub fn root(&self) -> &Path {
            self.dir.path()
        }
        pub fn software(&self) -> PathBuf {
            self.root().join("Windows/System32/config/SOFTWARE")
        }
        pub fn ntuser(&self, name: &str) -> PathBuf {
            self.root().join(format!("Users/{name}/NTUSER.DAT"))
        }
        pub fn classes(&self, name: &str) -> PathBuf {
            self.root().join(format!("Users/{name}/AppData/Local/Microsoft/Windows/UsrClass.dat"))
        }
        pub fn edit(&self, file: &Path, f: impl FnOnce(&mut Hive)) {
            with(file, f)
        }
    }

    /// Windows 11 Pro on C:, users Sam and Alex, a few programs.
    pub fn fake() -> Fake {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        for f in ["Windows/System32/config/SOFTWARE", "Windows/System32/config/SYSTEM", "Windows/System32/config/DEFAULT"] {
            blank(&r.join(f));
        }
        for u in ["Sam", "Alex"] {
            blank(&r.join(format!("Users/{u}/NTUSER.DAT")));
            blank(&r.join(format!("Users/{u}/AppData/Local/Microsoft/Windows/UsrClass.dat")));
        }
        std::fs::create_dir_all(r.join("Program Files/Present")).unwrap();
        std::fs::write(r.join("Program Files/Present/app.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(r.join("Windows/Fonts")).unwrap();
        std::fs::write(r.join("Windows/Fonts/arial.ttf"), b"x").unwrap();

        with(&r.join("Windows/System32/config/SOFTWARE"), |h| {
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
        });
        with(&r.join("Windows/System32/config/SYSTEM"), |h| {
            set(h, "Select", RawValue::dword("Current", 1));
            set(h, r"ControlSet001\Control\Session Manager\Power", RawValue::dword("HiberbootEnabled", 1));
        });
        Fake { dir }
    }
}

#[cfg(test)]
mod tests {
    use super::testwin::*;
    use super::*;

    #[test]
    fn finds_windows_users_and_hives() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        assert!(Windows::detect(f.root()));
        let w = Windows::open(f.root()).unwrap();
        assert_eq!(w.info.product, "Windows 11 Pro");
        assert_eq!(w.info.build, 26100);
        assert_eq!(w.info.system_drive, 'C');
        let names: Vec<_> = w.info.users.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["Alex", "Sam"]);
        assert!(w.info.users.iter().all(|u| u.has_hive));

        // Registry locations → files.
        let sw = w.locate(&RegLoc::new(Root::HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"), None).unwrap();
        assert!(sw.file.ends_with("config/SOFTWARE"));
        assert_eq!(sw.inner, r"Microsoft\Windows\CurrentVersion\Run");
        let sw32 = w.locate(&RegLoc::new(Root::HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run").view32(), None).unwrap();
        assert_eq!(sw32.inner, r"WOW6432Node\Microsoft\Windows\CurrentVersion\Run");
        let clsid32 = w.locate(&RegLoc::new(Root::HKLM, r"SOFTWARE\Classes\CLSID").view32(), None).unwrap();
        assert_eq!(clsid32.inner, r"Classes\Wow6432Node\CLSID");
        let sys = w.locate(&RegLoc::new(Root::HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager\Power"), None).unwrap();
        assert_eq!(sys.inner, r"ControlSet001\Control\Session Manager\Power");
        let cu = w.locate(&RegLoc::new(Root::HKCU, r"Software\Microsoft"), Some(SID)).unwrap();
        assert!(cu.file.ends_with("Users/Sam/NTUSER.DAT"));
        let cls = w.locate(&RegLoc::new(Root::HKCU, r"Software\Classes\.txt"), Some(SID)).unwrap();
        assert!(cls.file.ends_with("UsrClass.dat"));
        assert_eq!(cls.inner, ".txt");
        assert!(w.locate(&RegLoc::new(Root::HKCU, "Software"), None).is_err(), "HKCU needs a user");
        let def = w.locate(&RegLoc::new(Root::HKU, r".DEFAULT\Control Panel"), None).unwrap();
        assert!(def.file.ends_with("config/DEFAULT"));

        // Paths: case-insensitive, user folders, other drives not checkable.
        let exe = w.host_path(r"c:\PROGRAM FILES\present\APP.EXE", None).unwrap();
        assert!(exe.is_file(), "{exe:?}");
        assert_eq!(w.host_path(r"%ProgramFiles%\Present\app.exe", None).unwrap(), exe);
        let local = w.host_path(r"%LOCALAPPDATA%\Microsoft", Some(SID)).unwrap();
        assert!(local.ends_with("Users/Sam/AppData/Local/Microsoft"), "{local:?}");
        assert!(w.host_path(r"D:\Games\x.exe", None).is_none());
        assert!(w.host_path(r"\\server\share\x.exe", None).is_none());
        assert!(w.host_path(r"%UNKNOWN%\x.exe", None).is_none());
    }
}
