//! Benchmarks: memory, cache, processor, drives and GPU compute. `run()` measures the selected tests, best of three tries,
//! with the CPU in maximum-performance mode, and reports each result through
//! a callback as it lands. Runs are saved as JSON on FATHOM-DATA.
//!
//! Scores are Fathom's own: comparable between Fathom runs and PCs, not with
//! AIDA64's numbers (different test code).

pub mod model;
// The measuring code reads Linux interfaces; it only exists on the stick.
#[cfg(fathom_live)]
pub mod cpu;
#[cfg(fathom_live)]
pub mod disk;
#[cfg(fathom_live)]
pub mod gpu;
#[cfg(fathom_live)]
pub mod job;
#[cfg(fathom_live)]
pub mod memory;
#[cfg(fathom_live)]
mod runner;
#[cfg(fathom_live)]
pub mod sys;

#[cfg(fathom_live)]
pub use runner::{run, Options};

use std::path::{Path, PathBuf};

use crate::model::{CpuInfo, MemorySummary};
use model::*;

/// A filter must be short, plain ids: "all", "memory", "cpu.aes", "drive:nvme0n1".
pub fn valid_filter(f: &str) -> bool {
    // fathomd reads at most 64 bytes per request ("bench-start " + filters).
    !f.is_empty()
        && f.len() <= 50
        && f.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
}

/// Channel a module sits in, from its SMBIOS bank or slot name:
/// "P0 CHANNEL A", "ChannelB-DIMM0", "CHA_DIMM1", "DIMM_A2", "A1", "Controller1-ChannelA".
pub fn channel_of(bank: Option<&str>, locator: Option<&str>) -> Option<String> {
    let prefix = |s: &str| {
        // Socket / controller part, so two sockets' channel A differ.
        ["CONTROLLER", "NODE", "P"].iter().find_map(|p| {
            let i = s.find(p)?;
            let rest = &s[i + p.len()..];
            let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            (!d.is_empty() && (i == 0 || !s.as_bytes()[i - 1].is_ascii_alphabetic()))
                .then(|| format!("{p}{d}-"))
        })
    };
    for raw in [bank, locator].into_iter().flatten() {
        let s = raw.to_ascii_uppercase();
        let letter_after = |at: usize| {
            s[at..]
                .trim_start_matches([' ', '-', '_'])
                .chars()
                .next()
                .filter(|c| c.is_ascii_uppercase())
        };
        if let Some(i) = s.find("CHANNEL") {
            if let Some(c) = letter_after(i + 7) {
                return Some(format!("{}{c}", prefix(&s).unwrap_or_default()));
            }
        }
        if let Some(i) = s.find("CH") {
            let after = &s[i + 2..];
            if let Some(c) = after.chars().next().filter(|c| c.is_ascii_uppercase()) {
                if after
                    .chars()
                    .nth(1)
                    .is_none_or(|n| !n.is_ascii_alphabetic())
                {
                    return Some(format!("{}{c}", prefix(&s).unwrap_or_default()));
                }
            }
        }
    }
    // Slot names like "DIMM_A2", "DIMMB1", "A1": letter = channel.
    let loc = locator?.to_ascii_uppercase();
    let tail = loc.rsplit(['_', ' ', '-']).next().unwrap_or(&loc);
    let tail = tail.strip_prefix("DIMM").unwrap_or(tail);
    let mut ch = tail.chars();
    match (ch.next(), ch.next(), ch.next()) {
        (Some(l @ 'A'..='H'), Some(d), None) if d.is_ascii_digit() => Some(l.to_string()),
        _ => None,
    }
}

/// Peak bandwidth (GB/s) = channels × transfers/s × 8 bytes per transfer,
/// when every module's channel and the running speed are known.
pub fn memory_theoretical(m: &MemorySummary) -> Option<(f64, String)> {
    let mods: Vec<_> = m
        .modules
        .iter()
        .filter(|x| x.size_bytes.unwrap_or(0) > 0)
        .collect();
    if mods.is_empty() {
        return None;
    }
    let mut chans = std::collections::BTreeSet::new();
    for x in &mods {
        chans.insert(channel_of(x.bank.as_deref(), x.locator.as_deref())?);
    }
    let mts = mods.iter().filter_map(|x| x.configured_mts).min()?;
    let n = chans.len();
    let gbs = n as f64 * mts as f64 * 8.0 / 1000.0;
    let words = [
        "", "single", "dual", "triple", "quad", "", "six", "", "eight",
    ];
    let chan = words
        .get(n)
        .filter(|w| !w.is_empty())
        .map_or(format!("{n}-channel"), |w| format!("{w}-channel"));
    Some((
        gbs,
        format!("{chan} memory at {mts} MT/s × 8 bytes = {gbs:.1} GB/s"),
    ))
}

// --- Machine identity ---------------------------------------------------------

fn fnv1a(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Stable per-PC key: a hash, so serial numbers never land in the file.
pub fn machine_key(ident: &str, cpu: &str) -> String {
    fnv1a(&format!("{ident}|{cpu}"))
}

/// The key for this PC from its SMBIOS identity (UUID, else a serial, else
/// the product, board and memory modules). The snapshot carries the same key so the UI
/// can find this PC's earlier runs.
pub fn pc_key(sys: &crate::model::SystemInfo, cpu: &CpuInfo, memory: &MemorySummary) -> String {
    let ident = [
        sys.uuid.as_deref(),
        sys.board_serial.as_deref(),
        sys.serial.as_deref(),
    ]
    .into_iter()
    .flatten()
    .next()
    .map(str::to_string)
    .unwrap_or_else(|| {
        // No serials (virtual machines, some white-box boards): use what
        // stays the same between boots. Not MemTotal, which the kernel
        // can report a little differently from one boot to the next.
        let modules: Vec<String> = memory
            .modules
            .iter()
            .map(|m| {
                format!(
                    "{}:{}",
                    m.size_bytes.unwrap_or(0),
                    m.serial.as_deref().unwrap_or("")
                )
            })
            .collect();
        format!(
            "{:?}|{:?}|{:?}|{:?}|{}",
            sys.manufacturer,
            sys.product,
            sys.board_vendor,
            sys.board_name,
            modules.join(",")
        )
    });
    machine_key(&ident, cpu.brand.as_deref().unwrap_or(""))
}

// --- History --------------------------------------------------------------------

/// Where runs are saved on the FATHOM-DATA drive.
pub fn history_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("Fathom").join("benchmarks")
}

