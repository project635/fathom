//! The data model shared by every Fathom surface (UI, CLI, reports).
//!
//! Every field a collector might fail to read is an `Option`, so one missing
//! file never blanks a whole page. Types are exported to TypeScript via ts-rs
//! (`cargo test -p fathom-core` writes them to `app/src/types/generated/`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Bump when the JSON shape changes in a way older readers cannot handle.
pub const SCHEMA_VERSION: u32 = 4;

/// One complete read of the machine.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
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
    #[serde(default)]
    pub graphics: Vec<GpuInfo>,
    #[serde(default)]
    pub displays: Vec<DisplayInfo>,
    #[serde(default)]
    pub storage: Vec<DriveInfo>,
    #[serde(default)]
    pub network: Vec<NetAdapter>,
    #[serde(default)]
    pub pci: Vec<PciDevice>,
    #[serde(default)]
    pub usb: Vec<UsbDevice>,
    #[serde(default)]
    pub power: PowerInfo,
    /// True when read by the privileged service (SMBIOS tables, SPD, SMART,
    /// serial numbers available). False for an unprivileged read.
    #[serde(default)]
    pub privileged: bool,
    /// Hardware trouble in the kernel log since boot. None when the log was
    /// not readable (unprivileged read).
    #[serde(default)]
    pub kernel_events: Option<Vec<KernelEvent>>,
    /// Sensor readings at the time of the snapshot.
    #[serde(default)]
    pub sensors: Option<SensorFrame>,
    /// Identifies this PC in saved benchmark runs (a hash, not a serial).
    #[serde(default)]
    pub bench_key: Option<String>,
    /// Fathom's own signed drivers and the Secure Boot key they need.
    /// None off the Fathom image.
    #[serde(default)]
    pub drivers: Option<DriverStatus>,
    /// Findings worth telling a person about, most serious first.
    #[serde(default)]
    pub insights: Vec<Insight>,
    /// Things a collector could not read, and why. Shown in Pro mode.
    pub notes: Vec<Note>,
}

/// Where the data came from. The UI shows a banner for anything but `Live`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum DataSource {
    #[default]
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
    /// Root-only fields (privileged read).
    #[serde(default)]
    pub serial: Option<String>,
    #[serde(default)]
    pub uuid: Option<String>,
    #[serde(default)]
    pub board_serial: Option<String>,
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
    /// Slots on the board (SMBIOS type 16), if reported.
    #[serde(default)]
    pub slots_total: Option<u32>,
    /// Largest total the board supports (SMBIOS type 16).
    #[serde(default)]
    #[ts(type = "number | null")]
    pub max_capacity_bytes: Option<u64>,
    /// Installed modules (SMBIOS type 17). Empty slots are left out.
    #[serde(default)]
    pub modules: Vec<MemoryModule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct MemoryModule {
    /// Slot label printed on the board, e.g. "DIMM_A2".
    pub locator: Option<String>,
    pub bank: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    /// "DDR4", "DDR5", "LPDDR5"…
    pub kind: Option<String>,
    /// "DIMM", "SO-DIMM"…
    pub form_factor: Option<String>,
    /// Fastest speed the module reports to the firmware (MT/s).
    pub rated_mts: Option<u32>,
    /// Speed it is actually running at (MT/s).
    pub configured_mts: Option<u32>,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
    pub serial: Option<String>,
    pub ranks: Option<u8>,
    pub configured_voltage_mv: Option<u32>,
    /// Decoded SPD chip contents, when the board lets Linux read it.
    pub spd: Option<SpdInfo>,
}

