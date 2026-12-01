//! Fathom for Windows: this PC's hardware, live.
//!
//! The Windows helper (`windows/fathom-sensors`, C# on LibreHardwareMonitor)
//! reports what only Windows APIs can see: the raw SMBIOS table, display
//! EDIDs, drives, network adapters, Plug and Play devices, batteries and
//! LibreHardwareMonitor's sensor tree. This module turns that JSON into the
//! same `Snapshot` and `SensorFrame` the stick produces, reusing the stick's
//! SMBIOS and EDID parsers, so every page and every insight works unchanged.
//!
//! It is plain data conversion (no Windows calls), so it is tested here with
//! recorded helper output.

use serde::{Deserialize, Serialize};

use crate::model::*;

/// Helper output for `fathom-sensors snapshot`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperSnapshot {
    pub version: u32,
    /// GetSystemFirmwareTable('RSMB') buffer, base64.
    pub smbios_b64: Option<String>,
    /// EDID blocks of connected displays, base64.
    pub edid_b64: Vec<String>,
    pub os: HelperOs,
    pub cpu: HelperCpu,
    pub memory: HelperMemory,
    pub gpus: Vec<HelperGpu>,
    pub disks: Vec<HelperDisk>,
    pub nics: Vec<HelperNic>,
    pub pnp: Vec<HelperPnp>,
    pub batteries: Vec<HelperBattery>,
    pub ac_online: Option<bool>,
    pub pawnio: PawnIoStatus,
    pub frame: HelperFrame,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperOs {
    /// "Windows 11 Pro"
    pub product: Option<String>,
    /// "24H2"
    pub display_version: Option<String>,
    /// "26100.2033"
    pub build: Option<String>,
    pub hostname: Option<String>,
    pub uptime_s: Option<u64>,
    pub uefi: Option<bool>,
    pub secure_boot: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperCpu {
    pub packages: Option<u32>,
    pub cores: Option<u32>,
    pub threads: Option<u32>,
    pub max_mhz: Option<u32>,
    pub l2_kib: Option<u32>,
    pub l3_kib: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperMemory {
    pub total: Option<u64>,
    pub available: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperGpu {
    pub name: Option<String>,
    pub vendor: Option<String>,
    pub driver_version: Option<String>,
    pub vram: Option<u64>,
    /// "PCI\VEN_10DE&DEV_2684&…"
    pub pnp_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperDisk {
    /// Windows disk number.
    pub number: Option<u32>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub size: u64,
    /// MSFT_PhysicalDisk BusType: 17 NVMe, 11 SATA, 7 USB, 3 ATA, 10 SAS, 8 RAID, 12 SD, 13 MMC.
    pub bus_type: Option<u32>,
    /// MSFT_PhysicalDisk MediaType: 3 HDD, 4 SSD, 5 SCM.
    pub media_type: Option<u32>,
    /// MSFT_PhysicalDisk HealthStatus: 0 Healthy, 1 Warning, 2 Unhealthy.
    pub health: Option<u32>,
    pub removable: bool,
    /// MSFT_StorageReliabilityCounter.
    pub temperature_c: Option<i32>,
    pub wear_percent: Option<u32>,
    pub power_on_hours: Option<u64>,
    pub read_errors_uncorrected: Option<u64>,
    /// "GPT" / "MBR"
    pub partition_style: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperNic {
    pub name: Option<String>,
    pub description: Option<String>,
    pub mac: Option<String>,
    pub speed_mbps: Option<u32>,
    pub up: Option<bool>,
    /// "Ethernet", "Wireless80211", …
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperPnp {
    /// "PCI\VEN_8086&DEV_7A70&SUBSYS_…\3&11583659&0&A0"
    pub id: String,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub class: Option<String>,
    pub service: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperBattery {
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub charge_percent: Option<u32>,
    /// Win32_Battery BatteryStatus: 1 discharging, 2 on AC, 3 fully charged, 6–9 charging.
    pub status: Option<u32>,
    pub design_mwh: Option<u64>,
    pub full_mwh: Option<u64>,
    pub cycle_count: Option<u32>,
}

/// PawnIO, the signed driver LibreHardwareMonitor needs for the
/// motherboard sensor chip, fans and some CPU readings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(default)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PawnIoStatus {
    pub installed: bool,
    pub version: Option<String>,
    /// The driver opened (installed and running).
    pub loaded: bool,
}

/// Result of `fathom-sensors install-pawnio` (the one-click PawnIO install).
#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(default)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct PawnIoInstall {
    pub ok: bool,
    /// Installed, but the driver only starts after Windows restarts.
    pub restart_needed: bool,
    pub error: Option<String>,
    /// Subject of the certificate that signed the installer.
    pub signer: Option<String>,
    pub exit_code: Option<i32>,
    pub status: PawnIoStatus,
}

/// Helper output for one sensor read (`fathom-sensors watch` prints one per line).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperFrame {
    pub at_ms: u64,
    pub hardware: Vec<HelperHardware>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperHardware {
    /// LibreHardwareMonitor HardwareType: Cpu, Motherboard, SuperIO, Memory,
    /// GpuNvidia, GpuAmd, GpuIntel, Storage, Network, Battery, EmbeddedController…
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    /// "/amdcpu/0", "/lpc/nct6799d/0"…
    pub id: String,
    pub sensors: Vec<HelperSensor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperSensor {
    pub name: String,
    /// LibreHardwareMonitor SensorType: Voltage, Clock, Temperature, Load, Fan, Power, Current, Control, Level, Data…
    #[serde(rename = "type")]
    pub kind: String,
    pub value: Option<f64>,
    pub max: Option<f64>,
    pub id: String,
}

/// Turn one helper frame into Fathom's sensor frame.
pub fn frame_from(f: &HelperFrame) -> SensorFrame {
    let mut frame = SensorFrame { at_ms: f.at_ms, ..Default::default() };
    for hw in &f.hardware {
        let device = device_name(hw);
        for s in &hw.sensors {
            let Some(value) = s.value.filter(|v| v.is_finite()) else { continue };
            // Whole-CPU figures the strip and overview use.
            if hw.kind == "Cpu" {
                match (s.kind.as_str(), s.name.as_str()) {
                    ("Load", "CPU Total") => frame.cpu_usage = Some(value as f32),
                    ("Power", "Package" | "CPU Package") => frame.cpu_power_w = Some(value as f32),
                    ("Load", n) if n.starts_with("CPU Core #") && !n.contains("Thread") => {
                        if let Some(i) = core_index(n) {
                            core(&mut frame, i).usage = Some(value as f32);
                        }
                    }
                    ("Clock", n) if n.starts_with("Core #") || n.starts_with("CPU Core #") => {
                        if let Some(i) = core_index(n) {
                            core(&mut frame, i).mhz = Some(value.round() as u32);
                        }
                    }
                    _ => {}
                }
            }
            if hw.kind == "Memory" && s.kind == "Data" && s.name == "Memory Used" {
                frame.memory_used_bytes = Some((value * 1024.0 * 1024.0 * 1024.0) as u64);
            }
            let kind = match s.kind.as_str() {
                "Temperature" => SensorKind::Temperature,
                "Fan" => SensorKind::Fan,
                "Voltage" => SensorKind::Voltage,
                "Power" => SensorKind::Power,
                "Current" => SensorKind::Current,
                "Clock" => SensorKind::Clock,
                // GPU load and fan duty are useful; per-thread CPU loads are in `cores`.
                "Load" | "Control" if hw.kind != "Cpu" => SensorKind::Percent,
                "Level" if hw.kind == "Battery" => SensorKind::Percent,
                _ => continue,
            };
            if hw.kind == "Cpu" && kind == SensorKind::Clock {
                continue; // per-core clocks feed `cores` and the average below
            }
            let mut sensor = Sensor {
                id: format!("{}{}", hw.id, s.id.strip_prefix(&hw.id).unwrap_or(&s.id)),
                device: device.clone(),
                label: s.name.clone(),
                kind,
                value,
                // LHM's "max" is the highest value seen, not a limit: not mapped.
                chip: chip_name(hw),
                labelled: true,
                ..Default::default()
            };
            if kind == SensorKind::Voltage && device == "Motherboard" {
                // LibreHardwareMonitor already names and scales known boards; its
                // "Voltage #n" inputs are the raw, unscaled ones.
                match crate::voltages::lhm_rail(&s.name) {
                    Some((label, nominal)) => {
                        sensor.label = label;
                        sensor.nominal = nominal;
                    }
                    None => {
                        sensor.unscaled = true;
                        sensor.labelled = false;
                        sensor.label = s.name.replace("Voltage #", "Voltage input ");
                    }
                }
            }
            frame.sensors.push(sensor);
        }
    }
    let mhz: Vec<u32> = frame.cores.iter().filter_map(|c| c.mhz).collect();
    if !mhz.is_empty() {
        frame.cpu_mhz = Some(mhz.iter().sum::<u32>() / mhz.len() as u32);
    }
    frame
}

fn core_index(name: &str) -> Option<u32> {
    name.rsplit('#').next()?.split_whitespace().next()?.parse::<u32>().ok().map(|n| n.saturating_sub(1))
}

fn core(frame: &mut SensorFrame, cpu: u32) -> &mut CoreLive {
    if let Some(i) = frame.cores.iter().position(|c| c.cpu == cpu) {
        return &mut frame.cores[i];
    }
    frame.cores.push(CoreLive { cpu, ..Default::default() });
    frame.cores.sort_by_key(|c| c.cpu);
    let i = frame.cores.iter().position(|c| c.cpu == cpu).unwrap_or(0);
    &mut frame.cores[i]
}

/// Device names as the stick uses them, so Sensors groups and insights match.
fn device_name(hw: &HelperHardware) -> String {
    match hw.kind.as_str() {
        "Cpu" => "CPU".into(),
        "Motherboard" | "SuperIO" => "Motherboard".into(),
        "EmbeddedController" => "Motherboard (embedded controller)".into(),
        "GpuNvidia" | "GpuAmd" | "GpuIntel" => format!("GPU: {}", hw.name),
        "Storage" => format!("Drive: {}", hw.name),
        "Memory" => "Memory".into(),
        "Battery" => "Battery".into(),
        "Network" => format!("Network: {}", hw.name),
        _ => hw.name.clone(),
    }
}

/// A short chip name like the stick's hwmon names ("nct6799d", "amdcpu").
fn chip_name(hw: &HelperHardware) -> String {
    let parts: Vec<&str> = hw.id.trim_start_matches('/').split('/').collect();
    match parts.as_slice() {
        ["lpc", chip, ..] => chip.to_string(),
        [first, ..] => first.to_string(),
        _ => hw.kind.to_ascii_lowercase(),
    }
}

/// Turn the helper's one-off report into a full snapshot of this PC.
pub fn snapshot_from(h: &HelperSnapshot) -> Snapshot {
    use base64::Engine as _;
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.decode(s.trim()).ok();

    // Board, BIOS and memory modules from SMBIOS, exactly as on the stick.
    let rsmb = h.smbios_b64.as_deref().and_then(b64).unwrap_or_default();
    let table = crate::smbios::from_windows_rsmb(&rsmb);
    let structs = crate::smbios::parse(table);
    let system = crate::smbios::system_info(&structs);
    let (slots_total, max_capacity_bytes) = crate::smbios::memory_arrays(&structs);
    let modules = crate::smbios::memory_devices(&structs);

    let id = crate::collect::cpuid::read();
    let known: std::collections::BTreeSet<&str> = crate::collect::cpuid::KNOWN.iter().copied().collect();
    let features = crate::collect::cpu::features(&id.flags, Some(&id.vendor_id))
        .into_iter()
        .filter(|f| known.contains(f.flag.as_str()))
        .collect();
    let mut caches = Vec::new();
    for (level, kib) in [(2u8, h.cpu.l2_kib), (3, h.cpu.l3_kib)] {
        if let Some(size_kib) = kib.filter(|&k| k > 0) {
            caches.push(CacheInfo { level, kind: "Unified".into(), size_kib, ways: None, line_bytes: None, instances: 1, shared_by: 0 });
        }
    }
    let cpu = CpuInfo {
        vendor: Some(crate::collect::cpu::vendor_name(&id.vendor_id).to_string()),
        brand: id.brand.clone(),
        family: Some(id.family),
        model: Some(id.model),
        stepping: Some(id.stepping),
        packages: h.cpu.packages.unwrap_or(1),
        physical_cores: h.cpu.cores.unwrap_or(0),
        logical_cpus: h.cpu.threads.unwrap_or(0),
        max_mhz: h.cpu.max_mhz,
        caches,
        x86_64_level: crate::collect::cpu::x86_64_level(&id.flags),
        features,
        ..Default::default()
    };
    let memory = MemorySummary {
        total_bytes: h.memory.total,
        available_bytes: h.memory.available,
        slots_total,
        max_capacity_bytes,
        modules,
        ..Default::default()
    };
    let os = OsInfo {
        distro: h.os.product.as_ref().map(|p| match &h.os.display_version {
            Some(v) => format!("{p} {v}"),
            None => p.clone(),
        }),
        kernel_release: h.os.build.as_ref().map(|b| format!("Build {b}")),
        kernel_version: None,
        hostname: h.os.hostname.clone(),
        boot_mode: h.os.uefi.map(|u| if u { BootMode::Uefi } else { BootMode::Legacy }),
        secure_boot: h.os.secure_boot,
        uptime_secs: h.os.uptime_s,
    };

    let pci: Vec<PciDevice> = h.pnp.iter().filter_map(pci_device).collect();
    let usb: Vec<UsbDevice> = h.pnp.iter().filter_map(usb_device).collect();
    let graphics = h
        .gpus
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let (vid, did) = g.pnp_id.as_deref().map(pci_ids).unwrap_or_default();
            GpuInfo {
                address: g.pnp_id.clone().unwrap_or_else(|| format!("gpu{i}")),
                vendor: g.vendor.clone().or_else(|| vid.as_deref().map(vendor_from_id).map(String::from)),
                name: g.name.clone(),
                driver: g.driver_version.as_ref().map(|v| format!("Windows driver {v}")),
                vram_bytes: g.vram,
                primary: i == 0,
                // Intel graphics on the CPU's bus, and AMD APUs, report this way.
                integrated: vid.as_deref() == Some("8086") || did.is_none(),
                ..Default::default()
            }
        })
        .collect();
    let displays = h
        .edid_b64
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let edid = crate::edid::parse(&b64(e)?)?;
            let mut d = DisplayInfo { connector: format!("Display {}", i + 1), connection: "Connected".into(), ..Default::default() };
            crate::collect::display::apply_edid(&mut d, edid, &Default::default());
            Some(d)
        })
        .collect();
    let storage = h.disks.iter().map(drive).collect();
    let network = h
        .nics
        .iter()
        .filter(|n| n.kind.as_deref() != Some("Loopback") && n.kind.as_deref() != Some("Tunnel"))
        .map(|n| NetAdapter {
            interface: n.name.clone().unwrap_or_default(),
            kind: match n.kind.as_deref() {
                Some("Wireless80211") => "Wi-Fi",
                Some("Ethernet" | "GigabitEthernet" | "FastEthernetT") => "Ethernet",
                _ => "Other",
            }
            .into(),
            name: n.description.clone(),
            driver: None,
            mac: n.mac.as_ref().filter(|m| m.len() == 12).map(|m| {
                m.as_bytes().chunks(2).map(|c| String::from_utf8_lossy(c).to_ascii_lowercase()).collect::<Vec<_>>().join(":")
            }),
            state: n.up.map(|u| if u { "up" } else { "down" }.into()),
            speed_mbps: n.speed_mbps.filter(|&s| s > 0),
            bus: None,
        })
        .collect();
    let power = PowerInfo {
        batteries: h
            .batteries
            .iter()
            .enumerate()
            .map(|(i, b)| BatteryInfo {
                name: b.name.clone().unwrap_or_else(|| format!("Battery {}", i + 1)),
                manufacturer: b.manufacturer.clone(),
                status: b.status.map(|s| match s {
                    1 => "Discharging",
                    3 => "Full",
                    6..=9 => "Charging",
                    _ => "Not charging",
                }
                .into()),
                charge_percent: b.charge_percent,
                design_wh: b.design_mwh.map(|m| m as f64 / 1000.0),
                full_wh: b.full_mwh.map(|m| m as f64 / 1000.0),
                health_percent: match (b.full_mwh, b.design_mwh) {
                    (Some(f), Some(d)) if d > 0 => Some((f as f64 / d as f64 * 1000.0).round() / 10.0),
                    _ => None,
                },
                cycle_count: b.cycle_count,
                ..Default::default()
            })
            .collect(),
        ac_online: h.ac_online,
    };

    let mut snap = Snapshot {
        schema_version: crate::SCHEMA_VERSION,
        collected_at: crate::now_rfc3339(),
        source: DataSource::Live,
        system,
        cpu,
        memory,
        os,
        graphics,
        displays,
        storage,
        network,
        pci,
        usb,
        power,
        privileged: true,
        kernel_events: None,
        sensors: Some(frame_from(&h.frame)),
        ..Default::default()
    };
    snap.bench_key = Some(crate::bench::pc_key(&snap.system, &snap.cpu, &snap.memory));
    snap.insights = crate::insights::analyze(&snap);
    snap
}

/// "PCI\VEN_10DE&DEV_2684&…" → ("10de", "2684").
fn pci_ids(id: &str) -> (Option<String>, Option<String>) {
    let field = |k: &str| {
        id.split(['\\', '&'])
            .find_map(|p| p.strip_prefix(k))
            .map(|v| v.chars().take(4).collect::<String>().to_ascii_lowercase())
    };
    (field("VEN_"), field("DEV_"))
}

fn vendor_from_id(vid: &str) -> &'static str {
    match vid {
        "10de" => "NVIDIA",
        "1002" | "1022" => "AMD",
        "8086" => "Intel",
        _ => "Unknown",
    }
}

fn pci_device(p: &HelperPnp) -> Option<PciDevice> {
    if !p.id.starts_with("PCI\\") {
        return None;
    }
    let (vid, did) = pci_ids(&p.id);
    let subsys = p.id.split(['\\', '&']).find_map(|x| x.strip_prefix("SUBSYS_")).filter(|s| s.len() == 8);
    Some(PciDevice {
        address: p.id.rsplit('\\').next().unwrap_or(&p.id).to_string(),
        vendor_id: vid?,
        device_id: did?,
        subsystem: subsys.map(|s| format!("{}:{}", s[4..].to_ascii_lowercase(), s[..4].to_ascii_lowercase())),
        vendor: p.manufacturer.clone().filter(|m| !m.starts_with('(')),
        name: p.name.clone(),
        class: p.class.clone(),
        class_code: match p.class.as_deref() {
            Some("Display") => "0x030000".into(),
            Some("Net") => "0x020000".into(),
            Some("SCSIAdapter" | "HDC") => "0x010000".into(),
            Some("USB") => "0x0c0300".into(),
            Some("MEDIA") => "0x040300".into(),
            _ => String::new(),
        },
        driver: p.service.clone(),
        link: None,
    })
}

fn usb_device(p: &HelperPnp) -> Option<UsbDevice> {
    if !p.id.starts_with("USB\\VID_") || p.id.contains("&MI_") {
        return None; // interfaces of composite devices are listed once, via their parent
    }
    let field = |k: &str| {
        p.id.split(['\\', '&']).find_map(|x| x.strip_prefix(k)).map(|v| v.chars().take(4).collect::<String>().to_ascii_lowercase())
    };
    Some(UsbDevice {
        port: p.id.rsplit('\\').next().unwrap_or_default().to_string(),
        vendor_id: field("VID_")?,
        product_id: field("PID_")?,
        vendor: p.manufacturer.clone().filter(|m| !m.starts_with('(')),
        name: p.name.clone(),
        class: p.class.clone(),
        driver: p.service.clone(),
        ..Default::default()
    })
}

fn drive(d: &HelperDisk) -> DriveInfo {
    let interface = match d.bus_type {
        Some(17) => "NVMe",
        Some(11) => "SATA",
        Some(7) => "USB",
        Some(3) => "ATA",
        Some(10) => "SAS",
        Some(8) => "RAID",
        Some(12 | 13) => "SD/eMMC",
        _ => "Other",
    };
    let media = match (interface, d.media_type) {
        ("NVMe", _) => "SSD",
        ("SD/eMMC", _) => "Flash",
        ("USB", Some(3)) => "HDD",
        ("USB", _) => "Flash",
        (_, Some(3)) => "HDD",
        _ => "SSD",
    };
    let smart = SmartInfo {
        passed: d.health.map(|h| h == 0),
        temperature_c: d.temperature_c.filter(|&t| t > 0),
        power_on_hours: d.power_on_hours,
        percent_used: d.wear_percent,
        uncorrectable_sectors: d.read_errors_uncorrected,
        ..Default::default()
    };
    let has_smart = smart.passed.is_some() || smart.temperature_c.is_some() || smart.power_on_hours.is_some();
    DriveInfo {
        name: d.number.map(|n| format!("Disk {n}")).unwrap_or_else(|| "Disk".into()),
        model: d.model.clone(),
        serial: d.serial.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        firmware: d.firmware.clone(),
        size_bytes: d.size,
        interface: interface.into(),
        media: media.into(),
        removable: d.removable,
        partition_table: d.partition_style.clone(),
        smart: has_smart.then_some(smart),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorded helper report (trimmed): AMD desktop with NCT6799D, one NVMe.
    const REPORT: &str = include_str!("../tests/fixtures/windows-helper.json");

    #[test]
    fn helper_report_becomes_a_snapshot() {
        let h: HelperSnapshot = serde_json::from_str(REPORT).expect("fixture parses");
        let s = snapshot_from(&h);
        assert_eq!(s.system.board_name.as_deref(), Some("ROG STRIX X670E-E GAMING WIFI"));
        assert_eq!(s.memory.modules.len(), 2, "SMBIOS memory devices");
        assert_eq!(s.os.distro.as_deref(), Some("Windows 11 Pro 24H2"));
        assert_eq!(s.storage[0].interface, "NVMe");
        assert_eq!(s.storage[0].smart.as_ref().and_then(|m| m.temperature_c), Some(41));
        assert_eq!(s.network[0].mac.as_deref(), Some("a8:a1:59:12:34:56"));
        assert!(s.pci.iter().any(|d| d.vendor_id == "10de" && d.device_id == "2684"));
        assert!(s.usb.iter().any(|d| d.vendor_id == "046d"));
        assert!(s.bench_key.is_some());
        assert!(s.cpu.brand.is_some() || cfg!(not(target_arch = "x86_64")));
    }

    #[test]
    fn helper_frame_becomes_sensors() {
        let h: HelperSnapshot = serde_json::from_str(REPORT).unwrap();
        let f = frame_from(&h.frame);
        assert_eq!(f.cpu_usage, Some(12.5));
        assert_eq!(f.cpu_power_w, Some(48.0));
        assert_eq!(f.cores.len(), 2);
        assert_eq!(f.cpu_mhz, Some(4750));
        let get = |l: &str| f.sensors.iter().find(|s| s.label == l);
        let v12 = get("+12V").expect("named rail");
        assert_eq!((v12.device.as_str(), v12.nominal), ("Motherboard", Some(12.0)));
        let raw = f.sensors.iter().find(|s| s.unscaled).expect("an unscaled input");
        assert_eq!(raw.label, "Voltage input 7");
        assert!(get("CPU Package").is_some_and(|s| s.device == "CPU" && s.kind == SensorKind::Temperature));
        assert!(f.sensors.iter().any(|s| s.device.starts_with("GPU: ") && s.kind == SensorKind::Percent));
        assert_eq!(f.memory_used_bytes, Some(17_179_869_184));
    }

    /// On the Windows CI runner: the real helper's report of that machine
    /// (FATHOM_HELPER_REPORT) must convert into a usable snapshot.
    #[test]
    fn real_helper_report_converts() {
        let Ok(path) = std::env::var("FATHOM_HELPER_REPORT") else { return };
        let text = std::fs::read_to_string(&path).expect("helper report");
        let h: HelperSnapshot = serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).expect("helper JSON");
        let s = snapshot_from(&h);
        let f = frame_from(&h.frame);
        eprintln!(
            "runner: {:?} {:?} / board {:?} / cpu {:?} / {} drives / {} sensors",
            s.system.manufacturer, s.system.product, s.system.board_name, s.cpu.brand, s.storage.len(), f.sensors.len()
        );
        assert!(s.system.manufacturer.is_some() || s.system.product.is_some(), "SMBIOS system info");
        assert!(s.cpu.brand.is_some(), "CPU name");
        assert!(s.memory.total_bytes.is_some_and(|b| b > 0), "memory size");
        assert!(!s.storage.is_empty(), "drives");
        assert!(f.cpu_usage.is_some() || !f.sensors.is_empty(), "sensor readings");
    }
}
