//! Stability test: load the processor, memory, graphics card and drives
//! together, check every result, and stop at the first error or when a
//! part gets too hot.
//!
//! Checking: each worker repeats work whose answer is known. Processor
//! answers are compared with a reference computed at the start on two
//! different cores; memory is written with patterns and read back; the GPU's
//! output must be identical every round; drives must read without errors.
//! The kernel log is watched for hardware errors (machine checks, memory,
//! PCIe and drive errors) at the same time.

pub mod model;
// Running the test needs Linux (sensors, kernel log, raw drives).
#[cfg(fathom_live)]
pub mod job;
#[cfg(fathom_live)]
mod runner;

#[cfg(fathom_live)]
pub use runner::{run, sample_from, Options};

use model::*;

/// Temperatures that stop the test.
pub const GPU_LIMIT_C: f32 = 90.0;
pub const CPU_LIMIT_C: f32 = 95.0;

/// Saved stability runs, newest first.
pub fn history(data_dir: &std::path::Path) -> Vec<StressRun> {
    let Ok(rd) = std::fs::read_dir(data_dir.join("Fathom").join("stability")) else {
        return Vec::new();
    };
    let mut runs: Vec<StressRun> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    runs.truncate(200);
    runs
}

/// Where runs are saved on FATHOM-DATA.
pub fn save(data_dir: &std::path::Path, run: &StressRun) -> std::io::Result<std::path::PathBuf> {
    let dir = data_dir.join("Fathom").join("stability");
    std::fs::create_dir_all(&dir)?;
    let stamp: String = run
        .started_at
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(15)
        .collect();
    let path = dir.join(format!(
        "{stamp}-{}.json",
        &run.machine.key[..8.min(run.machine.key.len())]
    ));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(run).unwrap_or_default())?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}
