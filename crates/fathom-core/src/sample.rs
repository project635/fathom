//! A fixed sample machine for UI development off the Fathom image.
//!
//! It is always tagged `DataSource::Sample`, and the UI shows a banner, so it
//! can never be mistaken for a real reading.

use std::collections::BTreeSet;

use crate::collect::cpu::{features, x86_64_level};
use crate::model::*;

pub fn snapshot() -> Snapshot {
    let mut s = build();
    s.insights = crate::insights::analyze(&s);
    s
}

fn build() -> Snapshot {
    // Zen 4 desktop flag subset, enough to drive the feature table honestly.
    let flags: BTreeSet<String> = "fpu cx8 cmov mmx fxsr sse sse2 lm nx lahf_lm cx16 popcnt \
        pni ssse3 sse4_1 sse4_2 sse4a avx avx2 fma f16c bmi1 bmi2 abm movbe xsave aes vaes \
        pclmulqdq vpclmulqdq sha_ni gfni rdrand rdseed svm npt smep smap umip user_shstk sme sev \
        nonstop_tsc cppc avx512f avx512bw avx512cd avx512dq avx512vl avx512_vnni avx512_bf16"
        .split_whitespace()
        .map(str::to_string)
        .collect();

    let cache = |level, kind: &str, size_kib, ways, instances, shared_by| CacheInfo {
        level,
        kind: kind.into(),
        size_kib,
        ways: Some(ways),
        line_bytes: Some(64),
        instances,
        shared_by,
    };

    Snapshot {
        schema_version: SCHEMA_VERSION,
        collected_at: crate::now_rfc3339(),
        source: DataSource::Sample,
        system: SystemInfo {
            manufacturer: Some("ASUS".into()),
            product: Some("Sample Desktop".into()),
            version: None,
            family: None,
            chassis: Some("Desktop".into()),
            board_vendor: Some("ASUSTeK COMPUTER INC.".into()),
            board_name: Some("ROG STRIX X670E-E GAMING WIFI".into()),
            board_version: Some("Rev 1.xx".into()),
            bios_vendor: Some("American Megatrends Inc.".into()),
            bios_version: Some("3205".into()),
            bios_date: Some("09/12/2026".into()),
            serial: None,
            uuid: Some("3f1c9a2e-5b7d-4e21-9a0c-6d2b8f4e1a77".into()),
            board_serial: Some("230912345678901".into()),
        },
        cpu: CpuInfo {
            vendor: Some("AMD".into()),
            brand: Some("AMD Ryzen 9 7950X 16-Core Processor".into()),
            family: Some(25),
            model: Some(97),
            stepping: Some(2),
            microcode: Some("0xa601209".into()),
            packages: 1,
            physical_cores: 16,
            logical_cpus: 32,
            hybrid: None,
            base_mhz: None,
            min_mhz: Some(545),
            max_mhz: Some(5881),
            caches: vec![
                cache(1, "data", 32, 8, 16, 2),
                cache(1, "instruction", 32, 8, 16, 2),
                cache(2, "unified", 1024, 8, 16, 2),
                cache(3, "unified", 32768, 16, 2, 16),
            ],
            x86_64_level: x86_64_level(&flags),
            features: features(&flags, Some("AMD")),
        },
        memory: MemorySummary {
            total_bytes: Some(64 * GIB - 1_400 * MIB),
            available_bytes: Some(58 * GIB),
            swap_total_bytes: Some(0),
            slots_total: Some(4),
            max_capacity_bytes: Some(192 * GIB),
            modules: vec![dimm("DIMM_A2", "0A1B2C3D"), dimm("DIMM_B2", "0A1B2C3E")],
        },
        os: OsInfo {
            distro: Some("Fathom (Debian GNU/Linux 13)".into()),
            kernel_release: Some("6.17.8+deb13-amd64".into()),
            kernel_version: None,
            hostname: Some("fathom".into()),
            boot_mode: Some(BootMode::Uefi),
            secure_boot: Some(true),
            uptime_secs: Some(94),
        },
        graphics: vec![
            GpuInfo {
                address: "0000:01:00.0".into(),
                vendor: Some("NVIDIA Corporation".into()),
                name: Some("AD104 [GeForce RTX 4070 Ti]".into()),
                board: Some("TUF Gaming GeForce RTX 4070 Ti".into()),
                driver: Some("nouveau".into()),
                vram_bytes: None,
                primary: true,
                integrated: false,
                link: Some(link(4, 16, 4, 16)),
            },
            GpuInfo {
                address: "0000:13:00.0".into(),
                vendor: Some("Advanced Micro Devices, Inc. [AMD/ATI]".into()),
                name: Some("Raphael [Radeon Graphics]".into()),
                board: None,
                driver: Some("amdgpu".into()),
                vram_bytes: Some(512 * MIB),
                primary: false,
                integrated: true,
                link: Some(link(4, 16, 4, 16)),
            },
        ],
        displays: vec![DisplayInfo {
            connector: "DP-1".into(),
            connection: "DisplayPort".into(),
            name: Some("DELL S2721DGF".into()),
            manufacturer: Some("Dell Inc.".into()),
            manufacturer_code: Some("DEL".into()),
            product_code: Some("A0F2".into()),
            serial: Some("8KF2A12".into()),
            year: Some(2021),
            native_width: Some(2560),
            native_height: Some(1440),
            native_refresh_hz: Some(59.95),
            size_cm: Some([60, 34]),
            diagonal_in: Some(27.2),
            edid_version: Some("1.4".into()),
            max_refresh_hz: Some(165),
            modes: vec!["2560x1440".into(), "1920x1080".into(), "1280x720".into()],
        }],
        storage: vec![
            DriveInfo {
                name: "nvme0n1".into(),
                model: Some("Samsung SSD 990 PRO 2TB".into()),
                serial: Some("S6Z2NJ0W123456".into()),
                firmware: Some("4B2QJXD7".into()),
                size_bytes: 2_000_398_934_016,
                interface: "NVMe".into(),
                media: "SSD".into(),
                removable: false,
                boot_medium: false,
                partition_table: Some("GPT".into()),
                partitions: vec![
                    part(
                        "nvme0n1p1",
                        100 * MIB,
                        Some("vfat"),
                        None,
                        Some("EFI system partition"),
                    ),
                    part(
                        "nvme0n1p2",
                        16 * MIB,
                        None,
                        None,
                        Some("Microsoft reserved partition"),
                    ),
                    part(
                        "nvme0n1p3",
                        1_999_000 * MIB,
                        Some("ntfs"),
                        Some("Windows"),
                        Some("Basic data partition"),
                    ),
                    part(
                        "nvme0n1p4",
                        750 * MIB,
                        Some("ntfs"),
                        None,
                        Some("Windows recovery"),
                    ),
                ],
                link: Some(link(4, 4, 4, 4)),
                smart: Some(SmartInfo {
                    passed: Some(true),
                    temperature_c: Some(41),
                    power_on_hours: Some(4211),
                    power_cycles: Some(902),
                    percent_used: Some(3),
                    available_spare: Some(100),
                    spare_threshold: Some(10),
                    critical_warning: Some(0),
                    media_errors: Some(0),
                    unsafe_shutdowns: Some(41),
                    data_written_bytes: Some(48_200_000_000_000),
                    ..Default::default()
                }),
            },
            DriveInfo {
                name: "sda".into(),
                model: Some("WDC WD40EZAZ-00SF3B0".into()),
                serial: Some("WD-WX12D80A1234".into()),
                firmware: Some("80.00A80".into()),
                size_bytes: 4_000_787_030_016,
                interface: "SATA".into(),
                media: "HDD".into(),
                removable: false,
                boot_medium: false,
                partition_table: Some("GPT".into()),
                partitions: vec![part(
                    "sda1",
                    3_815_447 * MIB,
                    Some("ntfs"),
                    Some("Storage"),
                    Some("Basic data partition"),
                )],
                link: None,
                smart: Some(SmartInfo {
                    passed: Some(true),
                    temperature_c: Some(36),
                    power_on_hours: Some(23874),
                    power_cycles: Some(1611),
                    reallocated_sectors: Some(8),
                    pending_sectors: Some(0),
                    uncorrectable_sectors: Some(0),
                    link_current: Some("6.0 Gb/s".into()),
                    link_max: Some("6.0 Gb/s".into()),
                    rpm: Some(5400),
                    ..Default::default()
                }),
            },
            DriveInfo {
                name: "sdb".into(),
                model: Some("SanDisk Ultra Fit".into()),
                serial: None,
                firmware: Some("1.00".into()),
                size_bytes: 32_015_679_488,
                interface: "USB".into(),
                media: "Flash".into(),
                removable: true,
                boot_medium: true,
                partition_table: Some("GPT".into()),
                partitions: vec![
                    part(
                        "sdb1",
                        650 * MIB,
                        Some("vfat"),
                        Some("FATHOM"),
                        Some("FATHOM"),
                    ),
                    part(
                        "sdb2",
                        29_880 * MIB,
                        Some("exfat"),
                        Some("FATHOM-DATA"),
                        Some("FATHOM-DATA"),
                    ),
                ],
                link: None,
                smart: None,
            },
        ],
        network: vec![
            NetAdapter {
                interface: "enp10s0".into(),
                kind: "Ethernet".into(),
                name: Some("Ethernet Controller I225-V".into()),
                driver: Some("igc".into()),
                mac: Some("a8:5e:45:12:34:56".into()),
                state: Some("down".into()),
                speed_mbps: None,
                bus: Some("PCIe".into()),
            },
            NetAdapter {
                interface: "wlp9s0".into(),
                kind: "Wi-Fi".into(),
                name: Some("MT7922 802.11ax PCI Express Wireless Network Adapter".into()),
                driver: Some("mt7921e".into()),
                mac: Some("c8:94:02:ab:cd:ef".into()),
                state: Some("down".into()),
                speed_mbps: None,
                bus: Some("PCIe".into()),
            },
        ],
        pci: vec![
            pci(
                "0000:00:00.0",
                "1022",
                "14d8",
                "Advanced Micro Devices, Inc. [AMD]",
                "Raphael/Granite Ridge Root Complex",
                "Host bridge",
                "0x060000",
                None,
                None,
            ),
            pci(
                "0000:01:00.0",
                "10de",
                "2782",
                "NVIDIA Corporation",
                "AD104 [GeForce RTX 4070 Ti]",
                "VGA compatible controller",
                "0x030000",
                Some("nouveau"),
                Some(link(4, 16, 4, 16)),
            ),
            pci(
                "0000:01:00.1",
                "10de",
                "22bc",
                "NVIDIA Corporation",
                "AD104 High Definition Audio Controller",
                "Audio device",
                "0x040300",
                Some("snd_hda_intel"),
                Some(link(4, 16, 4, 16)),
            ),
            pci(
                "0000:04:00.0",
                "144d",
                "a80c",
                "Samsung Electronics Co Ltd",
                "NVMe SSD Controller S4LV008[Pascal]",
                "NVM Express",
                "0x010802",
                Some("nvme"),
                Some(link(4, 4, 4, 4)),
            ),
            pci(
                "0000:09:00.0",
                "14c3",
                "0616",
                "MEDIATEK Corp.",
                "MT7922 802.11ax PCI Express Wireless Network Adapter",
                "Network controller",
                "0x028000",
                Some("mt7921e"),
                Some(link(2, 1, 2, 1)),
            ),
            pci(
                "0000:0a:00.0",
                "8086",
                "15f3",
                "Intel Corporation",
                "Ethernet Controller I225-V",
                "Ethernet controller",
                "0x020000",
                Some("igc"),
                Some(link(2, 1, 2, 1)),
            ),
            pci(
                "0000:13:00.0",
                "1002",
                "164e",
                "Advanced Micro Devices, Inc. [AMD/ATI]",
                "Raphael",
                "VGA compatible controller",
                "0x030000",
                Some("amdgpu"),
                Some(link(4, 16, 4, 16)),
            ),
            pci(
                "0000:13:00.3",
                "1022",
                "15b6",
                "Advanced Micro Devices, Inc. [AMD]",
                "Raphael/Granite Ridge USB 3.1 xHCI",
                "USB controller",
                "0x0c0330",
                Some("xhci_hcd"),
                Some(link(4, 16, 4, 16)),
            ),
        ],
        usb: vec![
            usb(
                "1-2",
                "046d",
                "c52b",
                "Logitech, Inc.",
                "Unifying Receiver",
                "Human interface (keyboard, mouse…)",
                12.0,
                "2.00",
                Some("usbhid"),
            ),
            usb(
                "1-5",
                "0b05",
                "19af",
                "ASUSTek Computer, Inc.",
                "AURA LED Controller",
                "Human interface (keyboard, mouse…)",
                12.0,
                "2.00",
                Some("usbhid"),
            ),
            usb(
                "2-1",
                "0781",
                "5583",
                "SanDisk Corp.",
                "Ultra Fit",
                "Mass storage",
                5000.0,
                "3.20",
                Some("usb-storage"),
            ),
        ],
        power: PowerInfo {
            batteries: vec![],
            ac_online: None,
        },
        privileged: true,
        kernel_events: Some(vec![]),
        sensors: Some(sensors()),
        // Secure Boot on and the Fathom key not yet enrolled, so the RTX card
        // fell back to nouveau: shows the one-time key setup on Graphics.
        bench_key: Some(crate::bench::machine_key(
            "3f1c9a2e-5b7d-4e21-9a0c-6d2b8f4e1a77",
            "AMD Ryzen 9 7950X 16-Core Processor",
        )),
        drivers: Some(DriverStatus {
            nvidia_version: Some("620.70.10-1".into()),
            key: KeyState::NotEnrolled,
            gpu: Some(GpuDriverChoice::Key),
            sensors: vec![
                SensorDriver {
                    module: "it87".into(),
                    state: SensorDriverState::Absent,
                },
                SensorDriver {
                    module: "nct6687".into(),
                    state: SensorDriverState::Absent,
                },
            ],
            key_would_help: true,
        }),
        insights: Vec::new(),
        notes: vec![Note {
            area: "sample".into(),
            message: "Sample data: not read from this computer.".into(),
        }],
    }
}

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

