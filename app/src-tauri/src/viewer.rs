//! Viewer mode: Fathom running inside Windows (or with FATHOM_VIEWER=1).
//!
//! There is no fathomd here. Results come from the plugged-in stick's
//! FATHOM-DATA folder and from the PC folder they were moved to, listed
//! together by `fathom_core::library`. Every file the UI asks for is looked
//! up by id in a fresh scan, so the UI can never name an arbitrary path.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use fathom_core::bench::model::BenchRun;
use fathom_core::library::{self, Item, ItemKind, MoveReport, Place, Stick};
use fathom_core::model::Snapshot;
use fathom_core::stress::model::StressRun;
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

/// True when this build shows saved results instead of reading the machine
/// through fathomd: always off Linux; on Linux only with FATHOM_VIEWER=1.
pub fn active() -> bool {
    !cfg!(target_os = "linux") || std::env::var("FATHOM_VIEWER").is_ok_and(|v| v == "1")
}

/// Settings kept in the app's config folder (%APPDATA%\dev.project635.fathom).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    /// Where moved results live; None = Documents\Fathom.
    pub pc_folder: Option<String>,
}

pub struct ViewerState {
    pub settings: Mutex<Settings>,
    file: Option<PathBuf>,
    default_folder: PathBuf,
}

impl ViewerState {
    pub fn load(app: &tauri::AppHandle) -> ViewerState {
        let file = app.path().app_config_dir().ok().map(|d| d.join("settings.json"));
        let settings = file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // FATHOM_PC_FOLDER lets tests point the PC side at a temporary folder.
        let default_folder = std::env::var("FATHOM_PC_FOLDER").map(PathBuf::from).unwrap_or_else(|_| {
            app.path().document_dir().unwrap_or_else(|_| PathBuf::from(".")).join("Fathom")
        });
        ViewerState { settings: Mutex::new(settings), file, default_folder }
    }

    pub fn pc_folder(&self) -> PathBuf {
        let s = self.settings.lock().unwrap_or_else(|p| p.into_inner());
        s.pc_folder.as_ref().map(PathBuf::from).unwrap_or_else(|| self.default_folder.clone())
    }

    fn save(&self) -> Result<(), String> {
        let Some(f) = &self.file else { return Err("No settings folder is available.".into()) };
        let s = self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(f, serde_json::to_vec_pretty(&s).unwrap_or_default()).map_err(|e| e.to_string())
    }
}

/// Everything the Results page shows.
#[derive(Serialize)]
pub struct Library {
    sticks: Vec<Stick>,
    /// The stick whose results are listed (the first one found).
    stick: Option<Stick>,
    pc_folder: String,
    items: Vec<Item>,
}

fn first_stick() -> Option<Stick> {
    library::find_sticks().into_iter().next()
}

/// Results on the stick and on this PC, newest first.
fn all_items(pc: &Path) -> Vec<Item> {
    let mut items = first_stick().map(|s| library::scan(Path::new(&s.path), Place::Stick)).unwrap_or_default();
    items.extend(library::scan(pc, Place::Pc));
    items.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
    items
}

/// The Fathom folder an id lives in ("stick/…" or "pc/…").
fn folder_of(id: &str, pc: &Path) -> Option<(PathBuf, Place)> {
    match id.split('/').next()? {
        "stick" => Some((PathBuf::from(first_stick()?.path), Place::Stick)),
        "pc" => Some((pc.to_path_buf(), Place::Pc)),
        _ => None,
    }
}

fn read_item<T: serde::de::DeserializeOwned>(id: &str, pc: &Path) -> Result<T, String> {
    let (dir, place) = folder_of(id, pc).ok_or("That result is no longer available.")?;
    let bytes = library::read_json(&dir, place, id).ok_or("That result is no longer available.")?;
    serde_json::from_slice(&bytes).map_err(|e| format!("The file could not be read ({e})."))
}

#[tauri::command(async)]
pub fn library_list(state: tauri::State<'_, ViewerState>) -> Library {
    let pc = state.pc_folder();
    let sticks = library::find_sticks();
    Library {
        stick: sticks.first().cloned(),
        sticks,
        pc_folder: pc.display().to_string(),
        items: all_items(&pc),
    }
}

