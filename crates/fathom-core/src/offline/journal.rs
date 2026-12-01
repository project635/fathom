//! Changes to an offline registry, with backups and undo.
//!
//! Every write goes through a `ChangeSet`:
//!   1. before the first change to a hive file, the file is copied into the
//!      session's backup folder on FATHOM-DATA and flushed to disk;
//!   2. the changes are made in memory and each is recorded with what it
//!      replaced (a deleted key keeps its whole subtree);
//!   3. `finish` writes the journal (flushed, then renamed into place), then
//!      writes the hives back and flushes them.
//!
//! A power cut at any point leaves either the old hive or the new one, and a
//! journal that undoes it. The Undo Center reverses one change or a whole
//! session; the backup copies stay for a manual restore.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::hivex::RawValue;
use super::windows::{RegLoc, Registry};

/// A deleted key, captured so it can be put back exactly.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct KeyTree {
    pub name: String,
    pub values: Vec<RawValue>,
    pub subkeys: Vec<KeyTree>,
}

impl KeyTree {
    pub fn count(&self) -> usize {
        1 + self.values.len() + self.subkeys.iter().map(|k| k.count()).sum::<usize>()
    }
}

/// Larger subtrees are refused rather than deleted without a full record.
pub const MAX_TREE_ITEMS: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum UndoKind {
    ValueChanged,
    KeyCreated,
    KeyDeleted,
}

/// One reversible change.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UndoOp {
    pub kind: UndoKind,
    pub loc: RegLoc,
    /// The user (SID) whose HKCU this was, when the root is HKCU.
    pub user: Option<String>,
    pub value_name: Option<String>,
    pub before: Option<RawValue>,
    pub after: Option<RawValue>,
    pub tree: Option<KeyTree>,
    pub description: String,
    pub undone: bool,
}

/// A group of changes made together (one clean, one tweak, one editor edit).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UndoSession {
    pub id: String,
    pub label: String,
    /// Unix seconds.
    pub created: i64,
    /// Which Windows: product and the partition's filesystem UUID.
    pub windows: String,
    pub windows_uuid: String,
    /// Hive file (relative to the Windows mount) → backup file name in the session folder.
    pub backups: Vec<(String, String)>,
    pub ops: Vec<UndoOp>,
}

/// The Undo Center's view of a session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct UndoSummary {
    pub id: String,
    pub label: String,
    #[ts(type = "number")]
    pub created: i64,
    pub windows: String,
    pub windows_uuid: String,
    pub changes: Vec<UndoLine>,
    pub fully_undone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct UndoLine {
    pub index: u32,
    pub kind: UndoKind,
    /// "Value deleted", "Key created"…
    pub what: String,
    /// The key (and value) it touched.
    pub place: String,
    pub description: String,
    pub undone: bool,
}

impl UndoSession {
    pub fn summary(&self) -> UndoSummary {
        UndoSummary {
            id: self.id.clone(),
            label: self.label.clone(),
            created: self.created,
            windows: self.windows.clone(),
            windows_uuid: self.windows_uuid.clone(),
            fully_undone: !self.ops.is_empty() && self.ops.iter().all(|o| o.undone),
            changes: self
                .ops
                .iter()
                .enumerate()
                .map(|(i, o)| UndoLine {
                    index: i as u32,
                    kind: o.kind,
                    what: match o.kind {
                        UndoKind::ValueChanged if o.after.is_none() => "Value deleted",
                        UndoKind::ValueChanged if o.before.is_none() => "Value added",
                        UndoKind::ValueChanged => "Value changed",
                        UndoKind::KeyCreated => "Key created",
                        UndoKind::KeyDeleted => "Key deleted",
                    }
                    .into(),
                    place: match &o.value_name {
                        Some(n) => format!("{} in {}", if n.is_empty() { "(Default)" } else { n }, o.loc.display()),
                        None => o.loc.display(),
                    },
                    description: o.description.clone(),
                    undone: o.undone,
                })
                .collect(),
        }
    }
}

/// Where sessions live: <FATHOM-DATA>/hivewright/undo/<id>/.
pub fn undo_dir(data: &Path) -> PathBuf {
    data.join("hivewright").join("undo")
}