fn link(gen: u8, width: u8, max_gen: u8, max_width: u8) -> PciLink {
    PciLink {
        gen: Some(gen),
        width: Some(width),
        max_gen: Some(max_gen),
        max_width: Some(max_width),
    }
}

/// 32 GB DDR5 EXPO kit running at JEDEC 4800 (EXPO not enabled in the BIOS).
fn dimm(locator: &str, serial: &str) -> MemoryModule {
    let profile = |name: &str, mts, cl, trcd, trp, tras, vdd| SpdProfile {
        name: name.into(),
        mts,
        cl,
        trcd,
        trp,
        tras,
        vdd_mv: vdd,
    };
    MemoryModule {
        locator: Some(locator.into()),
        bank: Some("BANK 0".into()),
        size_bytes: Some(32 * GIB),
        kind: Some("DDR5".into()),
        form_factor: Some("DIMM".into()),
        rated_mts: Some(4800),
        configured_mts: Some(4800),
        manufacturer: Some("G Skill Intl".into()),
        part_number: Some("F5-6000J3040G32G".into()),
        serial: Some(serial.into()),
        ranks: Some(2),
        configured_voltage_mv: Some(1100),
        spd: Some(SpdInfo {
            kind: "DDR5".into(),
            source: "1-0051".into(),
            capacity_bytes: Some(32 * GIB),
            module_type: Some("UDIMM".into()),
            manufacturer: Some("G.Skill".into()),
            dram_manufacturer: Some("SK Hynix".into()),
            part_number: Some("F5-6000J3040G32G".into()),
            serial: Some(serial.into()),
            manufactured: Some("2023, week 40".into()),
            ecc: false,
            jedec: Some(profile("JEDEC", 4800, 40, 39, 39, 77, None)),
            profiles: vec![profile("EXPO 1", 6000, 30, 40, 40, 96, Some(1350))],
        }),
    }
}

