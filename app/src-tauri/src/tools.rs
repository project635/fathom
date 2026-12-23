//! Stick-only tools: the Drives panel, the Terminal, and Hivewright working
//! on an installed Windows' registry while Windows is not running.
//!
//! Mounting needs root and goes through the `fathom-drives` helper (sudo).
//! The terminal is a root shell (sudo runs `/usr/lib/fathom/root-shell`).
//! Hivewright edits the hive files on a mounted partition from this process;
//! the partition is mounted with the kiosk user as owner, so no root is
//! needed for that. Backups and the undo journal go to FATHOM-DATA.
//!
//! Off Linux (Fathom for Windows) these commands answer with an error.

use fathom_core::offline::{
    adminacct::AdminAccount,
    drives::Disk,
    editor::{EditorChange, EditorRoot, KeyView},
    journal::UndoSummary,
    scan::{CleanResult, Finding, ScanReport},
    tweaks::{TweakAction, TweakView},
    windows::{RegLoc, WinInfo},
};

#[cfg(target_os = "linux")]
pub use imp::Tools;

/// Off Linux there is no state to keep (a field, so `default()` reads the same on every OS).
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub struct Tools {
    _none: (),
}

/// Hivewright's view of the open Windows.
#[derive(serde::Serialize)]
pub struct OpenWindows {
    pub partition: String,
    pub mount: String,
    pub writable: bool,
    pub info: WinInfo,
}

#[derive(serde::Serialize)]
pub struct TweakList {
    pub tweaks: Vec<TweakView>,
    pub categories: Vec<String>,
}

macro_rules! stick_only {
    ($($name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty;)*) => {
        $(
            #[tauri::command(async)]
            #[allow(unused_variables)]
            pub fn $name(state: tauri::State<'_, Tools>, app: tauri::AppHandle, $($arg: $ty),*) -> Result<$ret, String> {
                #[cfg(target_os = "linux")]
                { imp::$name(&state, &app, $($arg),*) }
                #[cfg(not(target_os = "linux"))]
                { Err("Only available when Fathom runs from the USB stick.".into()) }
            }
        )*
    };
}

