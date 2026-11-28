//! Memory totals from `/proc/meminfo`. Per-DIMM detail (SMBIOS type 17 and
//! SPD) needs root and arrives with the privileged daemon in Phase 1.

use crate::model::MemorySummary;
use crate::root::Root;

pub fn collect(root: &Root) -> MemorySummary {
    let Ok(text) = root.read("/proc/meminfo") else {
        return MemorySummary::default();
    };
    MemorySummary {
        total_bytes: field_kib(&text, "MemTotal").map(|k| k * 1024),
        available_bytes: field_kib(&text, "MemAvailable").map(|k| k * 1024),
        swap_total_bytes: field_kib(&text, "SwapTotal").map(|k| k * 1024),
    }
}

/// `MemTotal:       65536000 kB` → 65536000
fn field_kib(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k.trim() == key).then(|| v.split_whitespace().next()?.parse().ok())?
    })
}
