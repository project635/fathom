//! Hivewright's registry scan, run on an offline Windows.
//!
//! The same nine categories and the same honesty rule as Hivewright on
//! Windows: an entry is flagged only when it provably points at nothing — a
//! fully qualified path on the Windows drive, missing in both the 64-bit and
//! 32-bit folders. Paths on other drives, network paths and anything
//! ambiguous are skipped. Per-user categories run for every user account at
//! once; each finding names its user.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::windows::{RegLoc, Registry, Root, Windows};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Risk {
    /// Leftovers that are safe to remove.
    Safe,
    /// Usually fine; check first.
    Review,
    /// Can break software if wrong (Pro mode only).
    Expert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Fix {
    DeleteValue,
    DeleteKey,
}

/// One scan result: exactly what would change and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Finding {
    /// Stable id (category, user, key, value).
    pub id: String,
    pub category: String,
    pub category_name: String,
    pub title: String,
    /// Plain reason, e.g. "Starts C:\Old\app.exe, which no longer exists."
    pub reason: String,
    pub risk: Risk,
    pub fix: Fix,
    pub loc: RegLoc,
    /// SID and name of the user whose settings this is (HKCU findings).
    pub user: Option<String>,
    pub user_name: Option<String>,
    /// Value to delete (DeleteValue); "" is the default value.
    pub value: Option<String>,
    /// More values removed together with `value`.
    pub extra_values: Vec<String>,
    /// A program that starts with Windows: cleaning asks for confirmation.
    pub startup: bool,
}