/// Verified move of results from the stick to the PC folder.
#[tauri::command(async)]
pub fn library_move(ids: Vec<String>, state: tauri::State<'_, ViewerState>) -> Result<MoveReport, String> {
    let stick = first_stick().ok_or("The Fathom stick is not plugged in.")?;
    let pc = state.pc_folder();
    std::fs::create_dir_all(&pc).map_err(|e| format!("Could not create {} ({e}).", pc.display()))?;
    Ok(library::move_to_pc(Path::new(&stick.path), &pc, &ids))
}

#[tauri::command(async)]
pub fn library_snapshot(id: String, state: tauri::State<'_, ViewerState>) -> Result<Snapshot, String> {
    read_item(&id, &state.pc_folder())
}

#[tauri::command(async)]
pub fn library_stability(id: String, state: tauri::State<'_, ViewerState>) -> Result<StressRun, String> {
    read_item(&id, &state.pc_folder())
}

#[tauri::command(async)]
pub fn library_report_html(id: String, state: tauri::State<'_, ViewerState>) -> Result<String, String> {
    let pc = state.pc_folder();
    let (dir, place) = folder_of(&id, &pc).ok_or("That report is no longer available.")?;
    library::read_report_html(&dir, place, &id).ok_or_else(|| "That report is no longer available.".into())
}

/// Every benchmark run on the stick and the PC (for Compare PCs).
pub fn bench_runs(state: &ViewerState) -> Vec<BenchRun> {
    let pc = state.pc_folder();
    let mut runs: Vec<BenchRun> = all_items(&pc)
        .iter()
        .filter(|i| i.kind == ItemKind::Benchmark && i.readable)
        .filter_map(|i| read_item(&i.id, &pc).ok())
        .collect();
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    runs
}

/// The newest saved hardware record, used when the app opens.
pub fn newest_snapshot(state: &ViewerState) -> Option<Snapshot> {
    let pc = state.pc_folder();
    all_items(&pc)
        .iter()
        .filter(|i| i.kind == ItemKind::Snapshot && i.readable)
        .find_map(|i| read_item(&i.id, &pc).ok())
}

/// The newest stability run.
pub fn newest_stability(state: &ViewerState) -> Option<StressRun> {
    let pc = state.pc_folder();
    all_items(&pc)
        .iter()
        .filter(|i| i.kind == ItemKind::Stability && i.readable)
        .find_map(|i| read_item(&i.id, &pc).ok())
}

/// Ask for the PC folder with the system folder picker; returns the new path
/// (None if the person cancelled).
#[tauri::command(async)]
pub fn choose_pc_folder(app: tauri::AppHandle, state: tauri::State<'_, ViewerState>) -> Result<Option<String>, String> {
    let Some(picked) = app.dialog().file().set_directory(state.pc_folder()).blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    state.settings.lock().unwrap_or_else(|p| p.into_inner()).pc_folder = Some(path.display().to_string());
    state.save()?;
    Ok(Some(path.display().to_string()))
}

/// Open the PC folder in Explorer (or the desktop's file manager).
#[tauri::command(async)]
pub fn open_pc_folder(state: tauri::State<'_, ViewerState>) -> Result<(), String> {
    let dir = state.pc_folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// --- Hivewright (Fathom for Windows) -------------------------------------------------
// The stick carries Hivewright.exe next to Fathom.exe on FATHOM-DATA. Fathom
// for Windows finds it next to itself, or on a plugged-in stick, and starts
// it (both run as administrator, so it starts without another prompt).

/// Where Hivewright.exe is, if Fathom can find it.
fn hivewright_exe() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("Hivewright.exe")));
    let on_sticks = library::find_sticks().into_iter().filter_map(|s| Path::new(&s.path).parent().map(|d| d.join("Hivewright.exe")));
    beside.into_iter().chain(on_sticks).find(|p| p.is_file())
}

/// The path shown on the Hivewright page, or null when it cannot be found.
#[tauri::command(async)]
pub fn hivewright_path() -> Option<String> {
    hivewright_exe().map(|p| p.display().to_string())
}

#[tauri::command(async)]
pub fn hivewright_launch() -> Result<(), String> {
    let exe = hivewright_exe().ok_or("Hivewright.exe was not found next to Fathom or on a Fathom stick. Plug in the stick and try again.")?;
    std::process::Command::new(&exe)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start Hivewright: {e}"))
}
