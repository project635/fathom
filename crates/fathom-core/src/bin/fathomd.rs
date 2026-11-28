//! fathomd — Fathom's privileged hardware reader (runs as root on the image).
//!
//! The kiosk app runs unprivileged and asks fathomd for snapshots over a Unix
//! socket that only the `fathom` group can open. fathomd reads: SMBIOS
//! tables, SPD chips, SMART data, serial numbers. It writes in exactly two
//! places: its own snapshot on the FATHOM-DATA drive at startup, and the
//! `enroll-key` request, which queues the Fathom driver certificate in the
//! firmware's Machine Owner Key list (confirmed by a person at the keyboard
//! on the next restart; see fathom_core::drivers).
//!
//!   fathomd [--socket PATH]

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use fathom_core::service::{EnrollReply, ServiceError, SOCKET};

/// One full hardware read at a time: SMART and SPD access should not overlap.
static READ_LOCK: Mutex<()> = Mutex::new(());
/// Live sensor state (previous CPU and energy counters) shared by all clients.
static SAMPLER: Mutex<Option<fathom_core::sensors::Sampler>> = Mutex::new(None);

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
    std::thread::spawn(save_boot_snapshot);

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
    if BufReader::new((&stream).take(64)).read_line(&mut line).is_err() {
        return;
    }
    let reply = match line.trim() {
        "ping" => "\"pong\"".to_string(),
        "sensors" => {
            let mut guard = SAMPLER.lock().unwrap_or_else(|p| p.into_inner());
            let sampler = guard.get_or_insert_with(fathom_core::sensors::Sampler::new);
            serde_json::to_string(&sampler.sample(&fathom_core::root::Root::live())).unwrap_or_default()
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
        other => serde_json::to_string(&ServiceError { error: format!("unknown request {other:?}") }).unwrap_or_default(),
    };
    let mut s = &stream;
    let _ = s.write_all(reply.as_bytes());
    let _ = s.write_all(b"\n");
}

/// Write Fathom/last-snapshot.json on FATHOM-DATA, if it is mounted.
fn save_boot_snapshot() {
    let mounted = std::fs::read_to_string("/proc/mounts")
        .map(|m| m.lines().any(|l| l.split_whitespace().nth(1) == Some(DATA_DIR)))
        .unwrap_or(false);
    if !mounted {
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
}