/// Write a file so its bytes are on disk before returning, then rename it into place.
fn durable_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    if let Some(dir) = path.parent().and_then(|d| std::fs::File::open(d).ok()) {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn sync_file(path: &Path) {
    if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(path) {
        let _ = f.sync_all();
    }
}

pub fn load_session(dir: &Path) -> Option<UndoSession> {
    serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()
}

/// Every session, newest first.
pub fn sessions(data: &Path) -> Vec<UndoSession> {
    let mut out: Vec<UndoSession> = std::fs::read_dir(undo_dir(data))
        .map(|rd| rd.flatten().filter_map(|e| load_session(&e.path())).collect())
        .unwrap_or_default();
    out.sort_by(|a, b| b.created.cmp(&a.created).then(b.id.cmp(&a.id)));
    out
}

/// Records and applies a group of changes.
pub struct ChangeSet<'a, 'w> {
    reg: &'a mut Registry<'w>,
    dir: PathBuf,
    session: UndoSession,
    touched: Vec<PathBuf>,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl<'a, 'w> ChangeSet<'a, 'w> {
    /// Start a session. `uuid` identifies the Windows partition.
    pub fn begin(reg: &'a mut Registry<'w>, data: &Path, label: &str, uuid: &str) -> Result<ChangeSet<'a, 'w>, String> {
        if !reg.writable() {
            return Err("Windows is open read-only. Mount it with changes allowed first.".into());
        }
        let stamp = time::OffsetDateTime::now_utc();
        let mut id = format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            stamp.year(),
            stamp.month() as u8,
            stamp.day(),
            stamp.hour(),
            stamp.minute(),
            stamp.second()
        );
        let base = undo_dir(data);
        let mut n = 2;
        while base.join(&id).exists() {
            id = format!("{}-{n}", &id[..15]);
            n += 1;
        }
        let dir = base.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the backup folder on FATHOM-DATA: {e}"))?;
        let win = &reg.win.info;
        let session = UndoSession {
            id,
            label: label.to_string(),
            created: now_secs(),
            windows: format!("{} ({})", win.product, win.display_version.clone().unwrap_or_default()).replace(" ()", ""),
            windows_uuid: uuid.to_string(),
            backups: Vec::new(),
            ops: Vec::new(),
        };
        Ok(ChangeSet { reg, dir, session, touched: Vec::new() })
    }

    /// Back up a hive file the first time this session touches it.
    fn backup(&mut self, file: &Path) -> Result<(), String> {
        if self.touched.iter().any(|f| f == file) {
            return Ok(());
        }
        let rel = file.strip_prefix(&self.reg.win.mount).unwrap_or(file).to_string_lossy().to_string();
        let name = format!("{}-{}", self.touched.len() + 1, file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let dest = self.dir.join(&name);
        std::fs::copy(file, &dest).map_err(|e| format!("Could not back up {rel}: {e}"))?;
        sync_file(&dest);
        self.session.backups.push((rel, name));
        self.touched.push(file.to_path_buf());
        Ok(())
    }

    fn record(&mut self, op: UndoOp) {
        self.session.ops.push(op);
    }

    /// Add or replace a value (creating its key if needed).
    pub fn set_value(&mut self, loc: &RegLoc, user: Option<&str>, value: RawValue, description: &str) -> Result<(), String> {
        let existed = self.reg.exists(loc, user);
        let before = self.reg.value(loc, &value.name, user);
        if before.as_ref() == Some(&value) {
            return Ok(()); // already so
        }
        let r = self.reg.win.locate(loc, user)?;
        self.backup(&r.file)?;
        if !existed {
            self.record(UndoOp { kind: UndoKind::KeyCreated, loc: loc.clone(), user: user.map(String::from), value_name: None, before: None, after: None, tree: None, description: description.into(), undone: false });
        }
        let (file, node) = self.reg.resolve(loc, user, true)?.ok_or("The key could not be created.")?;
        self.reg.raw(&file)?.set_value(node, &value)?;
        self.record(UndoOp {
            kind: UndoKind::ValueChanged,
            loc: loc.clone(),
            user: user.map(String::from),
            value_name: Some(value.name.clone()),
            before,
            after: Some(value),
            tree: None,
            description: description.into(),
            undone: false,
        });
        Ok(())
    }

    /// Delete a value. Missing values are not an error.
    pub fn delete_value(&mut self, loc: &RegLoc, user: Option<&str>, name: &str, description: &str) -> Result<bool, String> {
        let Some(before) = self.reg.value(loc, name, user) else { return Ok(false) };
        let r = self.reg.win.locate(loc, user)?;
        self.backup(&r.file)?;
        let (file, node) = self.reg.resolve(loc, user, false)?.ok_or("The key is gone.")?;
        self.reg.raw(&file)?.delete_value(node, name)?;
        self.record(UndoOp { kind: UndoKind::ValueChanged, loc: loc.clone(), user: user.map(String::from), value_name: Some(before.name.clone()), before: Some(before), after: None, tree: None, description: description.into(), undone: false });
        Ok(true)
    }

    /// Create an empty key.
    pub fn create_key(&mut self, loc: &RegLoc, user: Option<&str>, description: &str) -> Result<(), String> {
        if self.reg.exists(loc, user) {
            return Ok(());
        }
        let r = self.reg.win.locate(loc, user)?;
        self.backup(&r.file)?;
        self.reg.resolve(loc, user, true)?;
        self.record(UndoOp { kind: UndoKind::KeyCreated, loc: loc.clone(), user: user.map(String::from), value_name: None, before: None, after: None, tree: None, description: description.into(), undone: false });
        Ok(())
    }

    /// Delete a key and everything under it (recorded in full).
    pub fn delete_key(&mut self, loc: &RegLoc, user: Option<&str>, description: &str) -> Result<bool, String> {
        let Some((file, node)) = self.reg.resolve(loc, user, false)? else { return Ok(false) };
        let tree = capture(self.reg.raw(&file)?, node);
        if tree.count() > MAX_TREE_ITEMS {
            return Err(format!("{} is too large to delete with a full undo record.", loc.display()));
        }
        self.backup(&file)?;
        self.reg.raw(&file)?.delete_key(node)?;
        self.record(UndoOp { kind: UndoKind::KeyDeleted, loc: loc.clone(), user: user.map(String::from), value_name: None, before: None, after: None, tree: Some(tree), description: description.into(), undone: false });
        Ok(true)
    }

    pub fn has_changes(&self) -> bool {
        !self.session.ops.is_empty()
    }

    /// Save the journal, then write the hives to disk. Returns the session id
    /// (None when nothing changed; the empty backup folder is removed).
    pub fn finish(self) -> Result<Option<String>, String> {
        if self.session.ops.is_empty() {
            let _ = std::fs::remove_dir_all(&self.dir);
            return Ok(None);
        }
        let json = serde_json::to_vec_pretty(&self.session).map_err(|e| e.to_string())?;
        durable_write(&self.dir.join("manifest.json"), &json)?;
        self.reg.commit(&self.touched)?;
        for f in &self.touched {
            sync_file(f);
        }
        Ok(Some(self.session.id))
    }
}

/// A key's values and subkeys, recursively.
pub fn capture(h: &super::hivex::Hive, node: super::hivex::Node) -> KeyTree {
    KeyTree { name: h.name(node), values: h.values(node), subkeys: h.children(node).into_iter().map(|c| capture(h, c)).collect() }
}

fn restore_tree(h: &mut super::hivex::Hive, parent: super::hivex::Node, t: &KeyTree) -> Result<(), String> {
    let n = h.add_child(parent, &t.name)?;
    h.set_values(n, &t.values)?;
    for s in &t.subkeys {
        restore_tree(h, n, s)?;
    }
    Ok(())
}

/// Reverse changes of a session: all of them (`only` = None) or one, newest first.
/// The registry must belong to the same Windows (`uuid`).
pub fn undo(reg: &mut Registry, data: &Path, id: &str, only: Option<usize>, uuid: &str) -> Result<UndoSummary, String> {
    if !super::valid_id(id) {
        return Err("Unknown undo session.".into());
    }
    let dir = undo_dir(data).join(id);
    let mut session = load_session(&dir).ok_or("This undo record cannot be read.")?;
    if !session.windows_uuid.is_empty() && session.windows_uuid != uuid {
        return Err(format!("These changes were made to another Windows ({}). Open that one to undo them.", session.windows));
    }
    if !reg.writable() {
        return Err("Windows is open read-only. Mount it with changes allowed first.".into());
    }
    let mut touched: Vec<PathBuf> = Vec::new();
    let indices: Vec<usize> = match only {
        Some(i) if i < session.ops.len() => vec![i],
        Some(_) => return Err("That change is not in this record.".into()),
        None => (0..session.ops.len()).rev().collect(),
    };
    for i in indices {
        if session.ops[i].undone {
            continue;
        }
        let op = session.ops[i].clone();
        let user = op.user.as_deref();
        let r = reg.win.locate(&op.loc, user)?;
        match op.kind {
            UndoKind::ValueChanged => {
                let (file, node) = reg.resolve(&op.loc, user, true)?.ok_or("Key missing")?;
                let h = reg.raw(&file)?;
                match &op.before {
                    Some(v) => h.set_value(node, v)?,
                    None => {
                        h.delete_value(node, op.value_name.as_deref().unwrap_or(""))?;
                    }
                }
            }
            UndoKind::KeyCreated => {
                if let Some((file, node)) = reg.resolve(&op.loc, user, false)? {
                    let h = reg.raw(&file)?;
                    // Only an empty key goes: anything added since is kept.
                    if h.children(node).is_empty() && h.values(node).is_empty() {
                        h.delete_key(node)?;
                    }
                }
            }
            UndoKind::KeyDeleted => {
                let tree = op.tree.as_ref().ok_or("The deleted key was not recorded.")?;
                let parent = op.loc.split().map(|(p, _)| p).ok_or("Cannot restore a root key.")?;
                if reg.exists(&op.loc, user) {
                    return Err(format!("{} exists again; it was not overwritten.", op.loc.display()));
                }
                let (file, pnode) = reg.resolve(&parent, user, true)?.ok_or("Parent key missing")?;
                restore_tree(reg.raw(&file)?, pnode, tree)?;
            }
        }
        if !touched.contains(&r.file) {
            touched.push(r.file.clone());
        }
        session.ops[i].undone = true;
    }
    reg.commit(&touched)?;
    for f in &touched {
        sync_file(f);
    }
    durable_write(&dir.join("manifest.json"), &serde_json::to_vec_pretty(&session).map_err(|e| e.to_string())?)?;
    Ok(session.summary())
}

#[cfg(test)]
mod tests {
    use super::super::hivex::reg;
    use super::super::windows::testwin::{fake, SID};
    use super::super::windows::{Root, Windows};
    use super::*;

    #[test]
    fn changes_are_backed_up_journaled_and_undone() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let data = tempfile::tempdir().unwrap();
        let w = Windows::open(f.root()).unwrap();
        let run = RegLoc::new(Root::HKCU, r"Software\Microsoft\Windows\CurrentVersion\Run");
        let app = RegLoc::new(Root::HKLM, r"SOFTWARE\Gone App");

        // Set up: a Run value and a key with a subtree.
        {
            let mut reg = Registry::new(&w, true);
            let mut cs = ChangeSet::begin(&mut reg, data.path(), "setup", "UUID-1").unwrap();
            cs.set_value(&run, Some(SID), RawValue::string("Old", reg::SZ, r"C:\Gone\old.exe"), "").unwrap();
            cs.set_value(&app.child("Sub"), None, RawValue::dword("Deep", 7), "").unwrap();
            cs.set_value(&app, None, RawValue::string("", reg::SZ, "default"), "").unwrap();
            cs.finish().unwrap();
        }
        let original_ntuser = std::fs::read(f.ntuser("Sam")).unwrap();

        // Clean: delete the value and the key.
        let id = {
            let mut reg = Registry::new(&w, true);
            let mut cs = ChangeSet::begin(&mut reg, data.path(), "Clean 2 items", "UUID-1").unwrap();
            assert!(cs.delete_value(&run, Some(SID), "OLD", "Startup item").unwrap());
            assert!(cs.delete_key(&app, None, "Leftover").unwrap());
            assert!(!cs.delete_key(&app, None, "again").unwrap());
            cs.finish().unwrap().unwrap()
        };
        let mut reg = Registry::new(&w, false);
        assert!(reg.value(&run, "Old", Some(SID)).is_none());
        assert!(!reg.exists(&app, None));
        drop(reg);

        // Backups: the user's hive as it was before the clean.
        let s = load_session(&undo_dir(data.path()).join(&id)).unwrap();
        assert_eq!(s.ops.len(), 2);
        assert_eq!(s.backups.len(), 2);
        let (rel, name) = s.backups.iter().find(|(r, _)| r.ends_with("NTUSER.DAT")).unwrap();
        assert_eq!(rel, "Users/Sam/NTUSER.DAT");
        assert_eq!(std::fs::read(undo_dir(data.path()).join(&id).join(name)).unwrap(), original_ntuser);
        assert_eq!(sessions(data.path())[0].id, id);

        // Undo from another Windows is refused.
        let mut reg = Registry::new(&w, true);
        assert!(undo(&mut reg, data.path(), &id, None, "OTHER").is_err());
        // Undo one change, then the rest.
        let sum = undo(&mut reg, data.path(), &id, Some(0), "UUID-1").unwrap();
        assert!(sum.changes[0].undone && !sum.changes[1].undone);
        assert_eq!(reg.string(&run, "Old", Some(SID)).as_deref(), Some(r"C:\Gone\old.exe"));
        let sum = undo(&mut reg, data.path(), &id, None, "UUID-1").unwrap();
        assert!(sum.fully_undone);
        drop(reg);
        let mut reg = Registry::new(&w, false);
        assert_eq!(reg.string(&app, "", None).as_deref(), Some("default"));
        assert_eq!(reg.value(&app.child("Sub"), "Deep", None).unwrap().as_number(), Some(7));
    }

    #[test]
    fn read_only_and_no_op_sessions() {
        if !crate::offline::hivex_for_tests() {
            return;
        }
        let f = fake();
        let data = tempfile::tempdir().unwrap();
        let w = Windows::open(f.root()).unwrap();
        let mut ro = Registry::new(&w, false);
        assert!(ChangeSet::begin(&mut ro, data.path(), "x", "U").is_err());
        let mut rw = Registry::new(&w, true);
        let cs = ChangeSet::begin(&mut rw, data.path(), "nothing", "U").unwrap();
        assert_eq!(cs.finish().unwrap(), None);
        assert!(sessions(data.path()).is_empty());
    }
}