impl Finding {
    /// "Delete value X in HKCU\…" — shown before cleaning.
    pub fn target(&self) -> String {
        match self.fix {
            Fix::DeleteKey => format!("Delete key {}", self.loc.display()),
            Fix::DeleteValue => {
                let mut names = vec![self.value.clone().unwrap_or_default()];
                names.extend(self.extra_values.iter().cloned());
                let names: Vec<String> = names.into_iter().map(|n| if n.is_empty() { "(Default)".into() } else { n }).collect();
                format!("Delete {} {} in {}", if names.len() > 1 { "values" } else { "value" }, names.join(", "), self.loc.display())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct CategoryResult {
    pub id: String,
    pub name: String,
    pub description: String,
    pub risk: Risk,
    pub count: u32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct ScanReport {
    pub findings: Vec<Finding>,
    pub categories: Vec<CategoryResult>,
    /// Programs that start with Windows (machine-wide plus every user).
    pub startup_items: u32,
    /// Hivewright's 0–100 health score and its letter grade.
    pub score: u32,
    pub grade: String,
    /// One honest sentence.
    pub verdict: String,
    /// Registry file sizes (name, bytes).
    #[ts(type = "Array<[string, number]>")]
    pub hive_sizes: Vec<(String, u64)>,
}

struct Cat {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    risk: Risk,
}

const CATEGORIES: [Cat; 9] = [
    Cat { id: "startup", name: "Startup entries", description: "Programs set to start with Windows that are no longer installed.", risk: Risk::Safe },
    Cat { id: "apppaths", name: "App Paths", description: "Shortcuts Windows uses to launch programs by name (Win+R) that point to missing files.", risk: Risk::Safe },
    Cat { id: "shareddlls", name: "Shared DLL records", description: "Reference counts for shared files that have already been removed.", risk: Risk::Safe },
    Cat { id: "muicache", name: "Program name cache", description: "Cached program names for apps that are no longer on this PC.", risk: Risk::Safe },
    Cat { id: "fonts", name: "Font registrations", description: "Fonts listed in the registry whose files were deleted.", risk: Risk::Safe },
    Cat { id: "installerfolders", name: "Installer folder records", description: "Folders Windows Installer remembers that no longer exist.", risk: Risk::Review },
    Cat { id: "uninstall", name: "Leftover program entries", description: "Programs listed in Settings > Apps whose uninstaller and folder are both gone.", risk: Risk::Review },
    Cat { id: "fileassoc", name: "Broken file types", description: "File extensions linked to a program type that was removed.", risk: Risk::Review },
    Cat { id: "com", name: "COM / ActiveX classes", description: "Component registrations whose program file is missing. For experienced users.", risk: Risk::Expert },
];

const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const RUN_ONCE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce";
const APPROVED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Programs whose arguments name the real target in ways we cannot read.
const HOSTS: [&str; 11] = ["cmd.exe", "powershell.exe", "pwsh.exe", "wscript.exe", "cscript.exe", "mshta.exe", "msiexec.exe", "explorer.exe", "conhost.exe", "schtasks.exe", "start"];
const DLL_HOSTS: [&str; 4] = ["rundll32.exe", "rundll32", "regsvr32.exe", "regsvr32"];
const EXECUTABLE: [&str; 17] = [".exe", ".dll", ".com", ".bat", ".cmd", ".vbs", ".js", ".ps1", ".scr", ".cpl", ".msc", ".lnk", ".ocx", ".sys", ".ax", ".drv", ".tlb"];

/// Decides whether a path in the registry provably points at nothing.
pub struct Paths<'w> {
    win: &'w Windows,
}

impl<'w> Paths<'w> {
    pub fn new(win: &'w Windows) -> Paths<'w> {
        Paths { win }
    }

    /// Only fully qualified paths on the Windows drive can be checked.
    pub fn checkable(&self, p: &str, user: Option<&str>) -> bool {
        self.win.host_path(p, user).is_some()
    }

    /// The file or folder exists (System32 and SysWOW64 both count).
    pub fn exists(&self, p: &str, user: Option<&str>) -> bool {
        let p = p.trim().trim_end_matches('\0');
        let Some(host) = self.win.host_path(p, user) else { return true };
        if host.exists() {
            return true;
        }
        let expanded = self.win.expand(p, user);
        let lower = expanded.to_ascii_lowercase();
        let d = self.win.info.system_drive.to_ascii_lowercase();
        for (a, b) in [("system32", "syswow64"), ("syswow64", "system32"), ("sysnative", "system32")] {
            let from = format!(r"{d}:\windows\{a}\");
            if lower.starts_with(&from) {
                let alt = format!(r"{d}:\Windows\{b}\{}", &expanded[from.len()..]);
                if self.win.host_path(&alt, user).is_some_and(|h| h.exists()) {
                    return true;
                }
            }
        }
        false
    }

    /// The file a command line runs. None = cannot tell (never flagged).
    pub fn target(&self, command: &str, user: Option<&str>) -> Option<String> {
        let cmd = self.win.expand(command.trim(), user);
        if cmd.is_empty() {
            return None;
        }
        let (first, rest) = if let Some(stripped) = cmd.strip_prefix('"') {
            let end = stripped.find('"')?;
            (stripped[..end].to_string(), stripped[end + 1..].trim().to_string())
        } else {
            self.split_unquoted(&cmd, user)?
        };
        let file_name = first.rsplit('\\').next().unwrap_or(&first).to_ascii_lowercase();
        if HOSTS.contains(&file_name.as_str()) {
            return None;
        }
        if DLL_HOSTS.contains(&file_name.as_str()) {
            return self.target(rest.split(',').next().unwrap_or("").trim(), user);
        }
        self.checkable(&first, user).then_some(first)
    }

    /// Unquoted paths with spaces: grow the candidate until it names a real
    /// file or ends in an executable extension.
    fn split_unquoted(&self, cmd: &str, user: Option<&str>) -> Option<(String, String)> {
        let parts: Vec<&str> = cmd.split(' ').collect();
        for i in 1..=parts.len() {
            let cand = parts[..i].join(" ");
            let rest = parts[i..].join(" ");
            let real = |p: &str| self.win.host_path(p, user).is_some_and(|h| h.is_file());
            if real(&cand) {
                return Some((cand, rest));
            }
            if real(&format!("{cand}.exe")) {
                return Some((format!("{cand}.exe"), rest));
            }
            let lower = cand.to_ascii_lowercase();
            if EXECUTABLE.iter().any(|e| lower.ends_with(e)) {
                return Some((cand, rest));
            }
        }
        None
    }

    /// The command's target is checkable and does not exist.
    pub fn missing(&self, command: &str, user: Option<&str>) -> Option<String> {
        let t = self.target(command, user)?;
        (!self.exists(&t, user)).then_some(t)
    }
}

/// Who a scan pass is for: the machine (HKLM) or one user (HKCU).
#[derive(Clone)]
struct Who {
    root: Root,
    sid: Option<String>,
    name: Option<String>,
}

struct Ctx<'a, 'w> {
    reg: Registry<'w>,
    paths: Paths<'w>,
    users: Vec<Who>,
    out: Vec<Finding>,
    cat: &'a Cat,
}

impl Ctx<'_, '_> {
    #[allow(clippy::too_many_arguments)] // mirrors Hivewright's Make(): one call per finding
    fn add(&mut self, who: &Who, title: String, reason: String, loc: RegLoc, value: Option<String>, fix: Fix, extra: Vec<String>) {
        let id = format!("{}|{}|{}|{}", self.cat.id, who.sid.clone().unwrap_or_default(), loc.display(), value.clone().unwrap_or_default()).to_lowercase();
        let startup = self.cat.id == "startup";
        self.out.push(Finding {
            id,
            category: self.cat.id.into(),
            category_name: self.cat.name.into(),
            title,
            reason,
            risk: self.cat.risk,
            fix,
            loc,
            user: who.sid.clone(),
            user_name: who.name.clone(),
            value,
            extra_values: extra,
            startup,
        });
    }

    /// The machine plus every user, or only users.
    fn everyone(&self) -> Vec<Who> {
        let mut v = vec![Who { root: Root::HKLM, sid: None, name: None }];
        v.extend(self.users.iter().cloned());
        v
    }

    /// Both registry views for the machine; users have one (HKCU\Software is shared).
    fn views(&self, who: &Who, path: &str) -> Vec<RegLoc> {
        let p = if who.root == Root::HKCU { path.replacen("SOFTWARE", "Software", 1) } else { path.to_string() };
        let base = RegLoc::new(who.root, &p);
        if who.root == Root::HKLM {
            vec![base.clone(), base.view32()]
        } else {
            vec![base]
        }
    }
}

/// Run every category (Expert ones only when `expert`).
pub fn scan(win: &Windows, expert: bool) -> ScanReport {
    let users: Vec<Who> = win
        .info
        .users
        .iter()
        .filter(|u| u.has_hive)
        .map(|u| Who { root: Root::HKCU, sid: Some(u.sid.clone()), name: Some(u.name.clone()) })
        .collect();
    let mut findings = Vec::new();
    let mut categories = Vec::new();
    for cat in CATEGORIES.iter().filter(|c| expert || c.risk != Risk::Expert) {
        let mut ctx = Ctx { reg: Registry::new(win, false), paths: Paths::new(win), users: users.clone(), out: Vec::new(), cat };
        match cat.id {
            "startup" => startup(&mut ctx),
            "apppaths" => app_paths(&mut ctx),
            "shareddlls" => shared_dlls(&mut ctx),
            "muicache" => mui_cache(&mut ctx),
            "fonts" => fonts(&mut ctx),
            "installerfolders" => installer_folders(&mut ctx),
            "uninstall" => uninstall(&mut ctx),
            "fileassoc" => file_assoc(&mut ctx),
            "com" => com(&mut ctx),
            _ => {}
        }
        // Keep one copy of anything found twice (keys shared by both views).
        let mut seen = HashSet::new();
        let found: Vec<Finding> = ctx.out.into_iter().filter(|f| seen.insert((f.user.clone(), f.loc.path.to_lowercase(), f.value.clone(), f.reason.clone()))).collect();
        categories.push(CategoryResult { id: cat.id.into(), name: cat.name.into(), description: cat.description.into(), risk: cat.risk, count: found.len() as u32, error: None });
        findings.extend(found);
    }

    let mut reg = Registry::new(win, false);
    let mut startup_items = 0u32;
    for loc in [RegLoc::new(Root::HKLM, RUN), RegLoc::new(Root::HKLM, RUN).view32()] {
        startup_items += reg.values(&loc, None).iter().filter(|v| !v.name.is_empty()).count() as u32;
    }
    for u in &users {
        startup_items += reg.values(&RegLoc::new(Root::HKCU, r"Software\Microsoft\Windows\CurrentVersion\Run"), u.sid.as_deref()).iter().filter(|v| !v.name.is_empty()).count() as u32;
    }

    let score = compute_score(&findings, startup_items);
    let mut hive_sizes = Vec::new();
    for name in ["SOFTWARE", "SYSTEM", "DEFAULT"] {
        if let Some(p) = super::windows::find_ci(&win.mount, &format!(r"Windows\System32\config\{name}")) {
            hive_sizes.push((name.to_string(), std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0)));
        }
    }
    for u in &win.info.users {
        if let Ok(r) = win.locate(&RegLoc::new(Root::HKCU, "Software"), Some(&u.sid)) {
            hive_sizes.push((format!("{} (NTUSER.DAT)", u.name), std::fs::metadata(&r.file).map(|m| m.len()).unwrap_or(0)));
        }
    }
    ScanReport { verdict: verdict(&findings, score), grade: grade(score).into(), score, findings, categories, startup_items, hive_sizes }
}

fn startup(c: &mut Ctx) {
    for who in c.everyone() {
        for path in [RUN, RUN_ONCE] {
            for loc in c.views(&who, path) {
                for (name, data) in c.reg.strings(&loc, who.sid.as_deref()) {
                    if let Some(file) = c.paths.missing(&data, who.sid.as_deref()) {
                        c.add(&who, format!("Startup item \"{name}\""), format!("Starts {file}, which no longer exists."), loc.clone(), Some(name), Fix::DeleteValue, vec![]);
                    }
                }
            }
        }
        // StartupApproved\Run(32): enable/disable flags whose Run entry is gone.
        let pairs: Vec<(&str, bool)> = if who.root == Root::HKLM { vec![("Run", false), ("Run32", true)] } else { vec![("Run", false)] };
        for (sub, run32) in pairs {
            let approved = c.views(&who, &format!(r"{APPROVED}\{sub}")).remove(0);
            let names: Vec<String> = c.reg.values(&approved, who.sid.as_deref()).into_iter().map(|v| v.name).collect();
            if names.is_empty() {
                continue;
            }
            let mut run = c.views(&who, RUN).remove(0);
            if run32 {
                run = run.view32();
            }
            let live: HashSet<String> = c.reg.values(&run, who.sid.as_deref()).into_iter().map(|v| v.name.to_lowercase()).collect();
            for n in names {
                if !n.is_empty() && !live.contains(&n.to_lowercase()) {
                    c.add(&who, format!("Startup flag \"{n}\""), "Enable/disable flag left behind for a startup item that no longer exists.".into(), approved.clone(), Some(n), Fix::DeleteValue, vec![]);
                }
            }
        }
    }
}

fn app_paths(c: &mut Ctx) {
    const AP: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    for who in c.everyone() {
        for parent in c.views(&who, AP) {
            for sub in c.reg.subkeys(&parent, who.sid.as_deref()) {
                let loc = parent.child(&sub);
                let Some(target) = c.reg.string(&loc, "", who.sid.as_deref()) else { continue };
                let file = c.paths.win.expand(target.trim().trim_matches('"'), who.sid.as_deref());
                if c.paths.checkable(&file, who.sid.as_deref()) && !c.paths.exists(&file, who.sid.as_deref()) {
                    c.add(&who, format!("App Path \"{sub}\""), format!("Points to {file}, which no longer exists."), loc, None, Fix::DeleteKey, vec![]);
                }
            }
        }
    }
}

fn shared_dlls(c: &mut Ctx) {
    let machine = Who { root: Root::HKLM, sid: None, name: None };
    for loc in c.views(&machine, r"SOFTWARE\Microsoft\Windows\CurrentVersion\SharedDLLs") {
        for v in c.reg.values(&loc, None) {
            if c.paths.checkable(&v.name, None) && !c.paths.exists(&v.name, None) {
                c.add(&machine, "Shared file record".into(), format!("Tracks {}, which no longer exists.", v.name), loc.clone(), Some(v.name), Fix::DeleteValue, vec![]);
            }
        }
    }
}

fn mui_cache(c: &mut Ctx) {
    for who in c.users.clone() {
        let loc = RegLoc::new(Root::HKCU, r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache");
        // Each program has up to two entries (name, company): one finding per program.
        let mut by_file: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
        for v in c.reg.values(&loc, who.sid.as_deref()) {
            let n = v.name;
            if n.starts_with('@') || n.is_empty() {
                continue;
            }
            let Some((file, suffix)) = n.rsplit_once('.') else { continue };
            if suffix != "FriendlyAppName" && suffix != "ApplicationCompany" {
                continue;
            }
            by_file.entry(file.to_lowercase()).or_insert_with(|| (file.to_string(), Vec::new())).1.push(n.clone());
        }
        for (_, (file, names)) in by_file {
            if c.paths.checkable(&file, who.sid.as_deref()) && !c.paths.exists(&file, who.sid.as_deref()) {
                let short = file.rsplit('\\').next().unwrap_or(&file).to_string();
                c.add(&who, format!("Cached name for {short}"), format!("Refers to {file}, which no longer exists."), loc.clone(), Some(names[0].clone()), Fix::DeleteValue, names[1..].to_vec());
            }
        }
    }
}

fn fonts(c: &mut Ctx) {
    const PATH: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
    let d = c.paths.win.info.system_drive;
    for who in c.everyone() {
        let folder = match &who.sid {
            None => format!(r"{d}:\Windows\Fonts"),
            Some(sid) => match c.paths.win.user(sid) {
                Some(u) => format!(r"{}\AppData\Local\Microsoft\Windows\Fonts", u.profile),
                None => continue,
            },
        };
        let loc = c.views(&who, PATH).remove(0);
        for (name, data) in c.reg.strings(&loc, who.sid.as_deref()) {
            if data.trim().is_empty() {
                continue;
            }
            let expanded = c.paths.win.expand(data.trim(), who.sid.as_deref());
            let file = if expanded.len() > 2 && expanded.as_bytes()[1] == b':' { expanded } else { format!(r"{folder}\{expanded}") };
            if c.paths.checkable(&file, who.sid.as_deref()) && !c.paths.exists(&file, who.sid.as_deref()) {
                c.add(&who, format!("Font \"{name}\""), format!("Font file {file} no longer exists."), loc.clone(), Some(name), Fix::DeleteValue, vec![]);
            }
        }
    }
}

fn installer_folders(c: &mut Ctx) {
    let machine = Who { root: Root::HKLM, sid: None, name: None };
    let loc = RegLoc::new(Root::HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders");
    for v in c.reg.values(&loc, None) {
        let dir = v.name.trim_end_matches('\\');
        if c.paths.checkable(dir, None) && !c.paths.exists(dir, None) {
            c.add(&machine, "Installer folder record".into(), format!("Remembers {}, which no longer exists.", v.name), loc.clone(), Some(v.name.clone()), Fix::DeleteValue, vec![]);
        }
    }
}

fn uninstall(c: &mut Ctx) {
    const PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    for who in c.everyone() {
        let sid = who.sid.clone();
        let user = sid.as_deref();
        for parent in c.views(&who, PATH) {
            for sub in c.reg.subkeys(&parent, user) {
                let loc = parent.child(&sub);
                let Some(display) = c.reg.string(&loc, "DisplayName", user).filter(|s| !s.trim().is_empty()) else { continue };
                // Windows Installer products are tracked elsewhere too: never flagged.
                let uninstall = c.reg.string(&loc, "UninstallString", user).unwrap_or_default();
                let msi = c.reg.value(&loc, "WindowsInstaller", user).and_then(|v| v.as_number()) == Some(1);
                if msi || uninstall.to_ascii_lowercase().contains("msiexec") {
                    continue;
                }
                let Some(exe) = c.paths.missing(&uninstall, user) else { continue };
                if let Some(folder) = c.reg.string(&loc, "InstallLocation", user).filter(|s| !s.trim().is_empty()) {
                    let f = c.paths.win.expand(folder.trim().trim_matches('"'), user);
                    if !c.paths.checkable(&f, user) || c.paths.exists(&f, user) {
                        continue; // folder still there: not certain
                    }
                }
                c.add(&who, format!("\"{display}\""), format!("Its uninstaller {exe} and install folder are gone, so it cannot be removed normally."), loc, None, Fix::DeleteKey, vec![]);
            }
        }
    }
}

fn file_assoc(c: &mut Ctx) {
    let machine = RegLoc::new(Root::HKLM, r"SOFTWARE\Classes");
    let mut machine_ids: HashSet<String> = c.reg.subkeys(&machine, None).into_iter().map(|s| s.to_lowercase()).collect();
    // Machine-wide extensions, checked against machine classes.
    let m = Who { root: Root::HKLM, sid: None, name: None };
    assoc_pass(c, &m, &machine, &machine_ids.clone());
    // Each user's extensions, checked against machine plus that user's classes.
    for who in c.users.clone() {
        let user_cls = RegLoc::new(Root::HKCU, r"Software\Classes");
        let mut ids = std::mem::take(&mut machine_ids);
        let theirs: Vec<String> = c.reg.subkeys(&user_cls, who.sid.as_deref()).into_iter().map(|s| s.to_lowercase()).collect();
        let added: Vec<String> = theirs.into_iter().filter(|s| ids.insert(s.clone())).collect();
        assoc_pass(c, &who, &user_cls, &ids);
        for a in added {
            ids.remove(&a);
        }
        machine_ids = ids;
    }
}

fn assoc_pass(c: &mut Ctx, who: &Who, parent: &RegLoc, prog_ids: &HashSet<String>) {
    let user = who.sid.as_deref();
    for ext in c.reg.subkeys(parent, user).into_iter().filter(|s| s.starts_with('.')) {
        let loc = parent.child(&ext);
        let Some(prog) = c.reg.string(&loc, "", user).filter(|s| !s.trim().is_empty()) else { continue };
        if prog_ids.contains(&prog.to_lowercase()) {
            continue;
        }
        // Some extensions point at a class path such as "CLSID\{…}".
        if prog.contains('\\') {
            let m = RegLoc::new(Root::HKLM, r"SOFTWARE\Classes").child(&prog);
            let u = RegLoc::new(Root::HKCU, r"Software\Classes").child(&prog);
            if c.reg.exists(&m, None) || (user.is_some() && c.reg.exists(&u, user)) {
                continue;
            }
        }
        c.add(who, format!("File type {ext}"), format!("Linked to \"{prog}\", which is not registered on this PC."), loc, Some(String::new()), Fix::DeleteValue, vec![]);
    }
}

fn com(c: &mut Ctx) {
    let machine = Who { root: Root::HKLM, sid: None, name: None };
    for parent in c.views(&machine, r"SOFTWARE\Classes\CLSID") {
        for clsid in c.reg.subkeys(&parent, None) {
            let loc = parent.child(&clsid);
            for server in ["InprocServer32", "LocalServer32"] {
                let Some(data) = c.reg.string(&loc.child(server), "", None) else { continue };
                if let Some(file) = c.paths.missing(&data, None) {
                    let name = c.reg.string(&loc, "", None).filter(|s| !s.is_empty()).unwrap_or_else(|| clsid.clone());
                    c.add(&machine, format!("COM class {name}"), format!("Its {server} file {file} no longer exists."), loc.clone(), None, Fix::DeleteKey, vec![]);
                    break;
                }
            }
        }
    }
}

/// Hivewright's score: 100 minus diminishing deductions per risk tier,
/// plus a weight for many startup programs (no pending-restart term offline).
pub fn compute_score(f: &[Finding], startup_items: u32) -> u32 {
    let tier = |n: usize, ceiling: f64, scale: f64| ceiling * (1.0 - (-(n as f64) / scale).exp());
    let count = |r: Risk| f.iter().filter(|x| x.risk == r).count();
    let mut d = tier(count(Risk::Safe), 10.0, 60.0) + tier(count(Risk::Review), 8.0, 80.0) + tier(count(Risk::Expert), 4.0, 100.0);
    if startup_items > 15 {
        d += ((startup_items - 15) as f64 * 0.75).min(12.0);
    }
    (100.0 - d).clamp(0.0, 100.0).round() as u32
}

pub fn grade(score: u32) -> &'static str {
    match score {
        90.. => "A",
        80.. => "B",
        70.. => "C",
        60.. => "D",
        _ => "F",
    }
}

fn verdict(f: &[Finding], score: u32) -> String {
    if f.is_empty() {
        return "The registry is in great shape. Nothing needs attention.".into();
    }
    let head = match score {
        90.. => "The registry is in good shape.",
        75.. => "The registry is in fair shape.",
        _ => "The registry has a number of leftovers worth tidying.",
    };
    let n = |r: Risk| f.iter().filter(|x| x.risk == r).count();
    let plural = |n: usize, w: &str| if n == 1 { w.to_string() } else { format!("{w}s") };
    let mut parts = Vec::new();
    let (s, r, e) = (n(Risk::Safe), n(Risk::Review), n(Risk::Expert));
    if s > 0 {
        parts.push(format!("{s} safe {} can be cleaned now", plural(s, "item")));
    }
    if r > 0 {
        parts.push(format!("{r} {} {} worth reviewing first", plural(r, "item"), if r == 1 { "is" } else { "are" }));
    }
    if e > 0 {
        parts.push(format!("{e} expert {} {} found", plural(e, "item"), if e == 1 { "was" } else { "were" }));
    }
    let mut body = parts.join(", ");
    if let Some(first) = body.get(..1) {
        body = first.to_uppercase() + &body[1..];
    }
    format!("{head} {body}.")
}

/// Clean the chosen findings in one backed-up session.
pub fn clean(reg: &mut Registry, data: &std::path::Path, uuid: &str, items: &[Finding]) -> Result<CleanResult, String> {
    let label = format!("Clean {} {}", items.len(), if items.len() == 1 { "item" } else { "items" });
    let mut cs = super::journal::ChangeSet::begin(reg, data, &label, uuid)?;
    let mut result = CleanResult::default();
    for f in items {
        let user = f.user.as_deref();
        let r = match f.fix {
            Fix::DeleteValue => {
                let mut r = cs.delete_value(&f.loc, user, f.value.as_deref().unwrap_or(""), &f.title).map(|_| ());
                for extra in &f.extra_values {
                    if r.is_ok() {
                        r = cs.delete_value(&f.loc, user, extra, &f.title).map(|_| ());
                    }
                }
                r
            }
            Fix::DeleteKey => cs.delete_key(&f.loc, user, &f.title).map(|_| ()),
        };
        match r {
            Ok(()) => result.cleaned.push(f.id.clone()),
            Err(e) => result.failed.push((f.id.clone(), e)),
        }
    }
    result.session = cs.finish()?;
    Ok(result)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct CleanResult {
    pub cleaned: Vec<String>,
    /// (finding id, reason)
    pub failed: Vec<(String, String)>,
    /// The Undo Center entry.
    pub session: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::super::hivex::{reg as t, RawValue};
    use super::super::windows::testwin::{fake, set, SID, SID2};
    use super::*;

    #[test]
    fn finds_only_provable_leftovers_for_every_user_and_cleans_them() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let sz = |n: &str, s: &str| RawValue::string(n, t::SZ, s);
        f.edit(&f.software(), |h| {
            let run = r"Microsoft\Windows\CurrentVersion\Run";
            set(h, run, sz("Gone", r#""C:\Program Files\Gone\gone.exe" --tray"#));
            set(h, run, sz("Present", r"C:\Program Files\Present\app.exe /min"));
            set(h, run, sz("OtherDrive", r"D:\Tools\x.exe"));
            set(h, run, sz("Script", r"cmd.exe /c C:\nothing.bat"));
            set(h, &format!(r"WOW6432Node\{run}"), sz("Gone32", r"C:\Program Files (x86)\Old\old.exe"));
            set(h, r"Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", RawValue { name: "Removed".into(), kind: t::BINARY, data: vec![2, 0, 0, 0] });
            set(h, r"Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", RawValue { name: "Present".into(), kind: t::BINARY, data: vec![2, 0, 0, 0] });
            set(h, r"Microsoft\Windows\CurrentVersion\App Paths\gone.exe", sz("", r"C:\Program Files\Gone\gone.exe"));
            set(h, r"Microsoft\Windows\CurrentVersion\App Paths\app.exe", sz("", r"C:\Program Files\Present\app.exe"));
            set(h, r"Microsoft\Windows\CurrentVersion\SharedDLLs", RawValue::dword(r"C:\Windows\System32\gone.dll", 1));
            set(h, r"Microsoft\Windows NT\CurrentVersion\Fonts", sz("Arial (TrueType)", "arial.ttf"));
            set(h, r"Microsoft\Windows NT\CurrentVersion\Fonts", sz("Gone Sans (TrueType)", "gonesans.ttf"));
            let un = r"Microsoft\Windows\CurrentVersion\Uninstall\GoneApp";
            set(h, un, sz("DisplayName", "Gone App"));
            set(h, un, sz("UninstallString", r"C:\Program Files\Gone\uninst.exe"));
            let msi = r"Microsoft\Windows\CurrentVersion\Uninstall\{MSI}";
            set(h, msi, sz("DisplayName", "MSI App"));
            set(h, msi, sz("UninstallString", r"MsiExec.exe /X{MSI}"));
            set(h, r"Classes\.gone", sz("", "GoneFile"));
            set(h, r"Classes\.txt", sz("", "txtfile"));
            set(h, r"Classes\txtfile", sz("", "Text"));
            set(h, r"Classes\CLSID\{11111111-0000-0000-0000-000000000000}\InprocServer32", sz("", r"C:\Program Files\Gone\shell.dll"));
        });
        f.edit(&f.ntuser("Sam"), |h| {
            set(h, r"Software\Microsoft\Windows\CurrentVersion\Run", sz("Sam Gone", r"%LOCALAPPDATA%\Gone\g.exe"));
        });
        f.edit(&f.ntuser("Alex"), |h| {
            set(h, r"Software\Microsoft\Windows\CurrentVersion\Run", sz("Alex Gone", r"C:\Users\Alex\Gone.exe"));
        });
        f.edit(&f.classes("Sam"), |h| {
            let mui = r"Local Settings\Software\Microsoft\Windows\Shell\MuiCache";
            set(h, mui, sz(r"C:\Program Files\Gone\gone.exe.FriendlyAppName", "Gone"));
            set(h, mui, sz(r"C:\Program Files\Gone\gone.exe.ApplicationCompany", "Gone Inc"));
            set(h, mui, sz(r"C:\Program Files\Present\app.exe.FriendlyAppName", "App"));
            set(h, r".mine", sz("", "SamOnlyType"));
            set(h, "SamOnlyType", sz("", "Sam's type"));
        });

        let w = Windows::open(f.root()).unwrap();
        let r = scan(&w, true);
        let titles: Vec<String> = r.findings.iter().map(|x| format!("{}:{}:{}", x.category, x.user_name.clone().unwrap_or("machine".into()), x.title)).collect();
        let expect = [
            "startup:machine:Startup item \"Gone\"",
            "startup:machine:Startup item \"Gone32\"",
            "startup:machine:Startup flag \"Removed\"",
            "startup:Sam:Startup item \"Sam Gone\"",
            "startup:Alex:Startup item \"Alex Gone\"",
            "apppaths:machine:App Path \"gone.exe\"",
            "shareddlls:machine:Shared file record",
            "muicache:Sam:Cached name for gone.exe",
            "fonts:machine:Font \"Gone Sans (TrueType)\"",
            "uninstall:machine:\"Gone App\"",
            "fileassoc:machine:File type .gone",
            "com:machine:COM class {11111111-0000-0000-0000-000000000000}",
        ];
        for e in expect {
            assert!(titles.iter().any(|t| t == e), "missing {e}; got {titles:#?}");
        }
        assert_eq!(r.findings.len(), expect.len(), "unexpected extras: {titles:#?}");
        let mui = r.findings.iter().find(|x| x.category == "muicache").unwrap();
        assert_eq!(mui.extra_values.len(), 1);
        assert!(r.findings.iter().filter(|x| x.category == "startup").all(|x| x.startup));
        assert_eq!(r.categories.len(), 9);
        assert!(r.score < 100 && !r.verdict.is_empty());

        // Without Expert: no COM category.
        assert!(scan(&w, false).findings.iter().all(|x| x.category != "com"));

        // Clean everything, then scan again: nothing left.
        let data = tempfile::tempdir().unwrap();
        let mut reg = Registry::new(&w, true);
        let res = clean(&mut reg, data.path(), "U", &r.findings).unwrap();
        assert!(res.failed.is_empty(), "{:?}", res.failed);
        assert_eq!(res.cleaned.len(), r.findings.len());
        drop(reg);
        assert!(scan(&w, true).findings.is_empty());
        // Live entries untouched.
        let mut reg = Registry::new(&w, false);
        assert!(reg.value(&RegLoc::new(Root::HKLM, RUN), "Present", None).is_some());
        assert!(reg.exists(&RegLoc::new(Root::HKCU, r"Software\Classes\.mine"), Some(SID)));
        let _ = SID2;
    }

    #[test]
    fn command_line_targets() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let w = Windows::open(f.root()).unwrap();
        let p = Paths::new(&w);
        assert_eq!(p.target(r#""C:\A B\c.exe" -x"#, None).as_deref(), Some(r"C:\A B\c.exe"));
        assert_eq!(p.target(r"C:\Program Files\Present\app.exe /min", None).as_deref(), Some(r"C:\Program Files\Present\app.exe"));
        assert_eq!(p.target(r"C:\Program Files\Gone\x.exe -y", None).as_deref(), Some(r"C:\Program Files\Gone\x.exe"));
        assert_eq!(p.target(r"rundll32.exe C:\Gone\lib.dll,Entry", None).as_deref(), Some(r"C:\Gone\lib.dll"));
        assert_eq!(p.target(r"powershell.exe -File C:\x.ps1", None), None);
        assert_eq!(p.target("notepad", None), None);
        assert!(p.exists(r"C:\WINDOWS\fonts\ARIAL.TTF", None));
    }
}
