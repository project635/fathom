//! Client side of fathomd, the privileged reader.
//!
//! Protocol: connect to the Unix socket, send one line, read one JSON
//! document, done. Requests: `ping`, `snapshot`, `sensors`, `enroll-key`,
//! `bench-start <tests>`, `bench-status`, `bench-cancel`, `bench-history`,
//! `stress-start <parts> <minutes>`, `stress-status`, `stress-stop`, `stress-last`,
//! `checkup-start <quick|thorough> <0|1>`, `checkup-status`, `checkup-stop`,
//! `report-save <0|1>`, `report-list`, `report-get <name>`.
//! `enroll-key` is the only request that changes anything outside
//! FATHOM-DATA: it queues the Fathom driver key for the person to confirm on
//! the next restart. Benchmarks only read drives and save results on
//! FATHOM-DATA.

use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[cfg(not(unix))]
use nosocket::UnixStream;

/// Off Unix (Fathom for Windows) there is no fathomd. Connecting always
/// fails with a plain message, so the other methods can never be reached.
#[cfg(not(unix))]
mod nosocket {
    use std::io;
    use std::time::Duration;

    pub struct UnixStream(std::convert::Infallible);

    impl UnixStream {
        pub fn connect(_: &str) -> io::Result<UnixStream> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "it only runs on the Fathom USB stick",
            ))
        }
        pub fn set_read_timeout(&self, _: Option<Duration>) -> io::Result<()> {
            match self.0 {}
        }
        pub fn set_write_timeout(&self, _: Option<Duration>) -> io::Result<()> {
            match self.0 {}
        }
    }

    impl io::Read for UnixStream {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            match self.0 {}
        }
    }

    impl io::Write for UnixStream {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            match self.0 {}
        }
        fn flush(&mut self) -> io::Result<()> {
            match self.0 {}
        }
    }
}

use crate::bench::model::{BenchRun, BenchStatus};
use crate::model::{KeyState, SensorFrame, Snapshot};
use crate::report::{CheckupStatus, ReportSummary};
use crate::stress::model::{StressPart, StressRun, StressStatus};

pub const SOCKET: &str = "/run/fathom/fathomd.sock";

/// Ask fathomd for a full privileged snapshot. SMART queries can take a
/// few seconds per drive, hence the generous read timeout.
pub fn request_snapshot(socket: &str) -> Result<Snapshot, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(Duration::from_secs(90))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream.write_all(b"snapshot\n").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| format!("no answer from the Fathom service ({e})"))?;
    if let Ok(err) = serde_json::from_str::<ServiceError>(&line) {
        return Err(err.error);
    }
    serde_json::from_str(&line)
        .map_err(|e| format!("unreadable answer from the Fathom service ({e})"))
}

/// Ask fathomd for one live sensor frame. Fast (no SMART, no SPD), so the
/// UI can poll it every second.
pub fn request_sensors(socket: &str) -> Result<SensorFrame, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    stream.write_all(b"sensors\n").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| format!("unreadable sensor frame ({e})"))
}

/// Queue the Fathom driver key in the firmware (see drivers::enroll_key).
pub fn request_enroll_key(socket: &str) -> Result<KeyState, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream
        .write_all(b"enroll-key\n")
        .map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|e| format!("no answer from the Fathom service ({e})"))?;
    if let Ok(err) = serde_json::from_str::<ServiceError>(&line) {
        return Err(err.error);
    }
    serde_json::from_str::<EnrollReply>(&line)
        .map(|r| r.key)
        .map_err(|e| format!("unreadable answer ({e})"))
}

