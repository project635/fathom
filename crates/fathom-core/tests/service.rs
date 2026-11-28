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
    let child = Command::new(env!("CARGO_BIN_EXE_fathomd")).args(["--socket", sock]).spawn().unwrap();
    let t = Instant::now();
    while !std::path::Path::new(sock).exists() {
        assert!(t.elapsed() < Duration::from_secs(10), "fathomd did not create its socket");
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
    let sock = dir.path().join("fathomd.sock").to_string_lossy().into_owned();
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
    assert!(out.is_empty() || out.contains("unknown request"), "got {out}");
    assert_eq!(raw(&sock, b"ping\n").trim(), "\"pong\"", "still alive");
}