fn part(
    name: &str,
    size: u64,
    fs: Option<&str>,
    label: Option<&str>,
    kind: Option<&str>,
) -> PartitionInfo {
    PartitionInfo {
        name: name.into(),
        size_bytes: size,
        filesystem: fs.map(Into::into),
        label: label.map(Into::into),
        kind: kind.map(Into::into),
    }
}

#[allow(clippy::too_many_arguments)]
fn pci(
    addr: &str,
    v: &str,
    d: &str,
    vendor: &str,
    name: &str,
    class: &str,
    code: &str,
    driver: Option<&str>,
    link: Option<PciLink>,
) -> PciDevice {
    PciDevice {
        address: addr.into(),
        vendor_id: v.into(),
        device_id: d.into(),
        subsystem: None,
        vendor: Some(vendor.into()),
        name: Some(name.into()),
        class: Some(class.into()),
        class_code: code.into(),
        driver: driver.map(Into::into),
        link,
    }
}

#[allow(clippy::too_many_arguments)]
fn usb(
    port: &str,
    v: &str,
    p: &str,
    vendor: &str,
    name: &str,
    class: &str,
    speed: f64,
    ver: &str,
    driver: Option<&str>,
) -> UsbDevice {
    UsbDevice {
        port: port.into(),
        vendor_id: v.into(),
        product_id: p.into(),
        vendor: Some(vendor.into()),
        name: Some(name.into()),
        class: Some(class.into()),
        speed_mbps: Some(speed),
        version: Some(ver.into()),
        driver: driver.map(Into::into),
    }
}

