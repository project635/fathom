//! Processor identity, topology, clocks, caches and instruction-set support.
//!
//! Sources: `/proc/cpuinfo` (identity, flags) and `/sys/devices/system/cpu`
//! (topology, cpufreq, cache). Using the kernel's view rather than raw CPUID
//! keeps this testable and reflects what the OS actually enabled (e.g.
//! AVX-512 hidden by firmware shows as absent). Raw CPUID leaves join the
//! Pro view in Phase 1.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{CacheInfo, CpuInfo, FeatureFlag, FeatureGroup, HybridInfo, Note};
use crate::root::{parse_cpu_list, Root};

const CPU_SYS: &str = "/sys/devices/system/cpu";

pub fn collect(root: &Root, notes: &mut Vec<Note>) -> CpuInfo {
    let mut info = CpuInfo::default();

    // --- Identity and flags from /proc/cpuinfo -------------------------------
    let blocks = match root.read("/proc/cpuinfo") {
        Ok(text) => parse_cpuinfo(&text),
        Err(e) => {
            notes.push(note(format!("/proc/cpuinfo unreadable: {e}")));
            Vec::new()
        }
    };
    let flags: BTreeSet<String> = blocks
        .first()
        .and_then(|b| b.get("flags"))
        .map(|f| f.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();

    if let Some(first) = blocks.first() {
        info.vendor = first.get("vendor_id").map(|v| vendor_name(v).to_string());
        info.brand = first.get("model name").map(|s| collapse_spaces(s));
        info.family = first.get("cpu family").and_then(|v| v.parse().ok());
        info.model = first.get("model").and_then(|v| v.parse().ok());
        info.stepping = first.get("stepping").and_then(|v| v.parse().ok());
        info.microcode = first.get("microcode").cloned();
    }

    // --- Topology ------------------------------------------------------------
    let cpus = online_cpus(root, blocks.len());
    info.logical_cpus = cpus.len() as u32;

    let mut packages = BTreeSet::new();
    let mut cores = BTreeSet::new();
    for &cpu in &cpus {
        let topo = format!("{CPU_SYS}/cpu{cpu}/topology");
        if let Some(p) = root.value(&format!("{topo}/physical_package_id")) {
            packages.insert(p);
        }
        if let Some(sib) = sibling_list(root, cpu) {
            cores.insert(sib);
        }
    }
    info.packages = packages.len().max(1) as u32;
    info.physical_cores = if cores.is_empty() {
        // No sysfs topology (rare): fall back to cpuinfo's "cpu cores".
        blocks
            .first()
            .and_then(|b| b.get("cpu cores"))
            .and_then(|v| v.parse::<u32>().ok())
            .map(|c| c * info.packages)
            .unwrap_or(info.logical_cpus)
    } else {
        cores.len() as u32
    };
    info.hybrid = hybrid(root);

    // --- Clocks (cpufreq reports kHz) ---------------------------------------
    let khz = |file: &str| -> Vec<u64> {
        cpus.iter()
            .filter_map(|c| root.u64(&format!("{CPU_SYS}/cpu{c}/cpufreq/{file}")))
            .collect()
    };
    info.max_mhz = khz("cpuinfo_max_freq")
        .into_iter()
        .max()
        .map(|k| (k / 1000) as u32);
    info.min_mhz = khz("cpuinfo_min_freq")
        .into_iter()
        .min()
        .map(|k| (k / 1000) as u32);
    // intel_pstate exposes the rated base clock; other drivers do not.
    info.base_mhz = root
        .u64(&format!("{CPU_SYS}/cpu0/cpufreq/base_frequency"))
        .map(|k| (k / 1000) as u32);
    if info.max_mhz.is_none() {
        notes.push(note("cpufreq not available; clock ranges unknown".into()));
    }

    // --- Caches, features ----------------------------------------------------
    info.caches = caches(root, &cpus);
    info.features = features(&flags, info.vendor.as_deref());
    info.x86_64_level = x86_64_level(&flags);
    info
}

fn note(message: String) -> Note {
    Note {
        area: "cpu".into(),
        message,
    }
}

/// Split cpuinfo into one key/value map per logical processor.
fn parse_cpuinfo(text: &str) -> Vec<BTreeMap<String, String>> {
    text.split("\n\n")
        .filter(|b| !b.trim().is_empty())
        .map(|block| {
            block
                .lines()
                .filter_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    Some((k.trim().to_string(), v.trim().to_string()))
                })
                .collect()
        })
        .collect()
}

