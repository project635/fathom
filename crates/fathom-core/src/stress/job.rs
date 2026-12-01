//! The running stability test, as a child `fathom-bench --stress` process
//! owned by fathomd. Stop sends SIGTERM, so the child finishes cleanly and
//! saves its result as "Stopped"; it is killed if it has not exited 10 s later.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::model::{StressEvent, StressPart, StressStatus};

#[derive(Default)]
struct Shared {
    status: StressStatus,
    child: Option<Child>,
}

#[derive(Clone, Default)]
pub struct StressJobs {
    inner: Arc<Mutex<Shared>>,
}

impl StressJobs {
    pub fn new() -> StressJobs {
        StressJobs::default()
    }

    pub fn running(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .status
            .running
    }

    /// Start `exe --stress` for `parts`, for `minutes` (0 = until stopped).
    pub fn start(
        &self,
        exe: &Path,
        parts: &[StressPart],
        minutes: u32,
        save_dir: Option<PathBuf>,
    ) -> Result<(), String> {
        if parts.is_empty() {
            return Err("Choose at least one part to test.".into());
        }
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if g.status.running {
            return Err("The stability test is already running.".into());
        }
        let keys: Vec<&str> = parts.iter().map(|p| p.key()).collect();
        let mut cmd = Command::new(exe);
        cmd.args([
            "--json",
            "--stress",
            &keys.join(","),
            "--minutes",
            &minutes.to_string(),
        ]);
        if let Some(d) = &save_dir {
            cmd.arg("--save").arg(d);
        }
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start the test ({e})"))?;
        let out = child.stdout.take().expect("stdout was piped");
        g.status = StressStatus {
            running: true,
            ..Default::default()
        };
        g.child = Some(child);
        drop(g);

        let inner = self.inner.clone();
        std::thread::spawn(move || {
            let mut finished = false;
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let Ok(ev) = serde_json::from_str::<StressEvent>(&line) else {
                    continue;
                };
                let mut g = inner.lock().unwrap_or_else(|p| p.into_inner());
                match ev {
                    StressEvent::Update(run) => g.status.run = Some(run),
                    StressEvent::Finished(run) => {
                        g.status.run = Some(run);
                        finished = true;
                    }
                }
            }
            let mut g = inner.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(mut c) = g.child.take() {
                let _ = c.wait();
            }
            g.status.running = false;
            if !finished {
                g.status.error = Some("The stability test stopped unexpectedly. If the screen froze or the PC restarted, that itself points to instability.".into());
            }
        });
        Ok(())
    }

    pub fn status(&self) -> StressStatus {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .status
            .clone()
    }

    /// Ask the test to stop (it saves a "Stopped" result).
    pub fn stop(&self) {
        let pid = {
            let g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            match g.child.as_ref() {
                Some(c) => c.id() as i32,
                None => return,
            }
        };
        // SAFETY: signalling our own child process.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let inner = self.inner.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(10));
            let mut g = inner.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(c) = g.child.as_mut() {
                if c.id() as i32 == pid {
                    let _ = c.kill();
                }
            }
        });
    }
}
