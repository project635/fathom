//! fathom-probe — headless reader. Prints the snapshot as JSON (default) or a
//! plain-text summary. Used by the TTY fallback, CI smoke tests, and to
//! regenerate the UI's sample fixture.
//!
//!   fathom-probe [--sample] [--text] [--pretty] [--root <dir>]

use fathom_core::root::Root;

fn main() {
    let mut sample = false;
    let mut text = false;
    let mut pretty = false;
    let mut root: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--sample" => sample = true,
            "--text" => text = true,
            "--pretty" => pretty = true,
            "--root" => root = args.next(),
            // Sample benchmark history for the UI's browser fixture.
            // Sample report files (HTML, JSON, PDF) into a directory.
            "--sample-report" => {
                let dir = args.next().unwrap_or_else(|| ".".into());
                let mut snap = fathom_core::sample::snapshot();
                snap.insights = fathom_core::insights::analyze(&snap);
                let r = fathom_core::report::build(
                    snap,
                    fathom_core::sample::bench_runs().into_iter().next(),
                    Some(fathom_core::sample::stress_run()),
                    false,
                    Some("quick"),
                );
                match fathom_core::report::save(std::path::Path::new(&dir), &r) {
                    Ok(s) => println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default()),
                    Err(e) => eprintln!("fathom-probe: {e}"),
                }
                return;
            }
            "--sample-stress" => {
                println!(
                    "{}",
                    serde_json::to_string(&fathom_core::sample::stress_run()).unwrap_or_default()
                );
                return;
            }
            "--sample-bench" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&fathom_core::sample::bench_runs())
                        .unwrap_or_default()
                );
                return;
            }
            // Boot test: check the stick's offline tools on the test VM's
            // made-up Windows; results go to FATHOM-DATA (see offline::selftest).
            "--offline-selftest" => {
                let data = args.next().unwrap_or_else(|| "/var/lib/fathom/data".into());
                let r = fathom_core::offline::selftest::run(std::path::Path::new(&data));
                println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                std::process::exit(if r["ok"] == true { 0 } else { 1 });
            }
            // Text session: ask for the lock's code, PIN or recovery code
            // before the summary and the shell. Returns when unlocked.
            "--unlock" => {
                unlock_prompt(&args.next().map(std::path::PathBuf::from).unwrap_or_else(fathom_core::lock::stick_dir));
                return;
            }
            "-h" | "--help" => {
                println!("usage: fathom-probe [--sample] [--sample-bench] [--text] [--pretty] [--root <dir>]");
                return;
            }
            other => {
                eprintln!("fathom-probe: unknown argument {other:?} (try --help)");
                std::process::exit(2);
            }
        }
    }

    let snap = if sample {
        fathom_core::sample::snapshot()
    } else {
        let r = root.map(Root::at).unwrap_or_else(Root::live);
        fathom_core::snapshot_from(&r)
    };

    if text {
        print!("{}", fathom_core::text::summary(&snap));
    } else if pretty {
        println!(
            "{}",
            serde_json::to_string_pretty(&snap).expect("serializable")
        );
    } else {
        println!("{}", serde_json::to_string(&snap).expect("serializable"));
    }
}

/// Read a line without echoing it (the PIN), on a terminal.
#[cfg(unix)]
fn read_hidden() -> String {
    use std::io::BufRead as _;
    // SAFETY: plain termios calls on stdin; the old settings are restored.
    let mut old: libc::termios = unsafe { std::mem::zeroed() };
    let tty = unsafe { libc::tcgetattr(0, &mut old) } == 0;
    if tty {
        let mut quiet = old;
        quiet.c_lflag &= !libc::ECHO;
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &quiet) };
    }
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    if tty {
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &old) };
    }
    println!();
    line.trim().to_string()
}

#[cfg(not(unix))]
fn read_hidden() -> String {
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line.trim().to_string()
}

fn unlock_prompt(dir: &std::path::Path) {
    use fathom_core::lock::{self, Saved};
    use std::io::Write as _;
    loop {
        match lock::load(dir) {
            Saved::None => return,
            Saved::Damaged => println!("{}", lock::damaged_text(dir)),
            Saved::Lock(_) => {}
        }
        print!("Fathom is locked. Enter the code from Google Authenticator, your PIN or a recovery code\n(or type poweroff or reboot): ");
        let _ = std::io::stdout().flush();
        let input = read_hidden();
        if input == "poweroff" || input == "reboot" {
            let _ = std::process::Command::new("systemctl").arg(&input).status();
            continue;
        }
        let r = lock::try_unlock(dir, &input);
        if r.ok {
            if let Some(m) = r.message {
                println!("{m}");
            }
            return;
        }
        println!("{}", r.message.unwrap_or_default());
        if r.wait_secs > 0 {
            std::thread::sleep(std::time::Duration::from_secs(r.wait_secs as u64));
        }
    }
}
