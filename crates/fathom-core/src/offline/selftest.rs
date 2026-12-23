//! Boot-test self-check of the stick's offline tools, run on the image as
//! the kiosk user (`fathom-probe --offline-selftest`, started by
//! fathom-selftest.service when the kernel command line has
//! `fathom.autotools`). The boot test gives the VM a disk with two made-up
//! Windows (examples/fake-windows.rs): one shut down fully, one hibernated.
//! This goes through the same calls the app makes, in order, and records
//! each step for the boot test to check.

use std::path::Path;

use serde_json::{json, Value};

use super::adminacct;
use super::cheatsheet;
use super::drives::{self, WinState};
use super::journal;
use super::scan;
use super::windows::{Registry, Windows};

fn step(out: &mut Vec<Value>, name: &str, r: Result<Value, String>) -> bool {
    let ok = r.is_ok();
    out.push(match r {
        Ok(v) => json!({ "step": name, "ok": true, "detail": v }),
        Err(e) => json!({ "step": name, "ok": false, "error": e }),
    });
    ok
}

/// Run every check; the result is also written to <data>/Fathom/selftest-tools.json.
pub fn run(data: &Path) -> Value {
    let mut steps = Vec::new();
    let s = &mut steps;

    // 1. The root helper through sudo, as the app calls it.
    let disks = drives::list();
    let parts: Vec<_> = disks.as_ref().map(|d| d.iter().filter(|d| !d.is_stick).flat_map(|d| d.partitions.clone()).collect()).unwrap_or_default();
    step(s, "list drives through sudo fathom-drives", disks.as_ref().map(|d| json!(d.len())).map_err(|e| e.clone()));
    let clean = parts.iter().find(|p| p.windows.is_some() && p.win_state == Some(WinState::Ready)).cloned();
    let hib = parts.iter().find(|p| p.windows.is_some() && p.win_state == Some(WinState::Hibernated)).cloned();
    step(s, "Windows shut down fully detected", clean.as_ref().map(|p| json!(p.name)).ok_or_else(|| format!("partitions: {parts:?}")));
    step(s, "hibernated Windows detected", hib.as_ref().map(|p| json!(p.name)).ok_or_else(|| "none".to_string()));

    // 2. Hibernated: read-only works, changes refused.
    if let Some(p) = &hib {
        step(s, "hibernated: opens read-only", drives::mount(&p.name, false).map(|m| json!(m)));
        let rw = drives::mount(&p.name, true);
        step(s, "hibernated: changes refused", match rw {
            Ok(m) => Err(format!("mounted read-write at {m}")),
            Err(e) if e.contains("Fast Startup") || e.contains("hibernat") || e.contains("shut down fully") => Ok(json!(e)),
            Err(e) => Err(format!("unexpected error: {e}")),
        });
        let _ = drives::unmount(&p.name);
    }

    // 3. Clean Windows: changes allowed, scan, clean, undo.
    if let Some(p) = &clean {
        let mounted = drives::mount(&p.name, true);
        let ok = step(s, "clean Windows: opens with changes allowed", mounted.clone().map(|m| json!(m)));
        if ok {
            let mount = mounted.unwrap_or_default();
            match Windows::open(Path::new(&mount)) {
                Err(e) => {
                    step(s, "open Windows", Err(e));
                }
                Ok(w) => {
                    step(s, "open Windows", Ok(json!({ "product": w.info.product, "users": w.info.users.len() })));
                    let report = scan::scan(&w, true);
                    let titles: Vec<String> = report.findings.iter().map(|f| format!("{} ({})", f.title, f.user_name.clone().unwrap_or("machine".into()))).collect();
                    let want = ["Startup item \"Fathom Selftest Gone\" (machine)", "Startup item \"Sam Selftest Gone\" (Sam)"];
                    step(s, "scan finds the planted leftovers, for every user", if want.iter().all(|w| titles.iter().any(|t| t == w)) && !titles.iter().any(|t| t.contains("Present")) { Ok(json!(titles)) } else { Err(format!("found {titles:?}")) });

                    let uuid = p.uuid.clone().unwrap_or_default();
                    let mut reg = Registry::new(&w, true);
                    let cleaned = scan::clean(&mut reg, data, &uuid, &report.findings);
                    let session = cleaned.as_ref().ok().and_then(|r| r.session.clone());
                    step(s, "clean (with backup and journal on FATHOM-DATA)", cleaned.map(|r| json!({ "cleaned": r.cleaned.len(), "failed": r.failed })));
                    drop(reg);
                    let left = scan::scan(&w, true).findings.len();
                    step(s, "nothing left after cleaning", if left == 0 { Ok(json!(0)) } else { Err(format!("{left} left")) });

                    if let Some(id) = session {
                        let backups = journal::load_session(&journal::undo_dir(data).join(&id)).map(|x| x.backups.len()).unwrap_or(0);
                        step(s, "registry files backed up", if backups >= 2 { Ok(json!(backups)) } else { Err(format!("{backups} backups")) });
                        let mut reg = Registry::new(&w, true);
                        step(s, "undo", journal::undo(&mut reg, data, &id, None, &uuid).map(|u| json!(u.fully_undone)));
                        drop(reg);
                        let back = scan::scan(&w, true).findings.len();
                        step(s, "undo puts the entries back", if back == report.findings.len() { Ok(json!(back)) } else { Err(format!("{back} of {}", report.findings.len())) });
                    }

                    // Built-in Administrator (RID 500): starts disabled; enable it
                    // through the SAM hive, confirm, then undo restores it.
                    let mut reg = Registry::new(&w, true);
                    let before = adminacct::read(&mut reg);
                    step(s, "built-in admin: present and disabled", if before.present && !before.enabled { Ok(json!(before.name)) } else { Err(format!("{before:?}")) });
                    let aid = adminacct::set_enabled(&mut reg, data, &uuid, true);
                    step(s, "built-in admin: enabled", if aid.is_ok() && adminacct::read(&mut reg).enabled { Ok(json!(true)) } else { Err(format!("{aid:?}")) });
                    if let Ok(Some(aid)) = aid {
                        step(s, "built-in admin: undo turns it back off", journal::undo(&mut reg, data, &aid, None, &uuid).map(|_| json!(!adminacct::read(&mut reg).enabled)));
                    }
                    drop(reg);
                }
            }
            step(s, "close the partition", drives::unmount(&p.name).map(|_| json!(true)));
        }
    }

    // 4. The Terminal's root shell.
    let shell = std::process::Command::new("sudo")
        .args(["-n", "/usr/lib/fathom/root-shell", "/"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            use std::io::Write as _;
            if let Some(mut i) = c.stdin.take() {
                let _ = i.write_all(b"id -u; exit\n");
            }
            c.wait_with_output()
        });
    step(s, "terminal shell runs as root", match shell {
        Ok(o) if String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim() == "0") => Ok(json!("uid 0")),
        Ok(o) => Err(format!("stdout {:?} stderr {:?}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
        Err(e) => Err(e.to_string()),
    });

    // 5. The Terminal cheat sheet: every command it shows, run through the
    //    same root shell, with the clean Windows open for changes, the
    //    hibernated one read-only, and FATHOM-DATA as the place to save.
    if let (Some(c), Some(h)) = (&clean, &hib) {
        let (w, hm) = (drives::mount(&c.name, true), drives::mount(&h.name, false));
        step(s, "cheat sheet: drives open", match (&w, &hm) {
            (Ok(a), Ok(b)) => Ok(json!([a, b])),
            (a, b) => Err(format!("{a:?} {b:?}")),
        });
        if let (Ok(w), Ok(hm)) = (&w, &hm) {
            step(s, "cheat sheet: every command works on this image", cheatsheet_run(w, hm, data));
        }
        let _ = drives::unmount(&c.name);
        let _ = drives::unmount(&h.name);
    }

    let all_ok = steps.iter().all(|v| v["ok"] == json!(true));
    let result = json!({ "ok": all_ok, "steps": steps });
    let dir = data.join("Fathom");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("selftest-tools.json"), serde_json::to_vec_pretty(&result).unwrap_or_default());
    result
}

/// Runs the cheat sheet's commands through the Terminal's root shell.
fn cheatsheet_run(win: &str, hib: &str, data: &Path) -> Result<Value, String> {
    use std::io::Write as _;
    let checks = cheatsheet::checks()?;
    let script = cheatsheet::script(&checks, win, hib, &data.to_string_lossy());
    let file = std::env::temp_dir().join("fathom-cheatsheet-test.sh");
    std::fs::write(&file, script).map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new("sudo")
        .args(["-n", "/usr/lib/fathom/root-shell", "/"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(format!("bash {}; exit\n", file.display()).as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&file);
    let bad = cheatsheet::failures(&checks, &String::from_utf8_lossy(&out.stdout));
    if bad.is_empty() {
        Ok(json!(format!("{} commands ran", checks.len())))
    } else {
        Err(serde_json::to_string(&bad.iter().map(|(l, rc, e)| json!({ "command": l, "exit": rc, "error": e })).collect::<Vec<_>>()).unwrap_or_default())
    }
}
