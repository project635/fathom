//! The lock in the app: where it lives, unlocking, and the Security page.
//!
//! On the stick the lock is FATHOM-DATA/Fathom/lock.json. Fathom for Windows
//! uses the plugged-in stick's copy and keeps a copy in its own settings
//! folder, so it still asks on a PC where the stick is not plugged in. When
//! the stick is there it decides: a lock removed on the stick is removed
//! from the PC copy too.
//!
//! Commands that show or change anything call `require` first, so a locked
//! session gets nothing even if the page were bypassed.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use fathom_core::lock::{self, LockStatus, Pairing, Saved, UnlockResult};
use tauri::Manager;

#[derive(Default)]
pub struct Gate {
    unlocked: AtomicBool,
    /// Setup in progress: the secret shown as a QR code, not saved yet.
    pairing: Mutex<Option<String>>,
}

/// The folder holding lock.json for this session.
fn dir(app: &tauri::AppHandle) -> PathBuf {
    if let Ok(d) = std::env::var("FATHOM_LOCK_DIR") {
        return PathBuf::from(d);
    }
    if !crate::viewer::active() {
        return lock::stick_dir();
    }
    let cache = app.path().app_config_dir().unwrap_or_else(|_| PathBuf::from("."));
    match fathom_core::library::find_sticks().into_iter().next() {
        Some(stick) => {
            // The stick decides; keep the PC's copy in step with it.
            let on_stick = PathBuf::from(&stick.path);
            match std::fs::read(on_stick.join(lock::LOCK_FILE)) {
                Ok(b) => {
                    let _ = std::fs::create_dir_all(&cache);
                    let _ = std::fs::write(cache.join(lock::LOCK_FILE), b);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let _ = std::fs::remove_file(cache.join(lock::LOCK_FILE));
                }
                Err(_) => {}
            }
            on_stick
        }
        None => cache,
    }
}

impl Gate {
    pub fn is_unlocked(&self, app: &tauri::AppHandle) -> bool {
        self.unlocked.load(Ordering::SeqCst) || matches!(lock::load(&dir(app)), Saved::None)
    }
}

/// For commands that show or change anything: refuse while locked.
pub fn require(app: &tauri::AppHandle) -> Result<(), String> {
    if app.state::<Gate>().is_unlocked(app) {
        Ok(())
    } else {
        Err("Fathom is locked.".into())
    }
}

#[tauri::command(async)]
pub fn lock_status(app: tauri::AppHandle, gate: tauri::State<'_, Gate>) -> LockStatus {
    let d = dir(&app);
    let st = lock::load_state(&d);
    let wait = (st.wait_until - lock::now()).max(0) as u32;
    let location = Some(d.join(lock::LOCK_FILE).display().to_string());
    match lock::load(&d) {
        Saved::None => LockStatus { enabled: false, unlocked: true, wait_secs: 0, damaged: false, recovery_left: 0, location },
        Saved::Damaged => LockStatus { enabled: true, unlocked: false, wait_secs: wait, damaged: true, recovery_left: 0, location },
        Saved::Lock(l) => LockStatus {
            enabled: true,
            unlocked: gate.unlocked.load(Ordering::SeqCst),
            wait_secs: wait,
            damaged: false,
            recovery_left: l.recovery.len() as u32,
            location,
        },
    }
}

#[tauri::command(async)]
pub fn lock_unlock(app: tauri::AppHandle, gate: tauri::State<'_, Gate>, input: String) -> UnlockResult {
    let d = dir(&app);
    let r = lock::try_unlock(&d, &input);
    if r.ok {
        gate.unlocked.store(true, Ordering::SeqCst);
    }
    r
}

/// Lock this session now (the lock stays set up).
#[tauri::command]
pub fn lock_now(gate: tauri::State<'_, Gate>) {
    gate.unlocked.store(false, Ordering::SeqCst);
}

/// Step 2 of setup (or setting up a new phone): a new secret as a QR code.
#[tauri::command(async)]
pub fn lock_pair_start(app: tauri::AppHandle, gate: tauri::State<'_, Gate>) -> Result<Pairing, String> {
    require(&app)?;
    let p = lock::new_pairing("Fathom stick");
    *gate.pairing.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.secret.clone());
    Ok(p)
}

/// Step 3: the first code from the app confirms it; saves the lock with the
/// PIN and returns the recovery codes (shown once).
#[tauri::command(async)]
pub fn lock_pair_finish(app: tauri::AppHandle, gate: tauri::State<'_, Gate>, code: String, pin: String) -> Result<Vec<String>, String> {
    require(&app)?;
    let secret = gate.pairing.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("Start the setup again.")?;
    let (lock_file, codes) = lock::finish_setup(&secret, &code, &pin, lock::now())?;
    let d = dir(&app);
    lock::save(&d, &lock_file)?;
    lock::save_state(&d, &Default::default());
    *gate.pairing.lock().unwrap_or_else(|e| e.into_inner()) = None;
    gate.unlocked.store(true, Ordering::SeqCst);
    sync_cache(&app);
    Ok(codes)
}

#[tauri::command(async)]
pub fn lock_change_pin(app: tauri::AppHandle, pin: String) -> Result<(), String> {
    require(&app)?;
    let d = dir(&app);
    let Saved::Lock(mut l) = lock::load(&d) else { return Err("There is no lock to change.".into()) };
    l.set_pin(&pin)?;
    lock::save(&d, &l)?;
    sync_cache(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn lock_new_recovery(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    require(&app)?;
    let d = dir(&app);
    let Saved::Lock(mut l) = lock::load(&d) else { return Err("There is no lock.".into()) };
    let codes = l.new_recovery();
    lock::save(&d, &l)?;
    sync_cache(&app);
    Ok(codes)
}

/// Turn the lock off: asks for a code, PIN or recovery code once more.
#[tauri::command(async)]
pub fn lock_disable(app: tauri::AppHandle, input: String) -> Result<(), String> {
    require(&app)?;
    let d = dir(&app);
    let r = lock::try_unlock(&d, &input);
    if !r.ok {
        return Err(r.message.unwrap_or_else(|| "That is not right.".into()));
    }
    lock::remove(&d)?;
    sync_cache(&app);
    Ok(())
}

/// Fathom for Windows: the PC copy follows the stick after a change.
fn sync_cache(app: &tauri::AppHandle) {
    if crate::viewer::active() {
        let _ = dir(app);
    }
}
