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
            total_bytes: Some(64 * 1024 * 1024 * 1024 - 1_400 * 1024 * 1024),
            available_bytes: Some(58 * 1024 * 1024 * 1024),
            swap_total_bytes: Some(0),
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
        notes: vec![Note {
            area: "sample".into(),
            message: "Sample data: not read from this computer.".into(),
        }],
    }
}