/// Send one request line and parse the JSON answer (or the service's error).
fn request<T: serde::de::DeserializeOwned>(
    socket: &str,
    line: &str,
    timeout: Duration,
) -> Result<T, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    stream
        .write_all(format!("{line}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(stream)
        .read_line(&mut reply)
        .map_err(|e| format!("no answer from the Fathom service ({e})"))?;
    if let Ok(err) = serde_json::from_str::<ServiceError>(&reply) {
        return Err(err.error);
    }
    serde_json::from_str(&reply)
        .map_err(|e| format!("unreadable answer from the Fathom service ({e})"))
}

/// Start benchmarks: "all", a group ("memory") or test ids ("cpu.aes").
pub fn request_bench_start(socket: &str, filters: &[String]) -> Result<(), String> {
    request::<OkReply>(
        socket,
        &format!("bench-start {}", filters.join(",")),
        Duration::from_secs(5),
    )
    .map(|_| ())
}

pub fn request_bench_status(socket: &str) -> Result<BenchStatus, String> {
    request(socket, "bench-status", Duration::from_secs(3))
}

pub fn request_bench_cancel(socket: &str) -> Result<(), String> {
    request::<OkReply>(socket, "bench-cancel", Duration::from_secs(3)).map(|_| ())
}

/// Every run saved on FATHOM-DATA, newest first.
pub fn request_bench_history(socket: &str) -> Result<Vec<BenchRun>, String> {
    request(socket, "bench-history", Duration::from_secs(10))
}

/// Start the stability test: parts ("cpu", "memory", "gpu", "drives") for
/// `minutes` (0 = until stopped).
pub fn request_stress_start(
    socket: &str,
    parts: &[StressPart],
    minutes: u32,
) -> Result<(), String> {
    let keys: Vec<&str> = parts.iter().map(|p| p.key()).collect();
    request::<OkReply>(
        socket,
        &format!("stress-start {} {minutes}", keys.join(",")),
        Duration::from_secs(30),
    )
    .map(|_| ())
}

pub fn request_stress_status(socket: &str) -> Result<StressStatus, String> {
    request(socket, "stress-status", Duration::from_secs(3))
}

pub fn request_stress_stop(socket: &str) -> Result<(), String> {
    request::<OkReply>(socket, "stress-stop", Duration::from_secs(3)).map(|_| ())
}

/// The newest saved stability run, if any.
pub fn request_stress_last(socket: &str) -> Result<Option<StressRun>, String> {
    request(socket, "stress-last", Duration::from_secs(10))
}

/// Full checkup: "quick" (3-minute stability test) or "thorough" (15).
pub fn request_checkup_start(socket: &str, kind: &str, serials: bool) -> Result<(), String> {
    request::<OkReply>(
        socket,
        &format!("checkup-start {kind} {}", serials as u8),
        Duration::from_secs(5),
    )
    .map(|_| ())
}

pub fn request_checkup_status(socket: &str) -> Result<CheckupStatus, String> {
    request(socket, "checkup-status", Duration::from_secs(3))
}

pub fn request_checkup_stop(socket: &str) -> Result<(), String> {
    request::<OkReply>(socket, "checkup-stop", Duration::from_secs(3)).map(|_| ())
}

/// Save a report now from the latest saved results (reads the hardware: up to a minute).
pub fn request_report_save(socket: &str, serials: bool) -> Result<ReportSummary, String> {
    request(
        socket,
        &format!("report-save {}", serials as u8),
        Duration::from_secs(90),
    )
}

/// Total and free space on the stick's FATHOM-DATA (None if it is not mounted).
pub fn request_space(socket: &str) -> Result<Option<crate::library::Space>, String> {
    request(socket, "space", Duration::from_secs(5))
}

pub fn request_report_list(socket: &str) -> Result<Vec<ReportSummary>, String> {
    request(socket, "report-list", Duration::from_secs(10))
}

/// A saved report's HTML, to show it in the app.
pub fn request_report_html(socket: &str, name: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Html {
        html: String,
    }
    request::<Html>(
        socket,
        &format!("report-get {name}"),
        Duration::from_secs(10),
    )
    .map(|h| h.html)
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct OkReply {
    pub ok: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct EnrollReply {
    pub key: KeyState,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ServiceError {
    pub error: String,
}
