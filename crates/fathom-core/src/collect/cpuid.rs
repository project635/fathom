//! Processor identity and feature flags straight from CPUID, for systems
//! without /proc/cpuinfo (Fathom for Windows). Flags use the Linux names so
//! `cpu::features` and `cpu::x86_64_level` work unchanged.

use std::collections::BTreeSet;

/// What CPUID says about the processor.
#[derive(Debug, Clone, Default)]
pub struct CpuId {
    /// "GenuineIntel", "AuthenticAMD"…
    pub vendor_id: String,
    /// Brand string, trimmed ("AMD Ryzen 9 7950X 16-Core Processor").
    pub brand: Option<String>,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    /// Linux flag names that are set.
    pub flags: BTreeSet<String>,
}

/// Flags this module can read; others in the feature table are left out on
/// Windows rather than shown as missing (they need MSRs or the kernel).
pub const KNOWN: &[&str] = &[
    "fpu", "cx8", "cmov", "mmx", "fxsr", "sse", "sse2", "pni", "pclmulqdq", "ssse3", "fma", "cx16", "sse4_1", "sse4_2",
    "movbe", "popcnt", "aes", "xsave", "avx", "f16c", "rdrand", "bmi1", "avx2", "smep", "bmi2", "avx512f", "avx512dq",
    "rdseed", "smap", "avx512cd", "sha_ni", "avx512bw", "avx512vl", "umip", "gfni", "vaes", "vpclmulqdq", "avx512_vnni",
    "ibt", "amx_tile", "avx_vnni", "avx512_bf16", "lahf_lm", "svm", "abm", "sse4a", "nx", "lm", "nonstop_tsc", "hwp",
    "vmx",
];

#[cfg(target_arch = "x86_64")]
pub fn read() -> CpuId {
    use std::arch::x86_64::{__cpuid, __cpuid_count};
    // CPUID exists on every x86_64 processor and has no side effects (the
    // intrinsics are safe functions in current Rust).
    let leaf = |l: u32, s: u32| __cpuid_count(l, s);
    let max = __cpuid(0);
    let mut vendor = Vec::with_capacity(12);
    for r in [max.ebx, max.edx, max.ecx] {
        vendor.extend_from_slice(&r.to_le_bytes());
    }
    let ext_max = __cpuid(0x8000_0000).eax;

    let mut flags = BTreeSet::new();
    let mut set = |reg: u32, bits: &[(u32, &str)]| {
        for &(bit, name) in bits {
            if reg & (1 << bit) != 0 {
                flags.insert(name.to_string());
            }
        }
    };
    let l1 = leaf(1, 0);
    set(l1.edx, &[(0, "fpu"), (8, "cx8"), (15, "cmov"), (23, "mmx"), (24, "fxsr"), (25, "sse"), (26, "sse2")]);
    set(
        l1.ecx,
        &[
            (0, "pni"), (1, "pclmulqdq"), (5, "vmx"), (9, "ssse3"), (12, "fma"), (13, "cx16"), (19, "sse4_1"),
            (20, "sse4_2"), (22, "movbe"), (23, "popcnt"), (25, "aes"), (26, "xsave"), (28, "avx"), (29, "f16c"),
            (30, "rdrand"),
        ],
    );
    if max.eax >= 6 {
        set(leaf(6, 0).eax, &[(7, "hwp")]);
    }
    if max.eax >= 7 {
        let l7 = leaf(7, 0);
        set(
            l7.ebx,
            &[
                (3, "bmi1"), (5, "avx2"), (7, "smep"), (8, "bmi2"), (16, "avx512f"), (17, "avx512dq"), (18, "rdseed"),
                (20, "smap"), (28, "avx512cd"), (29, "sha_ni"), (30, "avx512bw"), (31, "avx512vl"),
            ],
        );
        set(l7.ecx, &[(2, "umip"), (8, "gfni"), (9, "vaes"), (10, "vpclmulqdq"), (11, "avx512_vnni")]);
        set(l7.edx, &[(20, "ibt"), (24, "amx_tile")]);
        if l7.eax >= 1 {
            set(leaf(7, 1).eax, &[(4, "avx_vnni"), (5, "avx512_bf16")]);
        }
    }
    if ext_max >= 0x8000_0001 {
        let e1 = leaf(0x8000_0001, 0);
        set(e1.ecx, &[(0, "lahf_lm"), (2, "svm"), (5, "abm"), (6, "sse4a")]);
        set(e1.edx, &[(20, "nx"), (29, "lm")]);
    }
    if ext_max >= 0x8000_0007 {
        set(leaf(0x8000_0007, 0).edx, &[(8, "nonstop_tsc")]);
    }

    let brand = (ext_max >= 0x8000_0004).then(|| {
        let mut b = Vec::with_capacity(48);
        for l in 0x8000_0002..=0x8000_0004u32 {
            let r = leaf(l, 0);
            for x in [r.eax, r.ebx, r.ecx, r.edx] {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        String::from_utf8_lossy(&b).trim_matches(char::from(0)).split_whitespace().collect::<Vec<_>>().join(" ")
    });

    // Family/model as Linux prints them (extended fields folded in).
    let base_family = (l1.eax >> 8) & 0xf;
    let family = if base_family == 0xf { base_family + ((l1.eax >> 20) & 0xff) } else { base_family };
    let mut model = (l1.eax >> 4) & 0xf;
    if base_family == 0x6 || base_family == 0xf {
        model |= ((l1.eax >> 16) & 0xf) << 4;
    }
    CpuId {
        vendor_id: String::from_utf8_lossy(&vendor).into_owned(),
        brand: brand.filter(|b| !b.is_empty()),
        family,
        model,
        stepping: l1.eax & 0xf,
        flags,
    }
}

#[cfg(not(target_arch = "x86_64"))]
pub fn read() -> CpuId {
    CpuId::default()
}

#[cfg(all(test, target_arch = "x86_64", target_os = "linux"))]
mod tests {
    use super::*;

    /// CPUID must agree with the kernel's view of this machine for every flag
    /// both can see (the kernel may hide a few it disabled, never add any).
    #[test]
    fn matches_proc_cpuinfo() {
        let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else { return };
        let first = text.split("\n\n").next().unwrap_or_default();
        let field = |k: &str| {
            first.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string())
        };
        let kernel: BTreeSet<String> = field("flags").unwrap_or_default().split_whitespace().map(String::from).collect();
        let c = read();
        // hwp is reported via its own leaf but the kernel lists it only when the driver uses it.
        for f in KNOWN.iter().filter(|f| !["hwp", "vmx", "svm", "nonstop_tsc", "ibt", "umip"].contains(f)) {
            if kernel.contains(*f) {
                assert!(c.flags.contains(*f), "kernel has {f}, CPUID does not");
            }
        }
        assert_eq!(field("vendor_id").as_deref(), Some(c.vendor_id.as_str()));
        assert_eq!(field("cpu family").and_then(|v| v.parse().ok()), Some(c.family));
        assert_eq!(field("model").and_then(|v| v.parse().ok()), Some(c.model));
        assert_eq!(field("model name").map(|m| m.split_whitespace().collect::<Vec<_>>().join(" ")), c.brand);
    }
}