/// Save a run as <time>-<pc>.json; returns the file path.
pub fn save(data_dir: &Path, run: &BenchRun) -> std::io::Result<PathBuf> {
    let dir = history_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let stamp: String = run
        .started_at
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(15)
        .collect();
    let path = dir.join(format!(
        "{stamp}-{}.json",
        &run.machine.key[..8.min(run.machine.key.len())]
    ));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(run).unwrap_or_default())?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Every saved run, newest first (unreadable files are skipped).
pub fn history(data_dir: &Path) -> Vec<BenchRun> {
    let Ok(rd) = std::fs::read_dir(history_dir(data_dir)) else {
        return Vec::new();
    };
    let mut runs: Vec<BenchRun> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    runs.truncate(500);
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MemoryModule;

    #[test]
    fn channels_from_common_slot_names() {
        let c = |b: Option<&str>, l: &str| channel_of(b, Some(l));
        assert_eq!(c(Some("P0 CHANNEL A"), "DIMM 0").as_deref(), Some("P0-A"));
        assert_eq!(c(Some("P0 CHANNEL B"), "DIMM 1").as_deref(), Some("P0-B"));
        assert_eq!(c(Some("BANK 0"), "ChannelA-DIMM0").as_deref(), Some("A"));
        assert_eq!(c(Some("BANK 1"), "ChannelB-DIMM1").as_deref(), Some("B"));
        assert_eq!(
            c(None, "Controller1-ChannelA-DIMM0").as_deref(),
            Some("CONTROLLER1-A")
        );
        assert_eq!(c(None, "CHA_DIMM1").as_deref(), Some("A"));
        assert_eq!(c(None, "DIMM_B2").as_deref(), Some("B"));
        assert_eq!(c(None, "A1").as_deref(), Some("A"));
        assert_eq!(c(Some("BANK 0"), "DIMM 0"), None);
    }

    #[test]
    fn dual_channel_ddr5_6000_is_96_gbs() {
        let module = |bank: &str| MemoryModule {
            bank: Some(bank.into()),
            locator: Some("DIMM 1".into()),
            size_bytes: Some(16 << 30),
            configured_mts: Some(6000),
            ..Default::default()
        };
        let m = MemorySummary {
            modules: vec![module("P0 CHANNEL A"), module("P0 CHANNEL B")],
            ..Default::default()
        };
        let (gbs, note) = memory_theoretical(&m).unwrap();
        assert_eq!(gbs, 96.0);
        assert!(note.starts_with("dual-channel"), "{note}");
    }

    #[test]
    fn unknown_slot_names_give_no_theoretical() {
        let m = MemorySummary {
            modules: vec![MemoryModule {
                locator: Some("DIMM 0".into()),
                size_bytes: Some(8 << 30),
                configured_mts: Some(3200),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(memory_theoretical(&m).is_none());
    }

    #[test]
    fn pc_key_is_stable_without_serials() {
        use crate::model::{MemoryModule, SystemInfo};
        let sys = SystemInfo {
            manufacturer: Some("QEMU".into()),
            product: Some("Standard PC".into()),
            ..Default::default()
        };
        let cpu = CpuInfo {
            brand: Some("Xeon".into()),
            ..Default::default()
        };
        let mem = |total| MemorySummary {
            total_bytes: Some(total),
            modules: vec![MemoryModule {
                size_bytes: Some(4 << 30),
                ..Default::default()
            }],
            ..Default::default()
        };
        // MemTotal moves a little between boots; the key must not.
        assert_eq!(
            pc_key(&sys, &cpu, &mem(4_065_603_584)),
            pc_key(&sys, &cpu, &mem(4_065_607_680))
        );
        let other = SystemInfo {
            uuid: Some("abc".into()),
            ..sys.clone()
        };
        assert_ne!(pc_key(&sys, &cpu, &mem(1)), pc_key(&other, &cpu, &mem(1)));
    }

    #[cfg(fathom_live)]
    #[test]
    fn filters() {
        let o = Options {
            filters: vec!["cpu.aes".into(), "memory".into()],
            quick: true,
            data_dir: None,
        };
        assert!(
            o.wants("cpu.aes.one")
                && o.wants("memory.read")
                && !o.wants("cpu.sha256.one")
                && !o.wants("cache.l1.read")
        );
        assert!(valid_filter("drive:nvme0n1") && !valid_filter("all; rm") && !valid_filter(""));
    }

    #[cfg(fathom_live)]
    #[test]
    fn quick_run_of_two_tests() {
        let o = Options {
            filters: vec!["cpu.queens".into()],
            quick: true,
            data_dir: None,
        };
        let mut events = 0;
        let run = run(&o, |_| events += 1);
        assert_eq!(run.results.len(), 2);
        assert!(run.results.iter().all(|r| r.value > 0.0));
        assert_eq!(events, 1 + 2 * 2 + 1); // start, (test + result) × 2, finished
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &run).unwrap();
        assert_eq!(history(dir.path()).len(), 1);
    }
}
