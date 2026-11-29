//! Benchmark data shared with the UI (TypeScript types are generated).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Bump when BenchRun changes shape; old saved runs stay readable.
pub const BENCH_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum BenchGroup {
    Memory,
    Cache,
    Cpu,
    Drive,
    Gpu,
}

/// One measured number.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct BenchResult {
    /// Stable id used to compare runs, e.g. "memory.read", "cache.l2.latency",
    /// "cpu.aes.all", "drive.seq_read:nvme0n1".
    pub id: String,
    pub group: BenchGroup,
    /// Short name, e.g. "Read", "AES-256 (all cores)".
    pub name: String,
    /// Display unit: "GB/s", "ns", "GFLOPS", "MB/s", "M positions/s", "IOPS".
    pub unit: String,
    pub value: f64,
    pub higher_is_better: bool,
    /// What the hardware allows in theory (same unit), when it can be worked out.
    pub theoretical: Option<f64>,
    /// How `theoretical` was worked out, in plain words.
    pub theoretical_note: Option<String>,
    /// The device it measured, for drives and GPUs ("nvme0n1", GPU name).
    pub subject: Option<String>,
    /// Spread between the best and worst try, % of best (run-to-run noise).
    pub spread_pct: Option<f64>,
}

/// What the run measured on, so runs can be compared and ranked.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct BenchMachine {
    /// Stable per-PC key (hash of SMBIOS identity), to find "this PC" in history.
    pub key: String,
    /// "ASUS ROG STRIX B650E-F GAMING WIFI" or the system product name.
    pub label: String,
    pub cpu: Option<String>,
    /// "2 × 16 GB DDR5-6000, dual channel"
    pub memory: Option<String>,
    pub gpu: Option<String>,
}

/// Conditions that affect how far the numbers can be trusted.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct BenchConditions {
    /// Fathom switched the processor to maximum-performance mode for the run.
    pub performance_mode: bool,
    pub on_battery: bool,
    /// The processor reported thermal throttling during the run.
    pub throttled: bool,
    pub max_cpu_temp_c: Option<f64>,
    /// Short run (CI / quick check): numbers are rougher.
    pub quick: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct BenchRun {
    pub schema_version: u32,
    /// RFC 3339 (UTC).
    pub started_at: String,
    #[ts(type = "number")]
    pub duration_ms: u64,
    pub app_version: String,
    pub machine: BenchMachine,
    pub conditions: BenchConditions,
    pub results: Vec<BenchResult>,
    /// Tests that could not run here, and why.
    pub skipped: Vec<String>,
}

/// Live state of a benchmark run (polled by the UI).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct BenchStatus {
    pub running: bool,
    /// Test being measured now, e.g. "Memory: copy".
    pub current: Option<String>,
    pub done: u32,
    pub total: u32,
    /// Results so far (and the finished run once `running` is false).
    pub run: Option<BenchRun>,
    pub error: Option<String>,
}

/// One line of `fathom-bench --progress` output (JSON lines on stdout).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchEvent {
    Start { total: u32 },
    Test { name: String, done: u32 },
    Result(BenchResult),
    Finished(BenchRun),
}