/// Contents of a module's SPD EEPROM (DDR4/DDR5).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct SpdInfo {
    pub kind: String,
    /// i2c bus address the chip answered on, e.g. "0-0050".
    pub source: String,
    #[ts(type = "number | null")]
    pub capacity_bytes: Option<u64>,
    pub module_type: Option<String>,
    pub manufacturer: Option<String>,
    pub dram_manufacturer: Option<String>,
    pub part_number: Option<String>,
    pub serial: Option<String>,
    /// e.g. "2024, week 12"
    pub manufactured: Option<String>,
    pub ecc: bool,
    pub jedec: Option<SpdProfile>,
    /// XMP (Intel) and EXPO (AMD) overclocking profiles stored on the module.
    pub profiles: Vec<SpdProfile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct SpdProfile {
    /// "JEDEC", "XMP 1", "EXPO 1"…
    pub name: String,
    pub mts: u32,
    pub cl: u32,
    pub trcd: u32,
    pub trp: u32,
    pub tras: u32,
    pub vdd_mv: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PciLink {
    /// PCIe generation (1–6) the link is running at now.
    pub gen: Option<u8>,
    pub width: Option<u8>,
    pub max_gen: Option<u8>,
    pub max_width: Option<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PciDevice {
    /// Bus address, e.g. "0000:01:00.0".
    pub address: String,
    pub vendor_id: String,
    pub device_id: String,
    pub subsystem: Option<String>,
    pub vendor: Option<String>,
    pub name: Option<String>,
    /// Class name, e.g. "VGA compatible controller".
    pub class: Option<String>,
    /// Raw class code, e.g. "0x030000".
    pub class_code: String,
    pub driver: Option<String>,
    pub link: Option<PciLink>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct UsbDevice {
    /// sysfs name, e.g. "3-2.1".
    pub port: String,
    pub vendor_id: String,
    pub product_id: String,
    pub vendor: Option<String>,
    pub name: Option<String>,
    /// "Mass storage", "Human interface", "Hub"…
    pub class: Option<String>,
    /// Negotiated speed in Mb/s (1.5, 12, 480, 5000, 10000, 20000…).
    pub speed_mbps: Option<f64>,
    /// USB version the device declares, e.g. "3.20".
    pub version: Option<String>,
    pub driver: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct GpuInfo {
    pub address: String,
    pub vendor: Option<String>,
    pub name: Option<String>,
    /// Board partner's product name, when the ID database has it.
    pub board: Option<String>,
    pub driver: Option<String>,
    #[ts(type = "number | null")]
    pub vram_bytes: Option<u64>,
    /// The GPU the firmware used to show the boot screen.
    pub primary: bool,
    /// Integrated into the CPU (shares system memory).
    pub integrated: bool,
    pub link: Option<PciLink>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct DisplayInfo {
    /// Kernel connector name, e.g. "DP-1", "HDMI-A-1", "eDP-1".
    pub connector: String,
    /// Connection type in plain words: "DisplayPort", "HDMI", "Built-in"…
    pub connection: String,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    /// Three-letter PNP code, e.g. "DEL".
    pub manufacturer_code: Option<String>,
    pub product_code: Option<String>,
    pub serial: Option<String>,
    pub year: Option<u16>,
    pub native_width: Option<u32>,
    pub native_height: Option<u32>,
    pub native_refresh_hz: Option<f64>,
    pub size_cm: Option<[u32; 2]>,
    /// Diagonal in inches, from the physical size.
    pub diagonal_in: Option<f64>,
    pub edid_version: Option<String>,
    /// Max refresh from the range-limits descriptor, if present.
    pub max_refresh_hz: Option<u32>,
    pub modes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct DriveInfo {
    /// Kernel name, e.g. "nvme0n1", "sda".
    pub name: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    #[ts(type = "number")]
    pub size_bytes: u64,
    /// "NVMe", "SATA", "USB", "SD/eMMC", "Virtual"…
    pub interface: String,
    /// "SSD", "HDD" or "Flash".
    pub media: String,
    pub removable: bool,
    /// True for the stick Fathom booted from.
    pub boot_medium: bool,
    pub partition_table: Option<String>,
    pub partitions: Vec<PartitionInfo>,
    /// PCIe link for NVMe drives.
    pub link: Option<PciLink>,
    pub smart: Option<SmartInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PartitionInfo {
    pub name: String,
    #[ts(type = "number")]
    pub size_bytes: u64,
    pub filesystem: Option<String>,
    pub label: Option<String>,
    /// GPT partition name or type, e.g. "EFI System".
    pub kind: Option<String>,
}

/// Health data from smartctl. Fields are absent when the drive does not report them.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct SmartInfo {
    /// Drive's own overall verdict.
    pub passed: Option<bool>,
    pub temperature_c: Option<i32>,
    #[ts(type = "number | null")]
    pub power_on_hours: Option<u64>,
    #[ts(type = "number | null")]
    pub power_cycles: Option<u64>,
    /// NVMe: percentage of rated endurance used (can exceed 100).
    pub percent_used: Option<u32>,
    /// NVMe: spare blocks left, percent.
    pub available_spare: Option<u32>,
    /// NVMe: the drive's own alarm level for spare blocks, percent.
    pub spare_threshold: Option<u32>,
    /// NVMe critical-warning bits: 0 spare below threshold, 1 temperature,
    /// 2 reliability degraded, 3 read-only, 4 backup failed.
    pub critical_warning: Option<u32>,
    #[ts(type = "number | null")]
    pub media_errors: Option<u64>,
    #[ts(type = "number | null")]
    pub unsafe_shutdowns: Option<u64>,
    #[ts(type = "number | null")]
    pub data_written_bytes: Option<u64>,
    /// SATA: sectors moved to spare area (rising = trouble).
    #[ts(type = "number | null")]
    pub reallocated_sectors: Option<u64>,
    #[ts(type = "number | null")]
    pub pending_sectors: Option<u64>,
    #[ts(type = "number | null")]
    pub uncorrectable_sectors: Option<u64>,
    /// SATA link speed now / maximum, e.g. "6.0 Gb/s".
    pub link_current: Option<String>,
    pub link_max: Option<String>,
    /// HDD spindle speed in RPM.
    pub rpm: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct NetAdapter {
    pub interface: String,
    /// "Ethernet", "Wi-Fi" or "Other".
    pub kind: String,
    pub name: Option<String>,
    pub driver: Option<String>,
    pub mac: Option<String>,
    /// Interface state: "up", "down", "unknown"…
    pub state: Option<String>,
    /// Negotiated speed in Mb/s, when the link is up.
    pub speed_mbps: Option<u32>,
    /// Bus the adapter sits on: "PCIe" or "USB".
    pub bus: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PowerInfo {
    pub batteries: Vec<BatteryInfo>,
    /// Mains adapter plugged in (None when there is no adapter to report).
    pub ac_online: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct BatteryInfo {
    pub name: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub technology: Option<String>,
    /// "Charging", "Discharging", "Full", "Not charging"…
    pub status: Option<String>,
    /// Charge now, percent.
    pub charge_percent: Option<u32>,
    /// Full capacity today vs. when new, percent (100 = like new).
    pub health_percent: Option<f64>,
    pub design_wh: Option<f64>,
    pub full_wh: Option<f64>,
    pub cycle_count: Option<u32>,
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

/// One reading of every live sensor. Produced every second by the sampler.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct SensorFrame {
    /// Milliseconds since the Unix epoch.
    #[ts(type = "number")]
    pub at_ms: u64,
    /// Whole-CPU busy percentage since the previous frame.
    pub cpu_usage: Option<f32>,
    /// Average current clock across logical CPUs, MHz.
    pub cpu_mhz: Option<u32>,
    pub cores: Vec<CoreLive>,
    /// CPU package power from RAPL, watts (root only).
    pub cpu_power_w: Option<f32>,
    #[ts(type = "number | null")]
    pub memory_used_bytes: Option<u64>,
    pub sensors: Vec<Sensor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct CoreLive {
    pub cpu: u32,
    pub mhz: Option<u32>,
    pub usage: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Sensor {
    /// Stable key for history, e.g. "k10temp-pci-00c3/temp1".
    pub id: String,
    /// Group shown to people, e.g. "CPU", "Motherboard", "NVMe: Samsung SSD 990 PRO".
    pub device: String,
    pub label: String,
    pub kind: SensorKind,
    pub value: f64,
    /// Warning and critical limits the hardware reports, if any.
    pub max: Option<f64>,
    pub crit: Option<f64>,
    /// Kernel driver that produced it (Pro view), e.g. "k10temp".
    pub chip: String,
    /// True when the label is a real name rather than a numbered input.
    pub labelled: bool,
    /// Motherboard voltages: the rail's expected value (12.0 for +12V), when
    /// Fathom knows the board. Absent in records saved before 1.2.
    #[serde(default)]
    pub nominal: Option<f64>,
    /// Motherboard voltage input shown as the chip reads it, because the
    /// board's wiring (which rail, which divider) is not known.
    #[serde(default)]
    pub unscaled: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum SensorKind {
    /// °C
    #[default]
    Temperature,
    /// RPM
    Fan,
    /// V
    Voltage,
    /// W
    Power,
    /// A
    Current,
    /// % (GPU load, fan duty)
    Percent,
    /// MHz
    Clock,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct KernelEvent {
    /// e.g. "machine_check", "pcie_corrected", "disk_io".
    pub kind: String,
    pub count: u32,
    /// First matching log line, for the Pro view.
    pub example: String,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Severity {
    /// Act now: failing hardware, data at risk.
    Risk,
    /// Worth checking: performance left on the table, early warning signs.
    #[default]
    Watch,
    /// Good to know.
    Info,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Insight {
    /// Stable id, e.g. "memory.below_profile" or "storage.pending:sda".
    pub id: String,
    pub severity: Severity,
    /// Page it belongs to (matches the UI's page ids).
    pub page: String,
    /// The device it is about (drive name, USB port, PCI address), if any.
    pub subject: Option<String>,
    /// One short line.
    pub title: String,
    /// What it means, in plain words.
    pub detail: String,
    /// What to do about it, if anything.
    pub action: Option<String>,
}

/// Drivers Fathom builds and signs itself (NVIDIA's driver, Super I/O sensor
/// drivers), and whether this PC's Secure Boot lets them load.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct DriverStatus {
    /// NVIDIA driver version in this image; None when built without it.
    pub nvidia_version: Option<String>,
    pub key: KeyState,
    /// What happened with NVIDIA's driver at boot. None: no NVIDIA graphics card.
    pub gpu: Option<GpuDriverChoice>,
    /// One entry per extra sensor driver ("it87", "nct6687").
    pub sensors: Vec<SensorDriver>,
    /// Enrolling the Fathom key would unlock a driver this PC needs.
    pub key_would_help: bool,
}

/// The Fathom driver key in the firmware's Machine Owner Key list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum KeyState {
    /// Secure Boot is off (or legacy BIOS): every driver loads, no key needed.
    NotNeeded,
    Enrolled,
    /// Queued: the firmware asks to confirm it on the next restart.
    Pending,
    NotEnrolled,
    #[default]
    Unknown,
}

/// Outcome of picking the driver for NVIDIA graphics cards at boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum GpuDriverChoice {
    /// NVIDIA's driver is running.
    Nvidia,
    /// Turned off for this boot ("safe graphics" boot option).
    Disabled,
    /// Secure Boot refused it: the Fathom key is not enrolled.
    Key,
    /// The card is older than NVIDIA's open driver supports (before GTX 16 / RTX 20).
    Unsupported,
    Failed,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct SensorDriver {
    pub module: String,
    pub state: SensorDriverState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum SensorDriverState {
    /// Fathom's driver is running.
    Loaded,
    /// This PC does not have the chip.
    #[default]
    Absent,
    /// Ours was refused (Secure Boot); the kernel's older driver is used instead.
    KernelDriver,
    /// Ours was refused and there is no fallback.
    Refused,
}