/// Typical idle readings for the sample desktop.
pub fn sensors() -> SensorFrame {
    let t = |id: &str,
             device: &str,
             label: &str,
             v: f64,
             max: Option<f64>,
             crit: Option<f64>,
             chip: &str| Sensor {
        id: id.into(),
        device: device.into(),
        label: label.into(),
        kind: SensorKind::Temperature,
        value: v,
        max,
        crit,
        chip: chip.into(),
        labelled: true,
        nominal: None,
        unscaled: false,
    };
    let rail = |id: &str, label: &str, v: f64, nominal: Option<f64>| Sensor {
        id: id.into(),
        device: "Motherboard".into(),
        label: label.into(),
        kind: SensorKind::Voltage,
        value: v,
        chip: "nct6799".into(),
        labelled: true,
        nominal,
        ..Default::default()
    };
    let other = |id: &str,
                 device: &str,
                 label: &str,
                 kind: SensorKind,
                 v: f64,
                 chip: &str,
                 labelled: bool| Sensor {
        id: id.into(),
        device: device.into(),
        label: label.into(),
        kind,
        value: v,
        max: None,
        crit: None,
        chip: chip.into(),
        labelled,
        nominal: None,
        unscaled: false,
    };
    SensorFrame {
        at_ms: 0,
        cpu_usage: Some(3.5),
        cpu_mhz: Some(3120),
        cores: (0..32)
            .map(|c| CoreLive {
                cpu: c,
                mhz: Some(2900 + (c * 37) % 900),
                usage: Some(((c * 7) % 11) as f32),
            })
            .collect(),
        cpu_power_w: Some(38.4),
        memory_used_bytes: Some(6 * GIB),
        sensors: vec![
            t(
                "k10temp/temp1",
                "CPU",
                "CPU (Tctl)",
                46.5,
                None,
                None,
                "k10temp",
            ),
            t(
                "k10temp/temp3",
                "CPU",
                "Core complex 1",
                41.0,
                None,
                None,
                "k10temp",
            ),
            t(
                "k10temp/temp4",
                "CPU",
                "Core complex 2",
                39.75,
                None,
                None,
                "k10temp",
            ),
            t(
                "nct6799/temp1",
                "Motherboard",
                "SYSTIN",
                33.0,
                None,
                None,
                "nct6799",
            ),
            t(
                "nct6799/temp2",
                "Motherboard",
                "CPUTIN",
                38.5,
                None,
                None,
                "nct6799",
            ),
            other(
                "nct6799/fan1",
                "Motherboard",
                "CPU_FAN",
                SensorKind::Fan,
                1180.0,
                "nct6799",
                true,
            ),
            other(
                "nct6799/fan2",
                "Motherboard",
                "Fan 2",
                SensorKind::Fan,
                860.0,
                "nct6799",
                false,
            ),
            other(
                "nct6799/fan4",
                "Motherboard",
                "Fan 4",
                SensorKind::Fan,
                0.0,
                "nct6799",
                false,
            ),
            // A recognized board: rails named and scaled (see voltages.rs).
            rail("nct6799/in0", "CPU core", 1.02, None),
            rail("nct6799/in4", "+12V", 12.096, Some(12.0)),
            rail("nct6799/in1", "+5V", 5.04, Some(5.0)),
            rail("nct6799/in3", "+3.3V", 3.344, Some(3.3)),
            rail("nct6799/in7", "+3.3V standby", 3.36, Some(3.3)),
            rail("nct6799/in9", "DRAM", 1.352, None),
            rail("nct6799/in8", crate::voltages::CMOS_BATTERY, 3.12, None),
            t(
                "nvme/temp1",
                "NVMe: Samsung SSD 990 PRO 2TB",
                "Drive",
                41.85,
                Some(81.85),
                Some(84.85),
                "nvme",
            ),
            t(
                "drivetemp/temp1",
                "Drive: WDC WD40EZAZ-00SF3B0",
                "Drive",
                36.0,
                Some(60.0),
                None,
                "drivetemp",
            ),
            t(
                "spd5118-1-0051/temp1",
                "Memory module (1-0051)",
                "Module",
                38.25,
                Some(55.0),
                Some(85.0),
                "spd5118",
            ),
            t(
                "spd5118-1-0053/temp1",
                "Memory module (1-0053)",
                "Module",
                37.5,
                Some(55.0),
                Some(85.0),
                "spd5118",
            ),
            t(
                "nvidia0/temp",
                "GPU: NVIDIA GeForce RTX 4070 Ti",
                "GPU",
                37.0,
                None,
                None,
                "nvidia",
            ),
            other(
                "nvidia0/fan",
                "GPU: NVIDIA GeForce RTX 4070 Ti",
                "Fan speed",
                SensorKind::Percent,
                0.0,
                "nvidia",
                true,
            ),
            other(
                "nvidia0/power",
                "GPU: NVIDIA GeForce RTX 4070 Ti",
                "Power",
                SensorKind::Power,
                14.2,
                "nvidia",
                true,
            ),
            other(
                "nvidia0/clock_gr",
                "GPU: NVIDIA GeForce RTX 4070 Ti",
                "Graphics clock",
                SensorKind::Clock,
                210.0,
                "nvidia",
                true,
            ),
            other(
                "nvidia0/load",
                "GPU: NVIDIA GeForce RTX 4070 Ti",
                "Load",
                SensorKind::Percent,
                2.0,
                "nvidia",
                true,
            ),
        ],
    }
}

