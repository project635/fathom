//! fathomd — Fathom's privileged hardware reader (runs as root on the image).
//!
//! The kiosk app runs unprivileged and asks fathomd for snapshots over a Unix
//! socket that only the `fathom` group can open. fathomd reads: SMBIOS
//! tables, SPD chips, SMART data, serial numbers. It writes in exactly two
//! places: its own snapshot on the FATHOM-DATA drive at startup, and the
//! `enroll-key` request, which queues the Fathom driver certificate in the
//! firmware's Machine Owner Key list (confirmed by a person at the keyboard
//! on the next restart; see fathom_core::drivers). Benchmarks run as a
//! child `fathom-bench` process; they read drives but never write to them,
//! and their results are saved on FATHOM-DATA.
//!
//! Boot option `fathom.autobench` runs every benchmark (short tries) once
//! the boot snapshot is saved, and `fathom.autostress` then runs a one-minute
//! stability test of every part, and `fathom.autoreport` saves a report
//! afterwards; the CI boot test uses all three.
//!
//!   fathomd [--socket PATH]

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use fathom_core::bench::job::Jobs;
use fathom_core::report::{CheckupStatus, CheckupStep, ReportSummary};
use fathom_core::service::{EnrollReply, OkReply, ServiceError, SOCKET};
use fathom_core::stress::{job::StressJobs, model::StressPart};

/// One full hardware read at a time: SMART and SPD access should not overlap.
static READ_LOCK: Mutex<()> = Mutex::new(());
/// Live sensor state (previous CPU and energy counters) shared by all clients.
static SAMPLER: Mutex<Option<fathom_core::sensors::Sampler>> = Mutex::new(None);

/// The one benchmark job (started, polled and cancelled by the app).
static BENCH: LazyLock<Jobs> = LazyLock::new(Jobs::new);
/// The one stability test (never at the same time as a benchmark).
static STRESS: LazyLock<StressJobs> = LazyLock::new(StressJobs::new);
/// The full checkup in progress (benchmarks, stability test, report).
static CHECKUP: LazyLock<Mutex<CheckupStatus>> = LazyLock::new(Default::default);

const DATA_DIR: &str = "/var/lib/fathom/data";