fn online_cpus(root: &Root, cpuinfo_count: usize) -> Vec<u32> {
    let listed = root
        .read(&format!("{CPU_SYS}/online"))
        .map(|s| parse_cpu_list(&s))
        .unwrap_or_default();
    if listed.is_empty() {
        (0..cpuinfo_count as u32).collect()
    } else {
        listed
    }
}

/// The set of logical CPUs sharing a physical core, as a canonical string.
fn sibling_list(root: &Root, cpu: u32) -> Option<String> {
    let topo = format!("{CPU_SYS}/cpu{cpu}/topology");
    root.read(&format!("{topo}/core_cpus_list"))
        .or_else(|_| root.read(&format!("{topo}/thread_siblings_list")))
        .ok()
        .map(|s| s.trim().to_string())
}

/// Intel hybrid parts register two PMUs: `cpu_core` (P) and `cpu_atom` (E).
fn hybrid(root: &Root) -> Option<HybridInfo> {
    let p = parse_cpu_list(&root.read("/sys/devices/cpu_core/cpus").ok()?);
    let e = parse_cpu_list(&root.read("/sys/devices/cpu_atom/cpus").ok()?);
    if p.is_empty() || e.is_empty() {
        return None;
    }
    let count_cores = |cpus: &[u32]| -> u32 {
        let set: BTreeSet<String> = cpus.iter().filter_map(|&c| sibling_list(root, c)).collect();
        if set.is_empty() {
            cpus.len() as u32
        } else {
            set.len() as u32
        }
    };
    Some(HybridInfo {
        performance_cores: count_cores(&p),
        efficiency_cores: count_cores(&e),
        performance_threads: p.len() as u32,
        efficiency_threads: e.len() as u32,
    })
}

/// Group every CPU's cache leaves by geometry and count unique instances.
fn caches(root: &Root, cpus: &[u32]) -> Vec<CacheInfo> {
    // key: (level, kind, size, ways, line) -> set of shared_cpu_list strings
    type Key = (u8, String, u32, Option<u32>, Option<u32>);
    let mut groups: BTreeMap<Key, BTreeSet<String>> = BTreeMap::new();

    for &cpu in cpus {
        let base = format!("{CPU_SYS}/cpu{cpu}/cache");
        for idx in root
            .list(&base)
            .into_iter()
            .filter(|n| n.starts_with("index"))
        {
            let d = format!("{base}/{idx}");
            let (Some(level), Some(kind), Some(size)) = (
                root.u64(&format!("{d}/level")),
                root.value(&format!("{d}/type")),
                root.value(&format!("{d}/size"))
                    .and_then(|s| parse_size_kib(&s)),
            ) else {
                continue;
            };
            let key = (
                level as u8,
                kind.to_ascii_lowercase(),
                size,
                root.u64(&format!("{d}/ways_of_associativity"))
                    .map(|v| v as u32),
                root.u64(&format!("{d}/coherency_line_size"))
                    .map(|v| v as u32),
            );
            let shared = root
                .value(&format!("{d}/shared_cpu_list"))
                .unwrap_or_else(|| cpu.to_string());
            groups.entry(key).or_default().insert(shared);
        }
    }

    let mut out: Vec<CacheInfo> = groups
        .into_iter()
        .map(
            |((level, kind, size_kib, ways, line_bytes), shared)| CacheInfo {
                level,
                kind,
                size_kib,
                ways,
                line_bytes,
                instances: shared.len() as u32,
                shared_by: shared
                    .iter()
                    .next()
                    .map(|s| parse_cpu_list(s).len() as u32)
                    .unwrap_or(1),
            },
        )
        .collect();
    // L1d, L1i, L2, L3 … with larger caches first within a level.
    out.sort_by(|a, b| {
        (a.level, kind_rank(&a.kind), std::cmp::Reverse(a.size_kib)).cmp(&(
            b.level,
            kind_rank(&b.kind),
            std::cmp::Reverse(b.size_kib),
        ))
    });
    out
}