/// Sample readings that drift a little each call, so graphs move during UI
/// work off the image. Deterministic (no RNG dependency): derived from time.
pub fn sensors_at(at_ms: u64) -> SensorFrame {
    let mut f = sensors();
    f.at_ms = at_ms;
    let t = at_ms as f64 / 1000.0;
    let wobble = |i: usize, amp: f64| {
        ((t * 0.7 + i as f64 * 1.3).sin() + (t * 0.23 + i as f64).cos() * 0.5) * amp
    };
    for (i, s) in f.sensors.iter_mut().enumerate() {
        let amp = match s.kind {
            SensorKind::Temperature => 1.5,
            SensorKind::Fan if s.value > 0.0 => 25.0,
            SensorKind::Power => 2.0,
            SensorKind::Voltage => 0.004,
            _ => 0.0,
        };
        s.value = ((s.value + wobble(i, amp)) * 100.0).round() / 100.0;
    }
    f.cpu_usage = Some((3.5 + wobble(99, 2.0)).max(0.5) as f32);
    f.cpu_power_w = Some((38.4 + wobble(98, 3.0)) as f32);
    f
}

// --- Sample benchmark history ---------------------------------------------------

/// Saved benchmark runs for the sample: two on the sample desktop (so "last
/// run" and trends show) and two other PCs for the ranked table. The numbers
/// are illustrative, in the range such machines measure.
pub fn bench_runs() -> Vec<crate::bench::model::BenchRun> {
    use crate::bench::model::*;
    // (id, group, name, unit, higher is better)
    #[rustfmt::skip]
    const TESTS: [(&str, BenchGroup, &str, &str, bool); 28] = [
        ("memory.read", BenchGroup::Memory, "Read", "GB/s", true),
        ("memory.write", BenchGroup::Memory, "Write", "GB/s", true),
        ("memory.copy", BenchGroup::Memory, "Copy", "GB/s", true),
        ("memory.latency", BenchGroup::Memory, "Latency", "ns", false),
        ("cache.l1.read", BenchGroup::Cache, "L1 read", "GB/s", true),
        ("cache.l1.write", BenchGroup::Cache, "L1 write", "GB/s", true),
        ("cache.l1.copy", BenchGroup::Cache, "L1 copy", "GB/s", true),
        ("cache.l1.latency", BenchGroup::Cache, "L1 latency", "ns", false),
        ("cache.l2.read", BenchGroup::Cache, "L2 read", "GB/s", true),
        ("cache.l2.write", BenchGroup::Cache, "L2 write", "GB/s", true),
        ("cache.l2.copy", BenchGroup::Cache, "L2 copy", "GB/s", true),
        ("cache.l2.latency", BenchGroup::Cache, "L2 latency", "ns", false),
        ("cache.l3.read", BenchGroup::Cache, "L3 read", "GB/s", true),
        ("cache.l3.write", BenchGroup::Cache, "L3 write", "GB/s", true),
        ("cache.l3.copy", BenchGroup::Cache, "L3 copy", "GB/s", true),
        ("cache.l3.latency", BenchGroup::Cache, "L3 latency", "ns", false),
        ("cpu.queens.one", BenchGroup::Cpu, "Integer (Queens) (one core)", "M positions/s", true),
        ("cpu.queens.all", BenchGroup::Cpu, "Integer (Queens) (all cores)", "M positions/s", true),
        ("cpu.fp32.one", BenchGroup::Cpu, "Floating point, single precision (one core)", "GFLOPS", true),
        ("cpu.fp32.all", BenchGroup::Cpu, "Floating point, single precision (all cores)", "GFLOPS", true),
        ("cpu.fp64.one", BenchGroup::Cpu, "Floating point, double precision (one core)", "GFLOPS", true),
        ("cpu.fp64.all", BenchGroup::Cpu, "Floating point, double precision (all cores)", "GFLOPS", true),
        ("cpu.aes.one", BenchGroup::Cpu, "AES-256 encryption (one core)", "GB/s", true),
        ("cpu.aes.all", BenchGroup::Cpu, "AES-256 encryption (all cores)", "GB/s", true),
        ("cpu.sha256.one", BenchGroup::Cpu, "SHA-256 hashing (one core)", "GB/s", true),
        ("cpu.sha256.all", BenchGroup::Cpu, "SHA-256 hashing (all cores)", "GB/s", true),
        ("cpu.deflate.one", BenchGroup::Cpu, "Compression (one core)", "MB/s", true),
        ("cpu.deflate.all", BenchGroup::Cpu, "Compression (all cores)", "MB/s", true),
    ];
    #[rustfmt::skip]
    const SAMPLE_PC: [f64; 28] = [61.2, 68.4, 58.9, 84.1, 9850.0, 5120.0, 9640.0, 0.8, 3980.0, 2410.0, 3610.0, 2.6,
        2210.0, 1460.0, 1890.0, 10.4, 312.0, 6890.0, 118.0, 2730.0, 59.0, 1360.0, 13.8, 196.0, 2.9, 62.1, 74.0, 1580.0];
    #[rustfmt::skip]
    const OFFICE_PC: [f64; 28] = [38.4, 35.1, 33.9, 71.6, 2860.0, 1420.0, 2790.0, 1.0, 1160.0, 800.0, 1050.0, 3.0,
        560.0, 410.0, 520.0, 13.1, 228.0, 2420.0, 64.0, 640.0, 32.0, 318.0, 9.7, 71.0, 1.4, 14.2, 51.0, 520.0];
    #[rustfmt::skip]
    const LAPTOP: [f64; 28] = [55.8, 44.2, 49.5, 112.3, 3190.0, 1600.0, 3120.0, 0.9, 1270.0, 790.0, 1150.0, 2.9,
        720.0, 520.0, 650.0, 12.0, 255.0, 2660.0, 88.0, 820.0, 44.0, 405.0, 11.6, 88.0, 2.4, 27.3, 58.0, 590.0];

    let make = |at: &str,
                machine: BenchMachine,
                values: &[f64; 28],
                scale: f64,
                theory: Option<(f64, &str)>| BenchRun {
        schema_version: BENCH_SCHEMA_VERSION,
        started_at: at.into(),
        duration_ms: 131_000,
        app_version: env!("CARGO_PKG_VERSION").into(),
        machine,
        conditions: BenchConditions {
            performance_mode: true,
            max_cpu_temp_c: Some(88.4),
            ..Default::default()
        },
        results: TESTS
            .iter()
            .zip(values)
            .map(|(&(id, group, name, unit, hib), &v)| {
                let t = theory.filter(|_| id.starts_with("memory.") && hib);
                BenchResult {
                    id: id.into(),
                    group,
                    name: name.into(),
                    unit: unit.into(),
                    value: (v * if hib { scale } else { 2.0 - scale } * 100.0).round() / 100.0,
                    higher_is_better: hib,
                    theoretical: t.map(|(g, _)| g),
                    theoretical_note: t.map(|(_, n)| n.to_string()),
                    subject: None,
                    spread_pct: Some(1.2),
                }
            })
            .collect(),
        skipped: Vec::new(),
    };
    let sample_pc = BenchMachine {
        key: crate::bench::machine_key(
            "3f1c9a2e-5b7d-4e21-9a0c-6d2b8f4e1a77",
            "AMD Ryzen 9 7950X 16-Core Processor",
        ),
        label: "ASUS ROG STRIX X670E-E GAMING WIFI".into(),
        cpu: Some("AMD Ryzen 9 7950X 16-Core Processor".into()),
        memory: Some("2 × 32 GB DDR5-4800, dual-channel".into()),
        gpu: Some("NVIDIA GeForce RTX 4070".into()),
    };
    let ddr5 = Some((
        76.8,
        "dual-channel memory at 4800 MT/s × 8 bytes = 76.8 GB/s",
    ));
    // The sample desktop's drives: NVMe, a hard disk and the Fathom stick.
    // (device, subject, test, name, MB/s, link limit and note)
    type DriveRow = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        f64,
        Option<(f64, &'static str)>,
    );
    let drives = |scale: f64| -> Vec<BenchResult> {
        #[rustfmt::skip]
        let rows: [DriveRow; 10] = [
            ("nvme0n1", "Samsung SSD 990 PRO 2TB (nvme0n1)", "seq", "Sequential read", 7050.0, Some((7877.0, "PCIe 4.0 ×4 connection: up to 7877 MB/s"))),
            ("nvme0n1", "Samsung SSD 990 PRO 2TB (nvme0n1)", "rand32", "Random 4K read, 32 at once", 1850.0, None),
            ("nvme0n1", "Samsung SSD 990 PRO 2TB (nvme0n1)", "rand1", "Random 4K read, one at a time", 78.4, None),
            ("sda", "WDC WD40EZAZ-00SF3B0 (sda)", "seq", "Sequential read", 182.0, None),
            ("sda", "WDC WD40EZAZ-00SF3B0 (sda)", "rand32", "Random 4K read, 32 at once", 1.9, None),
            ("sda", "WDC WD40EZAZ-00SF3B0 (sda)", "rand1", "Random 4K read, one at a time", 0.62, None),
            ("sdb", "SanDisk Ultra Fit (sdb)", "seq", "Sequential read", 128.0, None),
            ("sdb", "SanDisk Ultra Fit (sdb)", "rand32", "Random 4K read, 32 at once", 28.1, None),
            ("sdb", "SanDisk Ultra Fit (sdb)", "rand1", "Random 4K read, one at a time", 9.4, None),
            ("sdb", "SanDisk Ultra Fit (sdb)", "write", "Write (FATHOM-DATA)", 71.0, None),
        ];
        rows.iter()
            .map(|&(dev, subject, test, name, v, t)| BenchResult {
                id: format!("drive.{dev}.{test}"),
                group: BenchGroup::Drive,
                name: name.into(),
                unit: "MB/s".into(),
                value: (v * scale * 100.0).round() / 100.0,
                higher_is_better: true,
                theoretical: t.map(|x| x.0),
                theoretical_note: t.map(|x| x.1.to_string()),
                subject: Some(subject.into()),
                spread_pct: None,
            })
            .collect()
    };
    // The sample desktop's graphics card (Vulkan compute).
    let gpu = |scale: f64| -> Vec<BenchResult> {
        [
            ("fp32", "Compute, single precision", "GFLOPS", 24_600.0),
            ("fp64", "Compute, double precision", "GFLOPS", 402.0),
            ("mem", "Video memory copy", "GB/s", 431.0),
        ]
        .iter()
        .map(|&(k, name, unit, v)| BenchResult {
            id: format!("gpu.nvidia-geforce-rtx-4070.{k}"),
            group: BenchGroup::Gpu,
            name: name.into(),
            unit: unit.into(),
            value: (v * scale * 100.0).round() / 100.0,
            higher_is_better: true,
            theoretical: None,
            theoretical_note: None,
            subject: Some("NVIDIA GeForce RTX 4070".into()),
            spread_pct: None,
        })
        .collect()
    };
    let with_drives = |mut run: BenchRun, scale: f64| {
        run.results.extend(drives(scale));
        run.results.extend(gpu(scale));
        run
    };
    vec![
        with_drives(
            make(
                "2026-11-20T15:42:10Z",
                sample_pc.clone(),
                &SAMPLE_PC,
                1.0,
                ddr5,
            ),
            1.0,
        ),
        with_drives(
            make("2026-11-12T19:03:55Z", sample_pc, &SAMPLE_PC, 0.985, ddr5),
            0.99,
        ),
        make(
            "2026-11-08T14:20:31Z",
            BenchMachine {
                key: "office-pc-sample".into(),
                label: "Dell OptiPlex 7090".into(),
                cpu: Some("Intel(R) Core(TM) i7-10700 CPU @ 2.90GHz".into()),
                memory: Some("2 × 8 GB DDR4-2933, dual-channel".into()),
                gpu: Some("Intel UHD Graphics 630".into()),
            },
            &OFFICE_PC,
            1.0,
            Some((
                46.9,
                "dual-channel memory at 2933 MT/s × 8 bytes = 46.9 GB/s",
            )),
        ),
        make(
            "2026-10-30T17:11:02Z",
            BenchMachine {
                key: "laptop-sample".into(),
                label: "Lenovo ThinkPad T14 Gen 3".into(),
                cpu: Some("AMD Ryzen 7 PRO 6850U with Radeon Graphics".into()),
                memory: Some("32 GB LPDDR5-6400".into()),
                gpu: Some("AMD Radeon 680M".into()),
            },
            &LAPTOP,
            1.0,
            None,
        ),
    ]
}

