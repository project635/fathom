//! Saved results, on the stick and on this PC, as one list, plus the
//! verified move that frees space on the stick.
//!
//! Both places use the same layout under a "Fathom" folder:
//!
//! ```text
//! Fathom/reports/     <name>.json + .html (+ .pdf)
//! Fathom/benchmarks/  <name>.json   one benchmark run
//! Fathom/stability/   <name>.json   one stability test
//! Fathom/snapshots/   <name>.json   the hardware, read at each boot
//! ```
//!
//! On the stick the folder is on FATHOM-DATA; on Windows the PC copy lives
//! wherever the person chose (Documents\Fathom by default).
//!
//! A move copies each file, flushes it to disk, reads both copies back and
//! compares their SHA-256. Only when every file of a result matches are the
//! stick's files deleted, so a failed or interrupted move never loses data.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::bench::model::BenchRun;
use crate::model::Snapshot;
use crate::report::{pc_label, Report, Verdict};
use crate::stress::model::{StressOutcome, StressRun};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum ItemKind {
    Report,
    Benchmark,
    Stability,
    Snapshot,
}

impl ItemKind {
    pub const ALL: [ItemKind; 4] = [
        ItemKind::Report,
        ItemKind::Benchmark,
        ItemKind::Stability,
        ItemKind::Snapshot,
    ];