fn main() {
    let mut socket = SOCKET.to_string();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--socket" {
            socket = args.next().expect("--socket needs a path");
        }
    }

    // Save one snapshot to the stick as soon as the service starts, so every
    // boot leaves a record that can be opened on another computer.
    std::thread::spawn(|| {
        save_boot_snapshot();
        let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
        let words: Vec<&str> = cmdline.split_whitespace().collect();
        if words.contains(&"fathom.autobench") {
            match start_bench(&["all".into()], true) {
                Ok(()) => {
                    eprintln!("fathomd: fathom.autobench: running every benchmark (short tries)")
                }
                Err(e) => eprintln!("fathomd: fathom.autobench: {e}"),
            }
            while BENCH.status().running {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        if words.contains(&"fathom.autostress") {
            match start_stress(&StressPart::ALL, 1) {
                Ok(()) => eprintln!("fathomd: fathom.autostress: one-minute stability test"),
                Err(e) => eprintln!("fathomd: fathom.autostress: {e}"),
            }
            std::thread::sleep(Duration::from_secs(1));
            while STRESS.running() {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        if words.contains(&"fathom.autoreport") {
            match save_report(false, None) {
                Ok(r) => eprintln!(
                    "fathomd: fathom.autoreport: saved {} (PDF: {})",
                    r.name, r.has_pdf
                ),
                Err(e) => eprintln!("fathomd: fathom.autoreport: {e}"),
            }
        }
    });

    let _ = std::fs::remove_file(&socket);
    if let Some(dir) = Path::new(&socket).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let listener = UnixListener::bind(&socket).unwrap_or_else(|e| {
        eprintln!("fathomd: cannot bind {socket}: {e}");
        std::process::exit(1);
    });
    // Owner root, group fathom (the service's group): rw for both, nothing for others.
    let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o660));
    eprintln!("fathomd: listening on {socket}");

    for conn in listener.incoming().flatten() {
        std::thread::spawn(move || handle(conn));
    }
}

fn handle(stream: UnixStream) {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut line = String::new();
    // Requests are single short words; cap the read so a client cannot
    // make the service buffer arbitrary input.
    // Requests are short commands; 128 bytes fits the longest (report-get <name>).
    if BufReader::new((&stream).take(128))
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let reply = match line.trim() {
        "ping" => "\"pong\"".to_string(),
        "sensors" => {
            let mut guard = SAMPLER.lock().unwrap_or_else(|p| p.into_inner());
            let sampler = guard.get_or_insert_with(fathom_core::sensors::Sampler::new);
            serde_json::to_string(&sampler.sample(&fathom_core::root::Root::live()))
                .unwrap_or_default()
        }
        "snapshot" => {
            let _guard = READ_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            serde_json::to_string(&fathom_core::snapshot()).unwrap_or_default()
        }
        "enroll-key" => {
            let _guard = READ_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            match fathom_core::drivers::enroll_key() {
                Ok(state) => serde_json::to_string(&EnrollReply { key: state }).unwrap_or_default(),
                Err(error) => serde_json::to_string(&ServiceError { error }).unwrap_or_default(),
            }
        }
        // Free space on FATHOM-DATA, for the "stick nearly full" warning (null if not mounted).
        "space" => {
            let space = data_mounted()
                .then(|| fathom_core::library::space(Path::new(DATA_DIR)))
                .flatten();
            serde_json::to_string(&space).unwrap_or_default()
        }
        "bench-status" => serde_json::to_string(&BENCH.status()).unwrap_or_default(),
        "bench-cancel" => {
            BENCH.cancel();
            serde_json::to_string(&OkReply { ok: true }).unwrap_or_default()
        }
        "bench-history" => {
            let runs = if data_mounted() {
                fathom_core::bench::history(Path::new(DATA_DIR))
            } else {
                Vec::new()
            };
            serde_json::to_string(&runs).unwrap_or_default()
        }
        "checkup-status" => {
            serde_json::to_string(&*CHECKUP.lock().unwrap_or_else(|p| p.into_inner()))
                .unwrap_or_default()
        }
        "checkup-stop" => {
            CHECKUP.lock().unwrap_or_else(|p| p.into_inner()).cancelled = true;
            BENCH.cancel();
            STRESS.stop();
            serde_json::to_string(&OkReply { ok: true }).unwrap_or_default()
        }
        // "checkup-start quick 0" / "checkup-start thorough 1" (1 = include serials)
        req if req.starts_with("checkup-start ") => {
            let mut it = req["checkup-start ".len()..].split_whitespace();
            let kind = it.next().unwrap_or("");
            let serials = it.next() == Some("1");
            match start_checkup(kind, serials) {
                Ok(()) => serde_json::to_string(&OkReply { ok: true }).unwrap_or_default(),
                Err(error) => serde_json::to_string(&ServiceError { error }).unwrap_or_default(),
            }
        }
        "report-list" => {
            let list = if data_mounted() {
                fathom_core::report::list(&reports_dir())
            } else {
                Vec::new()
            };
            serde_json::to_string(&list).unwrap_or_default()
        }
        req if req.starts_with("report-get ") => {
            match fathom_core::report::read_html(&reports_dir(), req["report-get ".len()..].trim())
            {
                Some(html) => {
                    serde_json::to_string(&serde_json::json!({ "html": html })).unwrap_or_default()
                }
                None => serde_json::to_string(&ServiceError {
                    error: "report not found".into(),
                })
                .unwrap_or_default(),
            }
        }
        // "report-save 0" / "report-save 1" (1 = include serials)
        req if req.starts_with("report-save ") => match save_report(req.ends_with(" 1"), None) {
            Ok(summary) => serde_json::to_string(&summary).unwrap_or_default(),
            Err(error) => serde_json::to_string(&ServiceError { error }).unwrap_or_default(),
        },
        "stress-status" => serde_json::to_string(&STRESS.status()).unwrap_or_default(),
        "stress-stop" => {
            STRESS.stop();
            serde_json::to_string(&OkReply { ok: true }).unwrap_or_default()
        }
        "stress-last" => {
            let last = if data_mounted() {
                fathom_core::stress::history(Path::new(DATA_DIR))
                    .into_iter()
                    .next()
            } else {
                None
            };
            serde_json::to_string(&last).unwrap_or_default()
        }
        // "stress-start cpu,memory,gpu,drives 15" (minutes; 0 = until stopped)
        req if req.starts_with("stress-start ") => {
            let mut it = req["stress-start ".len()..].split_whitespace();
            let parts: Vec<StressPart> = it
                .next()
                .unwrap_or("")
                .split(',')
                .filter_map(StressPart::from_key)
                .collect();
            let minutes = it
                .next()
                .and_then(|m| m.parse::<u32>().ok())
                .filter(|m| *m <= 24 * 60);
            let reply = match minutes {
                Some(m) => start_stress(&parts, m),
                None => Err("invalid test length".into()),
            };
            match reply {
                Ok(()) => serde_json::to_string(&OkReply { ok: true }).unwrap_or_default(),
                Err(error) => serde_json::to_string(&ServiceError { error }).unwrap_or_default(),
            }
        }
        req if req.starts_with("bench-start ") => {
            let filters: Vec<String> = req["bench-start ".len()..]
                .split(',')
                .map(|f| f.trim().to_string())
                .collect();
            match start_bench(&filters, false) {
                Ok(()) => serde_json::to_string(&OkReply { ok: true }).unwrap_or_default(),
                Err(error) => serde_json::to_string(&ServiceError { error }).unwrap_or_default(),
            }
        }
        other => serde_json::to_string(&ServiceError {
            error: format!("unknown request {other:?}"),
        })
        .unwrap_or_default(),
    };
    let mut s = &stream;
    let _ = s.write_all(reply.as_bytes());
    let _ = s.write_all(b"\n");
}

/// Start fathom-bench (installed next to fathomd); results are saved on
/// FATHOM-DATA when it is mounted.
fn start_bench(filters: &[String], quick: bool) -> Result<(), String> {
    if STRESS.running() {
        return Err("The stability test is running. Stop it first.".into());
    }
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("fathom-bench");
    let save = data_mounted().then(|| DATA_DIR.into());
    BENCH.start(&exe, filters, quick, save)
}

fn reports_dir() -> std::path::PathBuf {
    fathom_core::report::reports_dir(Path::new(DATA_DIR))
}

/// Read the hardware now, add this PC's newest benchmark and stability runs
/// from FATHOM-DATA, and save the report (HTML, JSON, PDF).
fn save_report(serials: bool, checkup: Option<&str>) -> Result<ReportSummary, String> {
    if !data_mounted() {
        return Err(
            "The stick's FATHOM-DATA drive is not available, so the report cannot be saved.".into(),
        );
    }
    let snap = {
        let _guard = READ_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        fathom_core::snapshot()
    };
    let key = snap.bench_key.clone();
    let data = Path::new(DATA_DIR);
    let bench = fathom_core::bench::history(data)
        .into_iter()
        .find(|r| Some(&r.machine.key) == key.as_ref());
    let stress = fathom_core::stress::history(data)
        .into_iter()
        .find(|r| Some(&r.machine.key) == key.as_ref());
    let report = fathom_core::report::build(snap, bench, stress, serials, checkup);
    fathom_core::report::save(&reports_dir(), &report)
        .map_err(|e| format!("could not save the report ({e})"))
}

/// Full checkup on its own thread: every benchmark, then the stability test
/// (3 or 15 minutes), then a report. Stop cancels whichever step is running.
fn start_checkup(kind: &str, serials: bool) -> Result<(), String> {
    let minutes = match kind {
        "quick" => 3,
        "thorough" => 15,
        _ => return Err("unknown checkup".into()),
    };
    {
        let mut c = CHECKUP.lock().unwrap_or_else(|p| p.into_inner());
        if c.running {
            return Err("A checkup is already running.".into());
        }
        if BENCH.status().running || STRESS.running() {
            return Err(
                "A benchmark or stability test is running. Wait for it or stop it first.".into(),
            );
        }
        *c = CheckupStatus {
            running: true,
            kind: Some(kind.into()),
            step: Some(CheckupStep::Benchmarks),
            started_at: Some(now()),
            ..Default::default()
        };
    }
    let kind = kind.to_string();
    std::thread::spawn(move || {
        let set = |f: &dyn Fn(&mut CheckupStatus)| {
            f(&mut CHECKUP.lock().unwrap_or_else(|p| p.into_inner()))
        };
        let cancelled = || CHECKUP.lock().unwrap_or_else(|p| p.into_inner()).cancelled;
        let wait = |running: &dyn Fn() -> bool| {
            while running() {
                std::thread::sleep(Duration::from_millis(500));
            }
        };
        let result = (|| -> Result<ReportSummary, String> {
            start_bench(&["all".into()], false)?;
            wait(&|| BENCH.status().running);
            if cancelled() {
                return Err(String::new());
            }
            set(&|c| c.step = Some(CheckupStep::Stability));
            start_stress(&StressPart::ALL, minutes)?;
            std::thread::sleep(Duration::from_millis(500));
            wait(&|| STRESS.running());
            if cancelled() {
                return Err(String::new());
            }
            set(&|c| c.step = Some(CheckupStep::Report));
            save_report(serials, Some(&kind))
        })();
        set(&|c| {
            c.running = false;
            match &result {
                Ok(r) => {
                    c.step = Some(CheckupStep::Done);
                    c.report = Some(r.clone());
                }
                Err(e) if !e.is_empty() => c.error = Some(e.clone()),
                Err(_) => {} // stopped by the person
            }
        });
    });
    Ok(())
}

fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// Start the stability test (fathom-bench --stress) for `minutes` (0 = until stopped).
fn start_stress(parts: &[StressPart], minutes: u32) -> Result<(), String> {
    if BENCH.status().running {
        return Err("A benchmark is running. Wait for it to finish or stop it first.".into());
    }
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("fathom-bench");
    let save = data_mounted().then(|| DATA_DIR.into());
    STRESS.start(&exe, parts, minutes, save)
}

fn data_mounted() -> bool {
    std::fs::read_to_string("/proc/mounts")
        .map(|m| {
            m.lines()
                .any(|l| l.split_whitespace().nth(1) == Some(DATA_DIR))
        })
        .unwrap_or(false)
}

/// Write Fathom/last-snapshot.json and snapshots/<date>_<pc>.json on
/// FATHOM-DATA, if it is mounted.
fn save_boot_snapshot() {
    if !data_mounted() {
        eprintln!("fathomd: FATHOM-DATA not mounted; boot snapshot not saved");
        return;
    }
    let snap = {
        let _guard = READ_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        fathom_core::snapshot()
    };
    let dir = format!("{DATA_DIR}/Fathom");
    let tmp = format!("{dir}/last-snapshot.json.tmp");
    let dst = format!("{dir}/last-snapshot.json");
    let result = std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&tmp, serde_json::to_vec_pretty(&snap).unwrap_or_default()))
        .and_then(|_| std::fs::rename(&tmp, &dst));
    match result {
        Ok(()) => eprintln!("fathomd: saved {dst}"),
        Err(e) => eprintln!("fathomd: could not save boot snapshot: {e}"),
    }
    // Plus a dated copy per boot: the hardware record Fathom for Windows lists
    // and can move off the stick.
    match fathom_core::library::save_snapshot(Path::new(&dir), &snap) {
        Ok(p) => eprintln!("fathomd: saved {}", p.display()),
        Err(e) => eprintln!("fathomd: could not save the hardware record: {e}"),
    }
}