stick_only! {
    drives_list() -> Vec<Disk>;
    drive_mount(name: String, write: bool) -> String;
    drive_unmount(name: String) -> ();
    drive_unlock(name: String, key: String) -> ();
    drive_lock(name: String) -> ();
    term_open(cwd: Option<String>) -> u32;
    term_write(id: u32, data: String) -> ();
    term_resize(id: u32, cols: u16, rows: u16) -> ();
    term_close(id: u32) -> ();
    hw_open(partition: String) -> OpenWindows;
    hw_close() -> ();
    hw_current() -> Option<OpenWindows>;
    hw_scan(expert: bool) -> ScanReport;
    hw_clean(findings: Vec<Finding>) -> CleanResult;
    hw_tweaks(user: Option<String>) -> TweakList;
    hw_tweak_apply(id: String, action: TweakAction, users: Vec<String>) -> Option<String>;
    hw_admin_status() -> AdminAccount;
    hw_admin_set(enable: bool) -> Option<String>;
    hw_editor_roots() -> Vec<EditorRoot>;
    hw_editor_key(loc: RegLoc, user: Option<String>) -> KeyView;
    hw_editor_change(loc: RegLoc, user: Option<String>, change: EditorChange) -> Option<String>;
    hw_undo_list() -> Vec<UndoSummary>;
    hw_undo(id: String, index: Option<u32>) -> UndoSummary;
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command};
    use std::sync::Mutex;

    use base64::Engine as _;
    use fathom_core::offline::{adminacct, drives, editor, journal, scan, tweaks, windows::Registry, windows::Windows};
    use tauri::Emitter;

    /// FATHOM-DATA: backups and the undo journal live here.
    const DATA: &str = "/var/lib/fathom/data";
    const ROOT_SHELL: &str = "/usr/lib/fathom/root-shell";

    struct Term {
        master: std::fs::File,
        child: Child,
    }

    struct Open {
        partition: String,
        mount: PathBuf,
        uuid: String,
        writable: bool,
        win: Windows,
    }

    #[derive(Default)]
    pub struct Tools {
        terms: Mutex<HashMap<u32, Term>>,
        next: Mutex<u32>,
        open: Mutex<Option<Open>>,
    }

    fn data_dir() -> Result<PathBuf, String> {
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        if mounts.lines().any(|l| l.split_whitespace().nth(1) == Some(DATA)) || std::env::var("FATHOM_TOOLS_DATA").is_ok() {
            Ok(std::env::var("FATHOM_TOOLS_DATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(DATA)))
        } else {
            Err("FATHOM-DATA is not available, so Hivewright has nowhere to keep its backups. Changes are disabled; scanning and browsing still work.".into())
        }
    }

    // --- Drives ---------------------------------------------------------------------

    pub fn drives_list(_: &Tools, _: &tauri::AppHandle) -> Result<Vec<Disk>, String> {
        drives::list()
    }
    pub fn drive_mount(t: &Tools, _: &tauri::AppHandle, name: String, write: bool) -> Result<String, String> {
        // Hivewright holds hive files open; it reopens after a switch.
        close_if(t, &name);
        drives::mount(&name, write)
    }
    pub fn drive_unmount(t: &Tools, _: &tauri::AppHandle, name: String) -> Result<(), String> {
        close_if(t, &name);
        drives::unmount(&name)
    }
    pub fn drive_unlock(_: &Tools, _: &tauri::AppHandle, name: String, key: String) -> Result<(), String> {
        drives::unlock(&name, &key)
    }
    pub fn drive_lock(t: &Tools, _: &tauri::AppHandle, name: String) -> Result<(), String> {
        close_if(t, &name);
        drives::lock(&name)
    }

    fn close_if(t: &Tools, name: &str) {
        let mut o = t.open.lock().unwrap_or_else(|p| p.into_inner());
        if o.as_ref().is_some_and(|x| x.partition == name) {
            *o = None;
        }
    }

    // --- Terminal: a root shell on a pseudo-terminal ---------------------------------

    pub fn term_open(t: &Tools, app: &tauri::AppHandle, cwd: Option<String>) -> Result<u32, String> {
        let dir = cwd.filter(|d| Path::new(d).is_dir()).unwrap_or_else(|| "/root".into());
        let (mut master, mut slave): (libc::c_int, libc::c_int) = (0, 0);
        // SAFETY: openpty fills two fds; we own and close them.
        if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), std::ptr::null()) } != 0 {
            return Err(format!("Could not open a terminal: {}", std::io::Error::last_os_error()));
        }
        let master = unsafe { OwnedFd::from_raw_fd(master) };
        let slave = unsafe { OwnedFd::from_raw_fd(slave) };
        let mut cmd = Command::new("sudo");
        cmd.args(["-n", ROOT_SHELL, &dir]).env("TERM", "xterm-256color");
        cmd.stdin(slave.try_clone().map_err(|e| e.to_string())?);
        cmd.stdout(slave.try_clone().map_err(|e| e.to_string())?);
        cmd.stderr(slave.try_clone().map_err(|e| e.to_string())?);
        // SAFETY: only async-signal-safe calls between fork and exec.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().map_err(|e| format!("Could not start the shell: {e}"))?;
        drop(slave);
        let file = std::fs::File::from(master);
        let mut reader = file.try_clone().map_err(|e| e.to_string())?;
        let id = {
            let mut n = t.next.lock().unwrap_or_else(|p| p.into_inner());
            *n += 1;
            *n
        };
        let app = app.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = base64::engine::general_purpose::STANDARD.encode(&buf[..n]);
                        let _ = app.emit("term-output", serde_json::json!({ "id": id, "data": data }));
                    }
                }
            }
            let _ = app.emit("term-exit", serde_json::json!({ "id": id }));
        });
        t.terms.lock().unwrap_or_else(|p| p.into_inner()).insert(id, Term { master: file, child });
        Ok(id)
    }

    pub fn term_write(t: &Tools, _: &tauri::AppHandle, id: u32, data: String) -> Result<(), String> {
        let mut terms = t.terms.lock().unwrap_or_else(|p| p.into_inner());
        let term = terms.get_mut(&id).ok_or("That terminal is closed.")?;
        term.master.write_all(data.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn term_resize(t: &Tools, _: &tauri::AppHandle, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let terms = t.terms.lock().unwrap_or_else(|p| p.into_inner());
        let term = terms.get(&id).ok_or("That terminal is closed.")?;
        let ws = libc::winsize { ws_row: rows.max(1), ws_col: cols.max(1), ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: valid fd and winsize.
        unsafe { libc::ioctl(term.master.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
        Ok(())
    }

    pub fn term_close(t: &Tools, _: &tauri::AppHandle, id: u32) -> Result<(), String> {
        if let Some(mut term) = t.terms.lock().unwrap_or_else(|p| p.into_inner()).remove(&id) {
            // Closing the master hangs up the shell (SIGHUP); reap it.
            drop(term.master);
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(500));
                if matches!(term.child.try_wait(), Ok(None)) {
                    let _ = term.child.kill();
                }
                let _ = term.child.wait();
            });
        }
        Ok(())
    }

    // --- Hivewright ---------------------------------------------------------------------

    fn view(o: &Open) -> OpenWindows {
        OpenWindows { partition: o.partition.clone(), mount: o.mount.to_string_lossy().into(), writable: o.writable, info: o.win.info.clone() }
    }

    pub fn hw_open(t: &Tools, _: &tauri::AppHandle, partition: String) -> Result<OpenWindows, String> {
        let disks = drives::list()?;
        let p = disks.iter().flat_map(|d| d.partitions.iter()).find(|p| p.name == partition).ok_or("That partition is gone.")?;
        let mount = PathBuf::from(p.mount.clone().ok_or("Mount the partition first.")?);
        let win = Windows::open(&mount)?;
        let open = Open { partition, uuid: p.uuid.clone().unwrap_or_default(), writable: p.writable, mount, win };
        let v = view(&open);
        *t.open.lock().unwrap_or_else(|p| p.into_inner()) = Some(open);
        Ok(v)
    }

    pub fn hw_close(t: &Tools, _: &tauri::AppHandle) -> Result<(), String> {
        *t.open.lock().unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }

    pub fn hw_current(t: &Tools, _: &tauri::AppHandle) -> Result<Option<OpenWindows>, String> {
        Ok(t.open.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(view))
    }

    /// Run `f` with the open Windows; writable registry only when mounted read-write.
    fn with<R>(t: &Tools, write: bool, f: impl FnOnce(&Open, &mut Registry) -> Result<R, String>) -> Result<R, String> {
        let guard = t.open.lock().unwrap_or_else(|p| p.into_inner());
        let o = guard.as_ref().ok_or("Open a Windows installation first.")?;
        if write && !o.writable {
            return Err("Windows is mounted read-only. In Drives, choose Allow changes for this partition first.".into());
        }
        let mut reg = Registry::new(&o.win, write);
        f(o, &mut reg)
    }

    pub fn hw_scan(t: &Tools, _: &tauri::AppHandle, expert: bool) -> Result<ScanReport, String> {
        with(t, false, |o, _| Ok(scan::scan(&o.win, expert)))
    }

    pub fn hw_clean(t: &Tools, _: &tauri::AppHandle, findings: Vec<Finding>) -> Result<CleanResult, String> {
        let data = data_dir()?;
        with(t, true, |o, reg| {
            // Clean only what a fresh scan still finds (the UI's list is not trusted blindly).
            let fresh = scan::scan(&o.win, true);
            let chosen: Vec<Finding> = fresh.findings.into_iter().filter(|f| findings.iter().any(|x| x.id == f.id)).collect();
            scan::clean(reg, &data, &o.uuid, &chosen)
        })
    }

    pub fn hw_tweaks(t: &Tools, _: &tauri::AppHandle, user: Option<String>) -> Result<TweakList, String> {
        with(t, false, |_, reg| Ok(TweakList { tweaks: tweaks::view(reg, user.as_deref()), categories: tweaks::catalog().1 }))
    }

    pub fn hw_tweak_apply(t: &Tools, _: &tauri::AppHandle, id: String, action: TweakAction, users: Vec<String>) -> Result<Option<String>, String> {
        let data = data_dir()?;
        with(t, true, |o, reg| tweaks::apply(reg, &data, &o.uuid, &id, &action, &users))
    }

    pub fn hw_admin_status(t: &Tools, _: &tauri::AppHandle) -> Result<AdminAccount, String> {
        with(t, false, |_, reg| Ok(adminacct::read(reg)))
    }

    pub fn hw_admin_set(t: &Tools, _: &tauri::AppHandle, enable: bool) -> Result<Option<String>, String> {
        let data = data_dir()?;
        with(t, true, |o, reg| adminacct::set_enabled(reg, &data, &o.uuid, enable))
    }

    pub fn hw_editor_roots(t: &Tools, _: &tauri::AppHandle) -> Result<Vec<EditorRoot>, String> {
        with(t, false, |_, reg| Ok(editor::roots(reg)))
    }

    pub fn hw_editor_key(t: &Tools, _: &tauri::AppHandle, loc: RegLoc, user: Option<String>) -> Result<KeyView, String> {
        with(t, false, |_, reg| Ok(editor::open_key(reg, &loc, user.as_deref())))
    }

    pub fn hw_editor_change(t: &Tools, _: &tauri::AppHandle, loc: RegLoc, user: Option<String>, change: EditorChange) -> Result<Option<String>, String> {
        let data = data_dir()?;
        with(t, true, |o, reg| editor::change(reg, &data, &o.uuid, &loc, user.as_deref(), &change))
    }

    pub fn hw_undo_list(_: &Tools, _: &tauri::AppHandle) -> Result<Vec<UndoSummary>, String> {
        Ok(journal::sessions(&data_dir()?).iter().map(|s| s.summary()).collect())
    }

    pub fn hw_undo(t: &Tools, _: &tauri::AppHandle, id: String, index: Option<u32>) -> Result<UndoSummary, String> {
        let data = data_dir()?;
        with(t, true, |o, reg| journal::undo(reg, &data, &id, index.map(|i| i as usize), &o.uuid))
    }
}
