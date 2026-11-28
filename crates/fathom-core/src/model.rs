//! The data model shared by every Fathom surface (UI, CLI, reports).
//!
//! Every field a collector might fail to read is an `Option`, so one missing
//! file never blanks a whole page. Types are exported to TypeScript via ts-rs
//! (`cargo test -p fathom-core` writes them to `app/src/types/generated/`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Bump when the JSON shape changes in a way older readers cannot handle.
pub const SCHEMA_VERSION: u32 = 1;

/// One complete read of the machine.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Snapshot {
    pub schema_version: u32,
    /// RFC 3339 timestamp (UTC).
    pub collected_at: String,
    pub source: DataSource,
    pub system: SystemInfo,
    pub cpu: CpuInfo,
    pub memory: MemorySummary,
    pub os: OsInfo,
    /// Things a collector could not read, and why. Shown in Pro mode.
    pub notes: Vec<Note>,
}

/// Where the data came from. The UI shows a banner for anything but `Live`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum DataSource {
    Live,
    Sample,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Note {
    pub area: String,
    pub message: String,
}

/// SMBIOS identity of the machine, board and firmware.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct SystemInfo {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub family: Option<String>,
    pub chassis: Option<String>,
    pub board_vendor: Option<String>,
    pub board_name: Option<String>,
    pub board_version: Option<String>,
    pub bios_vendor: Option<String>,
    pub bios_version: Option<String>,
    pub bios_date: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct CpuInfo {
    pub vendor: Option<String>,
    /// Marketing name, e.g. "AMD Ryzen 9 7950X 16-Core Processor".
    pub brand: Option<String>,
    pub family: Option<u32>,
    pub model: Option<u32>,
    pub stepping: Option<u32>,
    pub microcode: Option<String>,
    pub packages: u32,
    pub physical_cores: u32,
    pub logical_cpus: u32,
    /// Present only on hybrid designs that the kernel exposes (Intel P/E cores).
    pub hybrid: Option<HybridInfo>,
    pub base_mhz: Option<u32>,
    pub min_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    pub caches: Vec<CacheInfo>,
    /// x86-64 microarchitecture level (1–4) derived from the feature flags.
    pub x86_64_level: Option<u8>,
    pub features: Vec<FeatureFlag>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct HybridInfo {
    pub performance_cores: u32,
    pub efficiency_cores: u32,
    pub performance_threads: u32,
    pub efficiency_threads: u32,
}

/// One kind of cache (e.g. "L2 unified, 1 MiB") and how many copies exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct CacheInfo {
    pub level: u8,
    /// "data", "instruction" or "unified".
    pub kind: String,
    pub size_kib: u32,
    pub ways: Option<u32>,
    pub line_bytes: Option<u32>,
    /// Number of separate cache instances of this kind.
    pub instances: u32,
    /// Logical CPUs sharing one instance.
    pub shared_by: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct FeatureFlag {
    /// Display name, e.g. "AVX-512F".
    pub name: String,
    /// The kernel flag it maps to, e.g. "avx512f".
    pub flag: String,
    pub group: FeatureGroup,
    pub present: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum FeatureGroup {
    Simd,
    Crypto,
    Virtualization,
    Security,
    Power,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct MemorySummary {
    #[ts(type = "number")]
    pub total_bytes: Option<u64>,
    #[ts(type = "number")]
    pub available_bytes: Option<u64>,
    #[ts(type = "number")]
    pub swap_total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct OsInfo {
    pub distro: Option<String>,
    pub kernel_release: Option<String>,
    pub kernel_version: Option<String>,
    pub hostname: Option<String>,
    pub boot_mode: Option<BootMode>,
    /// `None` when firmware does not report it (legacy BIOS, missing efivar).
    pub secure_boot: Option<bool>,
    #[ts(type = "number")]
    pub uptime_secs: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum BootMode {
    Uefi,
    Legacy,
}