fn kind_rank(kind: &str) -> u8 {
    match kind {
        "data" => 0,
        "instruction" => 1,
        _ => 2,
    }
}

/// sysfs cache sizes look like `32K` or `1024K` (occasionally `16M`).
fn parse_size_kib(s: &str) -> Option<u32> {
    let s = s.trim();
    let (num, mult) = match s.chars().last()? {
        'K' | 'k' => (&s[..s.len() - 1], 1),
        'M' | 'm' => (&s[..s.len() - 1], 1024),
        _ => (s, 1),
    };
    num.parse::<u32>().ok().map(|n| n * mult)
}

/// (display name, kernel flag, group, vendor it applies to — None = both)
const FEATURES: &[(&str, &str, FeatureGroup, Option<&str>)] = &[
    ("SSE", "sse", FeatureGroup::Simd, None),
    ("SSE2", "sse2", FeatureGroup::Simd, None),
    ("SSE3", "pni", FeatureGroup::Simd, None),
    ("SSSE3", "ssse3", FeatureGroup::Simd, None),
    ("SSE4.1", "sse4_1", FeatureGroup::Simd, None),
    ("SSE4.2", "sse4_2", FeatureGroup::Simd, None),
    ("SSE4a", "sse4a", FeatureGroup::Simd, Some("AMD")),
    ("AVX", "avx", FeatureGroup::Simd, None),
    ("AVX2", "avx2", FeatureGroup::Simd, None),
    ("FMA3", "fma", FeatureGroup::Simd, None),
    ("F16C", "f16c", FeatureGroup::Simd, None),
    ("AVX-VNNI", "avx_vnni", FeatureGroup::Simd, None),
    ("AVX-512F", "avx512f", FeatureGroup::Simd, None),
    ("AVX-512BW", "avx512bw", FeatureGroup::Simd, None),
    ("AVX-512VL", "avx512vl", FeatureGroup::Simd, None),
    ("AVX-512 VNNI", "avx512_vnni", FeatureGroup::Simd, None),
    ("AVX-512 BF16", "avx512_bf16", FeatureGroup::Simd, None),
    (
        "AVX-512 FP16",
        "avx512_fp16",
        FeatureGroup::Simd,
        Some("Intel"),
    ),
    ("AMX-TILE", "amx_tile", FeatureGroup::Simd, Some("Intel")),
    ("AES-NI", "aes", FeatureGroup::Crypto, None),
    ("VAES", "vaes", FeatureGroup::Crypto, None),
    ("PCLMULQDQ", "pclmulqdq", FeatureGroup::Crypto, None),
    ("VPCLMULQDQ", "vpclmulqdq", FeatureGroup::Crypto, None),
    ("SHA", "sha_ni", FeatureGroup::Crypto, None),
    ("GFNI", "gfni", FeatureGroup::Crypto, None),
    ("RDRAND", "rdrand", FeatureGroup::Crypto, None),
    ("RDSEED", "rdseed", FeatureGroup::Crypto, None),
    (
        "Intel VT-x",
        "vmx",
        FeatureGroup::Virtualization,
        Some("Intel"),
    ),
    ("EPT", "ept", FeatureGroup::Virtualization, Some("Intel")),
    ("AMD-V", "svm", FeatureGroup::Virtualization, Some("AMD")),
    (
        "Nested paging",
        "npt",
        FeatureGroup::Virtualization,
        Some("AMD"),
    ),
    ("NX / XD", "nx", FeatureGroup::Security, None),
    ("SMEP", "smep", FeatureGroup::Security, None),
    ("SMAP", "smap", FeatureGroup::Security, None),
    ("UMIP", "umip", FeatureGroup::Security, None),
    (
        "Shadow stack (CET)",
        "user_shstk",
        FeatureGroup::Security,
        None,
    ),
    ("IBT (CET)", "ibt", FeatureGroup::Security, Some("Intel")),
    ("SME", "sme", FeatureGroup::Security, Some("AMD")),
    ("SEV", "sev", FeatureGroup::Security, Some("AMD")),
    ("Invariant TSC", "nonstop_tsc", FeatureGroup::Power, None),
    ("HWP", "hwp", FeatureGroup::Power, Some("Intel")),
    ("CPPC", "cppc", FeatureGroup::Power, Some("AMD")),
];

