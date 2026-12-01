//! One benchmark run at a time, as a child `fathom-bench --json` process.
//!
//! fathomd owns the job: the UI starts it, polls `status()` about twice a
//! second, and may cancel it. A separate process keeps the measurements out
//! of fathomd (and the app), and cancelling is a clean kill.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use super::model::{BenchEvent, BenchStatus};

#[derive(Default)]
struct Shared {
    status: BenchStatus,
    child: Option<Child>,
    cancelled: bool,
}

#[derive(Clone, Default)]
pub struct Jobs {
    inner: Arc<Mutex<Shared>>,
}

impl Jobs {
    pub fn new() -> Jobs {
        Jobs::default()
    }

    /// Start `exe` (fathom-bench) for `filters`; results are saved under
    /// `save_dir` when given. Fails if a run is already going.
    pub fn start(
        &self,
        exe: &Path,
        filters: &[String],
        quick: bool,
        save_dir: Option<PathBuf>,
    ) -> Result<(), String> {
        if filters.is_empty() || !filters.iter().all(|f| super::valid_filter(f)) {
            return Err("unknown test name".into());
        }
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if g.status.running {
            return Err("A benchmark is already running.".into());
        }
        let mut cmd = Command::new(exe);
        cmd.arg("--json").arg("--only").arg(filters.join(","));
        if quick {
            cmd.arg("--quick");
        }
        if let Some(d) = &save_dir {
            cmd.arg("--save").arg(d);
        }
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start the benchmark ({e})"))?;
        let out = child.stdout.take().expect("stdout was piped");
        g.status = BenchStatus {
            running: true,
            ..Default::default()
        };
        g.child = Some(child);
        g.cancelled = false;
        drop(g);

        let inner = self.inner.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let Ok(ev) = serde_json::from_str::<BenchEvent>(&line) else {
                    continue;
                };
                let mut g = inner.lock().unwrap_or_else(|p| p.into_inner());
                let s = &mut g.status;
                match ev {
                    BenchEvent::Start { total } => s.total = total,
                    BenchEvent::Test { name, done } => {
                        s.current = Some(name);
                        s.done = done;
                    }
                    BenchEvent::Result(r) => {
                        s.run.get_or_insert_with(Default::default).results.push(r);
                        s.done += 1;
                    }
                    BenchEvent::Finished(run) => {
                        s.done = s.total;
                        s.run = Some(run);
                    }
                }
            }
            // Output closed: the process finished, crashed or was killed.
            let mut g = inner.lock().unwrap_or_else(|p| p.into_inner());
            let ok = g
                .child
                .take()
                .and_then(|mut c| c.wait().ok())
                .is_some_and(|st| st.success());
            let finished = g.status.done == g.status.total && g.status.total > 0;
            g.status.running = false;
            g.status.current = None;
            if !g.cancelled && !(ok && finished) {
                g.status.error = Some("The benchmark stopped before it finished.".into());
            }
        });
        Ok(())
    }

    pub fn status(&self) -> BenchStatus {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .status
            .clone()
    }

    /// Stop the run; results measured so far stay in `status()`, unsaved.
    pub fn cancel(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let g = &mut *guard;
        if let Some(c) = g.child.as_mut() {
            g.cancelled = true;
            let _ = c.kill();
        }
    }
}
