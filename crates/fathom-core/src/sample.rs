//! A fixed sample machine for UI development off the Fathom image.
//!
//! It is always tagged `DataSource::Sample`, and the UI shows a banner, so it
//! can never be mistaken for a real reading.

use std::collections::BTreeSet;

use crate::collect::cpu::{features, x86_64_level};
use crate::model::*;

pub fn snapshot() -> Snapshot {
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
                    part("nvme0n1p1", 100 * MIB, Some("vfat"), None, Some("EFI system partition")),
                    part("nvme0n1p2", 16 * MIB, None, None, Some("Microsoft reserved partition")),
                    part("nvme0n1p3", 1_999_000 * MIB, Some("ntfs"), Some("Windows"), Some("Basic data partition")),
                    part("nvme0n1p4", 750 * MIB, Some("ntfs"), None, Some("Windows recovery")),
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
                partitions: vec![part("sda1", 3_815_447 * MIB, Some("ntfs"), Some("Storage"), Some("Basic data partition"))],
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
                    part("sdb1", 650 * MIB, Some("vfat"), Some("FATHOM"), Some("FATHOM")),
                    part("sdb2", 29_880 * MIB, Some("exfat"), Some("FATHOM-DATA"), Some("FATHOM-DATA")),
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
            pci("0000:00:00.0", "1022", "14d8", "Advanced Micro Devices, Inc. [AMD]", "Raphael/Granite Ridge Root Complex", "Host bridge", "0x060000", None, None),
            pci("0000:01:00.0", "10de", "2782", "NVIDIA Corporation", "AD104 [GeForce RTX 4070 Ti]", "VGA compatible controller", "0x030000", Some("nouveau"), Some(link(4, 16, 4, 16))),
            pci("0000:01:00.1", "10de", "22bc", "NVIDIA Corporation", "AD104 High Definition Audio Controller", "Audio device", "0x040300", Some("snd_hda_intel"), Some(link(4, 16, 4, 16))),
            pci("0000:04:00.0", "144d", "a80c", "Samsung Electronics Co Ltd", "NVMe SSD Controller S4LV008[Pascal]", "NVM Express", "0x010802", Some("nvme"), Some(link(4, 4, 4, 4))),
            pci("0000:09:00.0", "14c3", "0616", "MEDIATEK Corp.", "MT7922 802.11ax PCI Express Wireless Network Adapter", "Network controller", "0x028000", Some("mt7921e"), Some(link(2, 1, 2, 1))),
            pci("0000:0a:00.0", "8086", "15f3", "Intel Corporation", "Ethernet Controller I225-V", "Ethernet controller", "0x020000", Some("igc"), Some(link(2, 1, 2, 1))),
            pci("0000:13:00.0", "1002", "164e", "Advanced Micro Devices, Inc. [AMD/ATI]", "Raphael", "VGA compatible controller", "0x030000", Some("amdgpu"), Some(link(4, 16, 4, 16))),
            pci("0000:13:00.3", "1022", "15b6", "Advanced Micro Devices, Inc. [AMD]", "Raphael/Granite Ridge USB 3.1 xHCI", "USB controller", "0x0c0330", Some("xhci_hcd"), Some(link(4, 16, 4, 16))),
        ],
        usb: vec![
            usb("1-2", "046d", "c52b", "Logitech, Inc.", "Unifying Receiver", "Human interface (keyboard, mouse…)", 12.0, "2.00", Some("usbhid")),
            usb("1-5", "0b05", "19af", "ASUSTek Computer, Inc.", "AURA LED Controller", "Human interface (keyboard, mouse…)", 12.0, "2.00", Some("usbhid")),
            usb("2-1", "0781", "5583", "SanDisk Corp.", "Ultra Fit", "Mass storage", 5000.0, "3.20", Some("usb-storage")),
        ],
        power: PowerInfo { batteries: vec![], ac_online: None },
        privileged: true,
        notes: vec![Note {
            area: "sample".into(),
            message: "Sample data: not read from this computer.".into(),
        }],
    }
}

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

fn link(gen: u8, width: u8, max_gen: u8, max_width: u8) -> PciLink {
    PciLink { gen: Some(gen), width: Some(width), max_gen: Some(max_gen), max_width: Some(max_width) }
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

fn part(name: &str, size: u64, fs: Option<&str>, label: Option<&str>, kind: Option<&str>) -> PartitionInfo {
    PartitionInfo {
        name: name.into(),
        size_bytes: size,
        filesystem: fs.map(Into::into),
        label: label.map(Into::into),
        kind: kind.map(Into::into),
    }
}

#[allow(clippy::too_many_arguments)]
fn pci(addr: &str, v: &str, d: &str, vendor: &str, name: &str, class: &str, code: &str, driver: Option<&str>, link: Option<PciLink>) -> PciDevice {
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
fn usb(port: &str, v: &str, p: &str, vendor: &str, name: &str, class: &str, speed: f64, ver: &str, driver: Option<&str>) -> UsbDevice {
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
