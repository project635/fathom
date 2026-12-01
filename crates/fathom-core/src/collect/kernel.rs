//! Hardware trouble recorded in the kernel log since boot: machine checks,
//! memory (EDAC) errors, PCIe (AER) errors, drive I/O errors, thermal
//! throttling, lockups. Reads /dev/kmsg, which needs root (dmesg_restrict).

use std::collections::BTreeMap;

use crate::model::KernelEvent;
use crate::root::Root;

/// Does a log message belong to a kind?
type Matcher = fn(&str) -> bool;

/// (kind, test). First matching kind wins, so specific patterns come first.
const KINDS: &[(&str, Matcher)] = &[
    ("memory_uncorrected", |m| {
        m.contains("EDAC")
            && (m.contains(" UE ") || m.contains("uncorrected") || m.contains("Uncorrected"))
    }),
    ("memory_corrected", |m| {
        m.contains("EDAC") && (m.contains(" CE ") || m.contains("corrected"))
    }),
    ("machine_check", |m| {
        m.contains("Machine check events logged") || m.contains("[Hardware Error]")
    }),
    ("pcie_uncorrected", |m| {
        m.contains("AER:") && (m.contains("Uncorrected") || m.contains("Fatal"))
    }),
    ("pcie_corrected", |m| {
        m.contains("AER:") && m.contains("Corrected error")
    }),
    ("nvme_error", |m| {
        m.starts_with("nvme")
            && (m.contains("timeout")
                || m.contains("controller is down")
                || m.contains("I/O") && m.contains("error"))
    }),
    ("disk_io", |m| {
        m.contains("I/O error, dev ") && !m.contains("dev loop") && !m.contains("dev sr")
    }),
    ("sata_error", |m| {
        m.starts_with("ata") && (m.contains("exception Emask") || m.contains("failed command"))
    }),
    ("thermal_throttle", |m| {
        m.contains("temperature above threshold") || m.contains("cpu clock throttled")
    }),
    ("lockup", |m| {
        m.contains("soft lockup") || m.contains("hard LOCKUP") || m.contains("detected stall")
    }),
];

pub fn collect(root: &Root) -> Option<Vec<KernelEvent>> {
    let records = if root.is_live() {
        read_kmsg_live()?
    } else {
        read_kmsg_fixture(root)?
    };
    Some(classify(records.iter().map(String::as_str)))
}

/// Group matching log messages by kind, keeping a count and the first example.
pub fn classify<'a>(messages: impl Iterator<Item = &'a str>) -> Vec<KernelEvent> {
    let mut by_kind: BTreeMap<&str, KernelEvent> = BTreeMap::new();
    for m in messages {
        if let Some((kind, _)) = KINDS.iter().find(|(_, test)| test(m)) {
            by_kind
                .entry(kind)
                .and_modify(|e| e.count += 1)
                .or_insert_with(|| KernelEvent {
                    kind: kind.to_string(),
                    count: 1,
                    example: m.chars().take(200).collect(),
                });
        }
    }
    by_kind.into_values().collect()
}

/// No kernel log off Linux.
#[cfg(not(unix))]
fn read_kmsg_live() -> Option<Vec<String>> {
    None
}

/// /dev/kmsg returns one record per read: "pri,seq,usec,flags;message".
/// Opened non-blocking so the read stops at the end of the buffer.
#[cfg(unix)]
fn read_kmsg_live() -> Option<Vec<String>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000; // Linux x86-64 / aarch64
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open("/dev/kmsg")
        .ok()?;
    let mut out = Vec::new();
    let mut buf = vec![0u8; 8192];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.push(record_message(&String::from_utf8_lossy(&buf[..n]))),
            // EPIPE: a record was overwritten while reading; skip it.
            Err(e) if e.raw_os_error() == Some(32) => continue,
            Err(_) => break, // EAGAIN: end of buffer
        }
        if out.len() > 100_000 {
            break;
        }
    }
    Some(out)
}

/// Fixture trees store the log as one record per line.
fn read_kmsg_fixture(root: &Root) -> Option<Vec<String>> {
    let t = root.read("/dev/kmsg").ok()?;
    Some(t.lines().map(record_message).collect())
}

fn record_message(rec: &str) -> String {
    let msg = rec.split_once(';').map(|(_, m)| m).unwrap_or(rec);
    // Continuation lines (" SUBSYSTEM=...") follow the first newline.
    msg.lines().next().unwrap_or("").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_hardware_trouble() {
        let log = [
            "6,1,100,-;Linux version 7.3.4",
            "4,2,200,-;mce: [Hardware Error]: Machine check events logged",
            "4,3,300,-;mce: [Hardware Error]: CPU 3: Machine Check: 0 Bank 5",
            "3,4,400,-;pcieport 0000:00:01.1: AER: Corrected error message received from 0000:01:00.0",
            "3,5,500,-;blk_update_request: I/O error, dev sda, sector 1234 op 0x0:(READ)",
            "3,6,600,-;I/O error, dev loop0, sector 8",
            "4,7,700,-;CPU0: Core temperature above threshold, cpu clock throttled (total events = 1)",
            "3,8,800,-;EDAC MC0: 1 CE memory read error on CPU_SrcID#0_Ha#0_Chan#1_DIMM#0",
            "4,9,900,-;nvme nvme0: I/O 12 QID 3 timeout, aborting",
        ];
        let ev = classify(
            log.iter()
                .map(|r| record_message(r))
                .collect::<Vec<_>>()
                .iter()
                .map(String::as_str),
        );
        let get = |k: &str| ev.iter().find(|e| e.kind == k).map(|e| e.count);
        assert_eq!(get("machine_check"), Some(2));
        assert_eq!(get("pcie_corrected"), Some(1));
        assert_eq!(get("disk_io"), Some(1), "loop device ignored");
        assert_eq!(get("thermal_throttle"), Some(1));
        assert_eq!(get("memory_corrected"), Some(1));
        assert_eq!(get("nvme_error"), Some(1));
        assert_eq!(ev.len(), 6);
    }
}