/// A finished 15-minute stability run on the sample desktop (illustrative):
/// temperatures climb and level off, nothing fails.
pub fn stress_run() -> crate::stress::model::StressRun {
    use crate::stress::model::*;
    let samples: Vec<StressSample> = (0..=180)
        .map(|i| {
            let t = i as f64 * 5.0;
            let warm = 1.0 - (-t / 140.0).exp(); // heats up, then levels off
            let wobble = ((i as f32 * 0.7).sin() + (i as f32 * 0.23).sin()) * 0.6; // smooth sensor noise
            StressSample {
                t_s: t,
                cpu_temp_c: Some(42.0 + 41.0 * warm as f32 + wobble),
                gpu_temp_c: Some(38.0 + 33.0 * warm as f32 + wobble * 0.6),
                cpu_mhz: Some(5050 - (220.0 * warm) as u32),
                cpu_power_w: Some(70.0 + 152.0 * warm as f32),
                cpu_usage: Some(99.6),
            }
        })
        .collect();
    let part = |part, rounds, detail: &str, note: &str| PartStatus {
        part,
        active: true,
        rounds,
        detail: detail.into(),
        note: Some(note.into()),
    };
    StressRun {
        schema_version: STRESS_SCHEMA_VERSION,
        started_at: "2026-11-21T16:05:00Z".into(),
        planned_s: Some(900),
        elapsed_s: 900.4,
        outcome: StressOutcome::Passed,
        parts: vec![
            part(
                StressPart::Cpu,
                2_481_220,
                "2,481,220 rounds checked",
                "32 threads, all cores",
            ),
            part(
                StressPart::Memory,
                3_904,
                "1352.6 GB written and verified",
                "39.2 GB of memory, 8 threads",
            ),
            part(
                StressPart::Gpu,
                4_390,
                "4,390 rounds checked",
                "NVIDIA GeForce RTX 4070",
            ),
            part(
                StressPart::Drives,
                96,
                "312.4 GB read",
                "3 drives, read only",
            ),
        ],
        errors: Vec::new(),
        warnings: Vec::new(),
        max_cpu_temp_c: Some(85.4),
        max_gpu_temp_c: Some(72.2),
        cpu_limit_c: crate::stress::CPU_LIMIT_C,
        gpu_limit_c: crate::stress::GPU_LIMIT_C,
        throttled: false,
        machine: bench_runs()[0].machine.clone(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        samples,
    }
}