pub(crate) fn features(flags: &BTreeSet<String>, vendor: Option<&str>) -> Vec<FeatureFlag> {
    FEATURES
        .iter()
        .filter(|(_, _, _, v)| match (v, vendor) {
            (Some(want), Some(have)) => have.starts_with(want),
            _ => true,
        })
        .map(|&(name, flag, group, _)| FeatureFlag {
            name: name.into(),
            flag: flag.into(),
            group,
            present: flags.contains(flag),
        })
        .collect()
}

/// psABI x86-64 levels. `lzcnt` is reported by the kernel as `abm`.
pub(crate) fn x86_64_level(flags: &BTreeSet<String>) -> Option<u8> {
    let has = |list: &[&str]| list.iter().all(|f| flags.contains(*f));
    if !has(&["lm", "cmov", "cx8", "fpu", "fxsr", "mmx", "sse", "sse2"]) {
        return None;
    }
    let v2 = has(&[
        "cx16", "lahf_lm", "popcnt", "pni", "sse4_1", "sse4_2", "ssse3",
    ]);
    let v3 = v2
        && has(&[
            "avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "abm", "movbe", "xsave",
        ]);
    let v4 = v3 && has(&["avx512f", "avx512bw", "avx512cd", "avx512dq", "avx512vl"]);
    Some(if v4 {
        4
    } else if v3 {
        3
    } else if v2 {
        2
    } else {
        1
    })
}

pub(crate) fn vendor_name(id: &str) -> &str {
    match id {
        "GenuineIntel" => "Intel",
        "AuthenticAMD" => "AMD",
        "HygonGenuine" => "Hygon",
        "CentaurHauls" | "  Shanghai  " => "Zhaoxin",
        other => other,
    }
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size_kib("32K"), Some(32));
        assert_eq!(parse_size_kib("16M"), Some(16384));
        assert_eq!(parse_size_kib("bogus"), None);
    }

    #[test]
    fn levels() {
        let base = "lm cmov cx8 fpu fxsr mmx sse sse2";
        let v2 = format!("{base} cx16 lahf_lm popcnt pni sse4_1 sse4_2 ssse3");
        let v3 = format!("{v2} avx avx2 bmi1 bmi2 f16c fma abm movbe xsave");
        let v4 = format!("{v3} avx512f avx512bw avx512cd avx512dq avx512vl");
        let set = |s: &str| {
            s.split_whitespace()
                .map(str::to_string)
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(x86_64_level(&set(base)), Some(1));
        assert_eq!(x86_64_level(&set(&v2)), Some(2));
        assert_eq!(x86_64_level(&set(&v3)), Some(3));
        assert_eq!(x86_64_level(&set(&v4)), Some(4));
        assert_eq!(x86_64_level(&set("fpu")), None);
    }

    #[test]
    fn vendor_filtering() {
        let flags = ["svm", "vmx"].iter().map(|s| s.to_string()).collect();
        let amd = features(&flags, Some("AMD"));
        assert!(amd.iter().any(|f| f.flag == "svm" && f.present));
        assert!(!amd.iter().any(|f| f.flag == "vmx"));
    }
}
