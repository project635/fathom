//! Client side of fathomd, the privileged reader.
//!
//! Protocol: connect to the Unix socket, send one line (`snapshot`,
//! `sensors`, `ping` or `enroll-key`), read one JSON document, done.
//! `enroll-key` is the only request that changes anything: it queues the
//! Fathom driver key for the person to confirm on the next restart.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crate::model::{KeyState, SensorFrame, Snapshot};

pub const SOCKET: &str = "/run/fathom/fathomd.sock";

/// Ask fathomd for a full privileged snapshot. SMART queries can take a
/// few seconds per drive, hence the generous read timeout.
pub fn request_snapshot(socket: &str) -> Result<Snapshot, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(Duration::from_secs(90))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream.write_all(b"snapshot\n").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| format!("no answer from the Fathom service ({e})"))?;
    if let Ok(err) = serde_json::from_str::<ServiceError>(&line) {
        return Err(err.error);
    }
    serde_json::from_str(&line).map_err(|e| format!("unreadable answer from the Fathom service ({e})"))
}

/// Ask fathomd for one live sensor frame. Fast (no SMART, no SPD), so the
/// UI can poll it every second.
pub fn request_sensors(socket: &str) -> Result<SensorFrame, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    stream.write_all(b"sensors\n").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| format!("unreadable sensor frame ({e})"))
}

/// Queue the Fathom driver key in the firmware (see drivers::enroll_key).
pub fn request_enroll_key(socket: &str) -> Result<KeyState, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| format!("cannot reach the Fathom service ({e})"))?;
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream.write_all(b"enroll-key\n").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| format!("no answer from the Fathom service ({e})"))?;
    if let Ok(err) = serde_json::from_str::<ServiceError>(&line) {
        return Err(err.error);
    }
    serde_json::from_str::<EnrollReply>(&line).map(|r| r.key).map_err(|e| format!("unreadable answer ({e})"))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct EnrollReply {
    pub key: KeyState,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ServiceError {
    pub error: String,
}
