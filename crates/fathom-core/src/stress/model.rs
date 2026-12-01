//! Stability test data shared with the UI (TypeScript types are generated).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bench::model::BenchMachine;

pub const STRESS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum StressPart {
    Cpu,
    Memory,
    Gpu,
    Drives,
}

impl StressPart {
    pub const ALL: [StressPart; 4] = [
        StressPart::Cpu,
        StressPart::Memory,
        StressPart::Gpu,
        StressPart::Drives,
    ];
    pub fn key(self) -> &'static str {
        match self {
            StressPart::Cpu => "cpu",
            StressPart::Memory => "memory",
            StressPart::Gpu => "gpu",
            StressPart::Drives => "drives",
        }
    }
    pub fn from_key(k: &str) -> Option<StressPart> {
        StressPart::ALL.into_iter().find(|p| p.key() == k)
    }
    pub fn name(self) -> &'static str {
        match self {
            StressPart::Cpu => "Processor",
            StressPart::Memory => "Memory and cache",
            StressPart::Gpu => "Graphics card",
            StressPart::Drives => "Drives",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum StressOutcome {
    #[default]
    Running,
    /// Ran the whole time with no error and no overheating.
    Passed,
    /// An error was found (wrong result, memory mismatch, hardware error, read error).
    Failed,
    /// A part reached its temperature limit.
    Overheated,
    /// Stopped by the person before the planned time (or "until stopped").
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct StressError {
    /// Seconds since the start.
    pub at_s: f64,
    pub part: StressPart,
    /// Plain description, e.g. "Core 5 (CPU 10) gave a wrong result in double-precision math".
    pub message: String,
}

/// One point of the live graph (one per second).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct StressSample {
    pub t_s: f64,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub cpu_mhz: Option<u32>,
    pub cpu_power_w: Option<f32>,
    pub cpu_usage: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PartStatus {
    pub part: StressPart,
    /// False when the part could not be loaded on this PC (see `note`).
    pub active: bool,
    /// Rounds of work finished and checked.
    #[ts(type = "number")]
    pub rounds: u64,
    /// Plain progress, e.g. "412 GB written and verified".
    pub detail: String,
    /// Why it is inactive, or what it covers ("24 threads", "2 drives").
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct StressRun {
    pub schema_version: u32,
    pub started_at: String,
    /// Planned length; None = until stopped.
    #[ts(type = "number | null")]
    pub planned_s: Option<u64>,
    pub elapsed_s: f64,
    pub outcome: StressOutcome,
    pub parts: Vec<PartStatus>,
    /// The first error stops the test, so there is at most one in practice.
    pub errors: Vec<StressError>,
    /// Things worth knowing that did not stop the test.
    pub warnings: Vec<String>,
    /// Live graph points. While running, only the most recent ones are sent.
    pub samples: Vec<StressSample>,
    pub max_cpu_temp_c: Option<f32>,
    pub max_gpu_temp_c: Option<f32>,
    /// Temperatures at which the test stops.
    pub cpu_limit_c: f32,
    pub gpu_limit_c: f32,
    /// The processor slowed itself down from heat at some point (not a stop).
    pub throttled: bool,
    pub machine: BenchMachine,
    pub app_version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct StressStatus {
    pub running: bool,
    pub run: Option<StressRun>,
    pub error: Option<String>,
}

/// One line of `fathom-bench --stress` output on stdout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StressEvent {
    Update(StressRun),
    Finished(StressRun),
}