    /// Sub-folder of "Fathom" that holds this kind.
    pub fn folder(self) -> &'static str {
        match self {
            ItemKind::Report => "reports",
            ItemKind::Benchmark => "benchmarks",
            ItemKind::Stability => "stability",
            ItemKind::Snapshot => "snapshots",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Place {
    Stick,
    Pc,
}

/// One saved result (a report is several files with the same name).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Item {
    /// "<place>/<folder>/<name>": unique, and how the UI refers to it.
    pub id: String,
    pub kind: ItemKind,
    pub place: Place,
    /// File name without extension.
    pub name: String,
    /// "ASUS ROG STRIX B650E-F GAMING WIFI"; empty when unknown.
    pub pc: String,
    /// Benchmark comparison key of the PC, when known.
    pub pc_key: Option<String>,
    /// When it was made (RFC 3339); empty if the file could not be read.
    pub date: String,
    /// "Healthy", "Passed, 15 min", "38 results"… empty if unreadable.
    pub summary: String,
    /// File names in the item's folder.
    pub files: Vec<String>,
    #[ts(type = "number")]
    pub bytes: u64,
    /// False when the JSON could not be read (it can still be moved).
    pub readable: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Space {
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub free: u64,
}

/// A connected Fathom stick (its FATHOM-DATA "Fathom" folder).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Stick {
    /// Full path of the Fathom folder, e.g. "E:\\Fathom".
    pub path: String,
    /// "E:" on Windows; the mount point elsewhere.
    pub drive: String,
    pub space: Option<Space>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct MoveFailure {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct MoveReport {
    pub moved: u32,
    #[ts(type = "number")]
    pub bytes: u64,
    pub failed: Vec<MoveFailure>,
    /// Stick space after the move.
    pub space: Option<Space>,
}

/// Total and free bytes on the volume holding `path`.
pub fn space(path: &Path) -> Option<Space> {
    Some(Space {
        total: fs4::total_space(path).ok()?,
        free: fs4::available_space(path).ok()?,
    })
}

/// True if `dir` looks like a Fathom data folder.
fn is_fathom_dir(dir: &Path) -> bool {
    dir.is_dir()
        && (dir.join("last-snapshot.json").is_file()
            || ItemKind::ALL.iter().any(|k| dir.join(k.folder()).is_dir()))
}

/// Connected sticks. `FATHOM_STICK` (a Fathom folder) overrides the search,
/// for tests and development on any OS.
pub fn find_sticks() -> Vec<Stick> {
    let mut dirs: Vec<(PathBuf, String)> = Vec::new();
    if let Ok(p) = std::env::var("FATHOM_STICK") {
        let p = PathBuf::from(p);
        if p.is_dir() {
            let drive = p
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            dirs.push((p, drive));
        }
    } else if cfg!(windows) {
        // FATHOM-DATA is exFAT, so Windows gives it a drive letter. A, B and C
        // are skipped: floppies and the system drive never hold the stick.
        for letter in b'D'..=b'Z' {
            let drive = format!("{}:", letter as char);
            let dir = PathBuf::from(format!("{drive}\\Fathom"));
            if is_fathom_dir(&dir) {
                dirs.push((dir, drive));
            }
        }
    } else {
        let dir = PathBuf::from("/var/lib/fathom/data/Fathom");
        if is_fathom_dir(&dir) {
            dirs.push((dir, "/var/lib/fathom/data".into()));
        }
    }
    dirs.into_iter()
        .map(|(dir, drive)| Stick {
            space: space(&dir),
            path: dir.display().to_string(),
            drive,
        })
        .collect()
}

/// A name the library accepts: plain characters only, so ids can never
/// point outside the Fathom folder.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Every saved result under `dir` (a Fathom folder), newest first.
pub fn scan(dir: &Path, place: Place) -> Vec<Item> {
    let mut out = Vec::new();
    for kind in ItemKind::ALL {
        let folder = dir.join(kind.folder());
        let Ok(rd) = std::fs::read_dir(&folder) else {
            continue;
        };
        // Group files by name (a report is .json + .html + .pdf).
        let mut groups: std::collections::BTreeMap<String, Vec<(String, u64)>> = Default::default();
        for e in rd.flatten() {
            let Some(file) = e.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(meta) = e.metadata() else { continue };
            // Skip folders, half-written files and anything with an odd name.
            if !meta.is_file()
                || !valid_name(&file)
                || file.ends_with(".tmp")
                || file.ends_with(".part")
            {
                continue;
            }
            let Some((stem, _)) = file.rsplit_once('.') else {
                continue;
            };
            groups
                .entry(stem.to_string())
                .or_default()
                .push((file.clone(), meta.len()));
        }
        for (name, files) in groups {
            let json = format!("{name}.json");
            if !files.iter().any(|(f, _)| *f == json) {
                continue; // every result has its JSON; stray files are left alone
            }
            let mut item = Item {
                id: format!("{}/{}/{name}", place_str(place), kind.folder()),
                kind,
                place,
                name: name.clone(),
                pc: String::new(),
                pc_key: None,
                date: String::new(),
                summary: String::new(),
                bytes: files.iter().map(|(_, n)| n).sum(),
                files: files.into_iter().map(|(f, _)| f).collect(),
                readable: false,
            };
            if let Ok(bytes) = std::fs::read(folder.join(&json)) {
                describe(&mut item, &bytes);
            }
            out.push(item);
        }
    }
    out.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
    out
}

fn place_str(p: Place) -> &'static str {
    match p {
        Place::Stick => "stick",
        Place::Pc => "pc",
    }
}

/// Fill in PC, date and summary from the item's JSON.
fn describe(item: &mut Item, bytes: &[u8]) {
    match item.kind {
        ItemKind::Report => {
            if let Ok(r) = serde_json::from_slice::<Report>(bytes) {
                item.pc = pc_label(&r.snapshot);
                item.pc_key = r.snapshot.bench_key.clone();
                item.date = r.generated_at;
                item.summary = match r.verdict {
                    Verdict::Healthy => "Healthy",
                    Verdict::NeedsAttention => "Needs attention",
                    Verdict::ProblemsFound => "Problems found",
                }
                .into();
                item.readable = true;
            }
        }
        ItemKind::Benchmark => {
            if let Ok(r) = serde_json::from_slice::<BenchRun>(bytes) {
                item.pc = r.machine.label;
                item.pc_key = Some(r.machine.key);
                item.date = r.started_at;
                item.summary = format!(
                    "{} result{}",
                    r.results.len(),
                    if r.results.len() == 1 { "" } else { "s" }
                );
                item.readable = true;
            }
        }
        ItemKind::Stability => {
            if let Ok(r) = serde_json::from_slice::<StressRun>(bytes) {
                item.pc = r.machine.label;
                item.pc_key = Some(r.machine.key);
                item.date = r.started_at;
                let outcome = match r.outcome {
                    StressOutcome::Passed => "Passed",
                    StressOutcome::Failed => "Failed",
                    StressOutcome::Overheated => "Stopped: too hot",
                    StressOutcome::Stopped => "Stopped",
                    StressOutcome::Running => "Did not finish",
                };
                item.summary = format!("{outcome}, {} min", (r.elapsed_s / 60.0).round() as u64);
                item.readable = true;
            }
        }
        ItemKind::Snapshot => {
            if let Ok(s) = serde_json::from_slice::<Snapshot>(bytes) {
                item.pc = pc_label(&s);
                item.pc_key = s.bench_key.clone();
                item.date = s.collected_at.clone();
                item.summary = s.cpu.brand.clone().unwrap_or_default();
                item.readable = true;
            }
        }
    }
}

/// Read one result's JSON, checked against a fresh scan of `dir` so the
/// UI can only open files the library listed.
pub fn read_json(dir: &Path, place: Place, id: &str) -> Option<Vec<u8>> {
    let item = scan(dir, place).into_iter().find(|i| i.id == id)?;
    std::fs::read(
        dir.join(item.kind.folder())
            .join(format!("{}.json", item.name)),
    )
    .ok()
}

/// A report's HTML (same checks as `read_json`).
pub fn read_report_html(dir: &Path, place: Place, id: &str) -> Option<String> {
    let item = scan(dir, place)
        .into_iter()
        .find(|i| i.id == id && i.kind == ItemKind::Report)?;
    std::fs::read_to_string(dir.join("reports").join(format!("{}.html", item.name))).ok()
}

/// Save the hardware read at boot as snapshots/<date>_<pc>.json.
pub fn save_snapshot(dir: &Path, s: &Snapshot) -> std::io::Result<PathBuf> {
    let folder = dir.join(ItemKind::Snapshot.folder());
    std::fs::create_dir_all(&folder)?;
    let label = pc_label(s);
    let name = crate::report::file_name(&s.collected_at, &label);
    let path = folder.join(format!("{name}.json"));
    let tmp = folder.join(format!("{name}.json.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(s).unwrap_or_default())?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

fn sha256(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

/// Copy `src` to `dst` through a ".part" file, flushed to disk, then compare
/// both files' SHA-256 read back from disk.
fn copy_verified(src: &Path, dst: &Path) -> Result<(), String> {
    let part = dst.with_file_name(format!(
        "{}.part",
        dst.file_name().and_then(|n| n.to_str()).unwrap_or("file")
    ));
    let result = (|| -> std::io::Result<bool> {
        let mut input = File::open(src)?;
        let mut out = File::create(&part)?;
        std::io::copy(&mut input, &mut out)?;
        out.flush()?;
        out.sync_all()?;
        drop(out);
        std::fs::rename(&part, dst)?;
        Ok(sha256(src)? == sha256(dst)?)
    })();
    match result {
        Ok(true) => Ok(()),
        Ok(false) => {
            let _ = std::fs::remove_file(dst);
            Err("the copy did not match the original".into())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e.to_string())
        }
    }
}

/// Pick the name to use on the PC: the same name, unless a different result
/// already has it (then name-2, name-3…). Identical files are reused.
fn target_name(dest: &Path, item: &Item, src: &Path) -> String {
    let same = |name: &str| {
        item.files.iter().all(|f| {
            let ext = f.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            let d = dest.join(format!("{name}.{ext}"));
            !d.exists() || matches!((sha256(&src.join(f)), sha256(&d)), (Ok(a), Ok(b)) if a == b)
        })
    };
    if same(&item.name) {
        return item.name.clone();
    }
    (2..)
        .map(|n| format!("{}-{n}", item.name))
        .find(|n| same(n))
        .unwrap_or_default()
}

/// Move results from the stick's Fathom folder to the PC's. Each result is
/// copied and verified as a whole before any of its files leave the stick.
pub fn move_to_pc(stick: &Path, pc: &Path, ids: &[String]) -> MoveReport {
    let items = scan(stick, Place::Stick);
    let mut report = MoveReport::default();
    for id in ids {
        let Some(item) = items.iter().find(|i| &i.id == id) else {
            report.failed.push(MoveFailure {
                id: id.clone(),
                reason: "It is no longer on the stick.".into(),
            });
            continue;
        };
        let src = stick.join(item.kind.folder());
        let dest = pc.join(item.kind.folder());
        if let Err(e) = std::fs::create_dir_all(&dest) {
            report.failed.push(MoveFailure {
                id: id.clone(),
                reason: format!("Could not create {} ({e}).", dest.display()),
            });
            continue;
        }
        let name = target_name(&dest, item, &src);
        let mut copied = Vec::new();
        let mut error = None;
        for f in &item.files {
            let ext = f.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            let to = dest.join(format!("{name}.{ext}"));
            if let Err(e) = copy_verified(&src.join(f), &to) {
                error = Some(format!("Copying {f} failed: {e}."));
                break;
            }
            copied.push(to);
        }
        if let Some(reason) = error {
            // Leave the stick untouched; remove the partial copy unless it
            // was already on the PC before (same name reused).
            if name != item.name || copied.is_empty() {
                for c in copied {
                    let _ = std::fs::remove_file(c);
                }
            }
            report.failed.push(MoveFailure {
                id: id.clone(),
                reason,
            });
            continue;
        }
        // Verified: now remove the stick's copy.
        let not_deleted: Vec<_> = item
            .files
            .iter()
            .filter(|f| std::fs::remove_file(src.join(f)).is_err())
            .collect();
        if not_deleted.is_empty() {
            report.moved += 1;
            report.bytes += item.bytes;
        } else {
            report.failed.push(MoveFailure {
                id: id.clone(),
                reason: format!(
                    "Copied and checked, but {} could not be deleted from the stick. Is it write-protected?",
                    not_deleted.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                ),
            });
        }
    }
    report.space = space(stick);
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stick folder with one of each kind, from the sample data.
    fn stick() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let snap = crate::sample::snapshot();
        save_snapshot(d, &snap).unwrap();
        let run = crate::sample::bench_runs().remove(0);
        let fb = d.join("benchmarks");
        std::fs::create_dir_all(&fb).unwrap();
        std::fs::write(
            fb.join("20261129T1500-abc.json"),
            serde_json::to_vec(&run).unwrap(),
        )
        .unwrap();
        let fs = d.join("stability");
        std::fs::create_dir_all(&fs).unwrap();
        std::fs::write(
            fs.join("20261129T1510-abc.json"),
            serde_json::to_vec(&crate::sample::stress_run()).unwrap(),
        )
        .unwrap();
        let r = crate::report::build(
            snap,
            Some(run),
            Some(crate::sample::stress_run()),
            false,
            Some("quick"),
        );
        let fr = d.join("reports");
        std::fs::create_dir_all(&fr).unwrap();
        std::fs::write(
            fr.join("2026-11-29_15-20_sample.json"),
            serde_json::to_vec(&r).unwrap(),
        )
        .unwrap();
        std::fs::write(
            fr.join("2026-11-29_15-20_sample.html"),
            crate::report::to_html(&r),
        )
        .unwrap();
        std::fs::write(fr.join("2026-11-29_15-20_sample.pdf"), b"%PDF-1.7 test").unwrap();
        // Noise that must be ignored.
        std::fs::write(fr.join("stray.pdf"), b"x").unwrap();
        std::fs::write(fr.join("half.json.tmp"), b"x").unwrap();
        t
    }

    #[test]
    fn scans_every_kind() {
        let t = stick();
        let items = scan(t.path(), Place::Stick);
        let kinds: Vec<_> = items.iter().map(|i| i.kind).collect();
        for k in ItemKind::ALL {
            assert!(kinds.contains(&k), "{k:?} missing from {kinds:?}");
        }
        assert_eq!(items.len(), 4, "stray and .tmp files are ignored");
        let report = items.iter().find(|i| i.kind == ItemKind::Report).unwrap();
        assert_eq!(report.files.len(), 3);
        assert!(report.readable && !report.pc.is_empty() && !report.summary.is_empty());
        assert!(items
            .iter()
            .all(|i| i.id.starts_with("stick/") && !i.date.is_empty()));
    }

    #[test]
    fn verified_move_empties_the_stick() {
        let t = stick();
        let pc = tempfile::tempdir().unwrap();
        let items = scan(t.path(), Place::Stick);
        let originals: Vec<(String, [u8; 32])> = items
            .iter()
            .flat_map(|i| {
                i.files.iter().map(|f| {
                    (
                        format!("{}/{f}", i.kind.folder()),
                        sha256(&t.path().join(i.kind.folder()).join(f)).unwrap(),
                    )
                })
            })
            .collect();
        let ids: Vec<_> = items.iter().map(|i| i.id.clone()).collect();
        let r = move_to_pc(t.path(), pc.path(), &ids);
        assert_eq!(r.moved, 4, "{:?}", r.failed);
        assert!(r.failed.is_empty());
        assert!(scan(t.path(), Place::Stick).is_empty());
        // Every file arrived intact.
        for (rel, hash) in originals {
            assert_eq!(sha256(&pc.path().join(&rel)).unwrap(), hash, "{rel}");
        }
        assert_eq!(scan(pc.path(), Place::Pc).len(), 4);
        // The stray file stays on the stick.
        assert!(t.path().join("reports/stray.pdf").exists());
    }

    #[test]
    fn same_name_different_result_is_kept_apart() {
        let t = stick();
        let pc = tempfile::tempdir().unwrap();
        let item = scan(t.path(), Place::Stick)
            .into_iter()
            .find(|i| i.kind == ItemKind::Stability)
            .unwrap();
        std::fs::create_dir_all(pc.path().join("stability")).unwrap();
        std::fs::write(
            pc.path().join("stability").join(&item.files[0]),
            b"{\"other\":1}",
        )
        .unwrap();
        let r = move_to_pc(t.path(), pc.path(), std::slice::from_ref(&item.id));
        assert_eq!(r.moved, 1);
        assert!(pc
            .path()
            .join("stability")
            .join(format!("{}-2.json", item.name))
            .exists());
        assert_eq!(
            std::fs::read(pc.path().join("stability").join(&item.files[0])).unwrap(),
            b"{\"other\":1}"
        );
    }

    #[test]
    fn unknown_or_escaping_ids_move_nothing() {
        let t = stick();
        let pc = tempfile::tempdir().unwrap();
        let r = move_to_pc(
            t.path(),
            pc.path(),
            &["stick/reports/../../etc".into(), "nope".into()],
        );
        assert_eq!((r.moved, r.failed.len()), (0, 2));
        assert_eq!(scan(t.path(), Place::Stick).len(), 4);
        assert!(read_json(t.path(), Place::Stick, "stick/../x").is_none());
    }

    #[test]
    fn names_are_plain() {
        assert!(valid_name("2026-11-29_15-20_asus-rog.json"));
        for bad in ["", "..", ".hidden", "a/b.json", "a\\b.json", "c:x.json"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }
}
