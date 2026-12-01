//! Starts the real fathomd binary on a temporary socket and talks to it.

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(sock: &str) -> Daemon {
    let child = Command::new(env!("CARGO_BIN_EXE_fathomd"))
        .args(["--socket", sock])
        .spawn()
        .unwrap();
    let t = Instant::now();
    while !std::path::Path::new(sock).exists() {
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "fathomd did not create its socket"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    Daemon(child)
}

fn raw(sock: &str, req: &[u8]) -> String {
    let mut s = UnixStream::connect(sock).unwrap();
    s.write_all(req).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn snapshot_over_socket() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir
        .path()
        .join("fathomd.sock")
        .to_string_lossy()
        .into_owned();
    let _d = start(&sock);

    let mode = std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o660, "socket must not be world-accessible");

    assert_eq!(raw(&sock, b"ping\n").trim(), "\"pong\"");

    let snap = fathom_core::service::request_snapshot(&sock).expect("snapshot");
    assert_eq!(snap.schema_version, fathom_core::model::SCHEMA_VERSION);
    assert!(snap.cpu.logical_cpus > 0);

    let f1 = fathom_core::service::request_sensors(&sock).expect("sensor frame");
    // Load is a rate: it needs time to pass (the UI polls once a second).
    std::thread::sleep(Duration::from_millis(300));
    let f2 = fathom_core::service::request_sensors(&sock).expect("sensor frame");
    assert!(f2.at_ms >= f1.at_ms);
    assert!(f2.cpu_usage.is_some(), "second frame has a CPU load delta");

    let err = raw(&sock, b"rm -rf /\n");
    assert!(err.contains("unknown request"), "got {err}");

    // Oversized input is cut off at 64 bytes and the connection closed, so
    // the client may see an error reply or a reset. Either way the service
    // must not buffer it, and must keep serving afterwards.
    let big = vec![b'a'; 100_000];
    let mut s = UnixStream::connect(&sock).unwrap();
    let _ = s.write_all(&big);
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    assert!(
        out.is_empty() || out.contains("unknown request"),
        "got {out}"
    );
    assert_eq!(raw(&sock, b"ping\n").trim(), "\"pong\"", "still alive");
}

#[test]
fn benchmark_job_over_socket() {
    use fathom_core::service::*;
    // fathomd starts fathom-bench from its own directory; make sure it is built.
    assert!(std::path::Path::new(env!("CARGO_BIN_EXE_fathom-bench")).exists());
    let dir = tempfile::tempdir().unwrap();
    let sock = dir
        .path()
        .join("fathomd.sock")
        .to_string_lossy()
        .into_owned();
    let _d = start(&sock);

    assert!(
        request_bench_start(&sock, &["no such;test".into()]).is_err(),
        "names are validated"
    );
    request_bench_start(&sock, &["cpu.queens".into()]).expect("start");
    let again = request_bench_start(&sock, &["cpu.queens".into()]);
    assert!(again.unwrap_err().contains("already running"));

    let t = Instant::now();
    let status = loop {
        let s = request_bench_status(&sock).expect("status");
        if !s.running {
            break s;
        }
        assert!(
            t.elapsed() < Duration::from_secs(60),
            "benchmark did not finish"
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(status.error, None);
    assert_eq!((status.done, status.total), (2, 2));
    let run = status.run.expect("finished run");
    assert_eq!(run.results.len(), 2);
    assert!(run
        .results
        .iter()
        .all(|r| r.value > 0.0 && r.spread_pct.is_some()));

    // Not on the image, so nothing was saved, and history is empty, not an error.
    assert!(request_bench_history(&sock).expect("history").is_empty());

    // Cancelling stops a run without an error message.
    request_bench_start(&sock, &["cpu".into()]).expect("start");
    std::thread::sleep(Duration::from_millis(300));
    request_bench_cancel(&sock).expect("cancel");
    let t = Instant::now();
    while request_bench_status(&sock).unwrap().running {
        assert!(
            t.elapsed() < Duration::from_secs(5),
            "cancel did not stop the run"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(request_bench_status(&sock).unwrap().error, None);
}

#[test]
fn stability_test_over_socket() {
    use fathom_core::service::*;
    use fathom_core::stress::model::{StressOutcome, StressPart};
    let dir = tempfile::tempdir().unwrap();
    let sock = dir
        .path()
        .join("fathomd.sock")
        .to_string_lossy()
        .into_owned();
    let _d = start(&sock);

    assert!(request_stress_start(&sock, &[], 1).is_err(), "needs a part");
    request_stress_start(&sock, &[StressPart::Cpu], 0).expect("start");
    assert!(request_stress_start(&sock, &[StressPart::Cpu], 0)
        .unwrap_err()
        .contains("already running"));
    assert!(request_bench_start(&sock, &["cpu".into()])
        .unwrap_err()
        .contains("stability test is running"));

    // Live updates arrive while it runs.
    let t = Instant::now();
    loop {
        let s = request_stress_status(&sock).unwrap();
        if s.run.as_ref().is_some_and(|r| r.parts[0].rounds > 0) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "no progress: {s:?}");
        std::thread::sleep(Duration::from_millis(250));
    }
    // Stop is graceful: the run ends as "Stopped", not as a crash.
    request_stress_stop(&sock).unwrap();
    let t = Instant::now();
    let s = loop {
        let s = request_stress_status(&sock).unwrap();
        if !s.running {
            break s;
        }
        assert!(t.elapsed() < Duration::from_secs(15), "did not stop");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(s.error, None);
    assert_eq!(s.run.unwrap().outcome, StressOutcome::Stopped);
    assert!(
        request_stress_last(&sock).unwrap().is_none(),
        "nothing saved off the image"
    );
}

#[test]
fn reports_need_the_fathom_stick() {
    use fathom_core::service::*;
    let dir = tempfile::tempdir().unwrap();
    let sock = dir
        .path()
        .join("fathomd.sock")
        .to_string_lossy()
        .into_owned();
    let _d = start(&sock);
    // Off the image there is no FATHOM-DATA: nothing to list, saving explains why.
    assert!(request_report_list(&sock).unwrap().is_empty());
    assert!(request_report_save(&sock, false)
        .unwrap_err()
        .contains("FATHOM-DATA"));
    assert!(request_report_html(&sock, "../etc/passwd").is_err());
    assert!(request_checkup_start(&sock, "forever", false).is_err());
    assert!(!request_checkup_status(&sock).unwrap().running);
}
