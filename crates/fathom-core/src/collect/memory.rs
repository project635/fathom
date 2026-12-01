//! Memory: totals from /proc/meminfo, modules from the SMBIOS table (root
//! only), and SPD chip contents where the board exposes them to Linux
//! (ee1004 = DDR4, spd5118 = DDR5 kernel drivers).

use crate::model::{MemoryModule, MemorySummary, Note, SpdInfo};
use crate::root::Root;
use crate::{smbios, spd};

const DMI_TABLE: &str = "/sys/firmware/dmi/tables/DMI";
const I2C: &str = "/sys/bus/i2c/devices";

pub fn collect(root: &Root, notes: &mut Vec<Note>) -> MemorySummary {
    let mut m = MemorySummary::default();
    if let Ok(text) = root.read("/proc/meminfo") {
        m.total_bytes = field_kib(&text, "MemTotal").map(|k| k * 1024);
        m.available_bytes = field_kib(&text, "MemAvailable").map(|k| k * 1024);
        m.swap_total_bytes = field_kib(&text, "SwapTotal").map(|k| k * 1024);
    }

    match root.read_bytes(DMI_TABLE) {
        Ok(table) => {
            let structs = smbios::parse(&table);
            (m.slots_total, m.max_capacity_bytes) = smbios::memory_arrays(&structs);
            m.modules = smbios::memory_devices(&structs);
        }
        Err(e) => notes.push(Note {
            area: "memory".into(),
            message: match e.kind() {
                std::io::ErrorKind::PermissionDenied => {
                    "Module details need the Fathom service (the SMBIOS table is root-only)".into()
                }
                std::io::ErrorKind::NotFound => {
                    "This machine's firmware does not provide an SMBIOS table".into()
                }
                k => format!("SMBIOS table unreadable ({k})"),
            },
        }),
    }

    let spds = read_spd(root);
    if spds.is_empty() && !m.modules.is_empty() {
        notes.push(Note {
            area: "memory".into(),
            message: "SPD chips not readable on this board (SMBus locked or no driver); XMP/EXPO profiles unavailable".into(),
        });
    }
    attach_spd(&mut m.modules, spds);
    m
}

/// Decode every SPD EEPROM the kernel exposes.
fn read_spd(root: &Root) -> Vec<SpdInfo> {
    root.list(I2C)
        .into_iter()
        .filter(|dev| {
            matches!(
                root.value(&format!("{I2C}/{dev}/name")).as_deref(),
                Some("ee1004" | "spd5118")
            )
        })
        .filter_map(|dev| {
            let bytes = root.read_bytes(&format!("{I2C}/{dev}/eeprom")).ok()?;
            spd::decode(&bytes, &dev)
        })
        .collect()
}

fn norm_serial(s: &str) -> String {
    s.trim()
        .trim_start_matches("0x")
        .trim_start_matches('0')
        .to_ascii_uppercase()
}

/// Pair SPD records with SMBIOS modules: by serial number, then by part
/// number when it identifies exactly one module, then in order for any
/// left over. With no SMBIOS data, each SPD chip becomes its own module.
fn attach_spd(modules: &mut Vec<MemoryModule>, spds: Vec<SpdInfo>) {
    if modules.is_empty() {
        modules.extend(spds.into_iter().map(|s| MemoryModule {
            locator: Some(format!("SPD {}", s.source)),
            size_bytes: s.capacity_bytes,
            kind: Some(s.kind.clone()),
            manufacturer: s.manufacturer.clone(),
            part_number: s.part_number.clone(),
            serial: s.serial.clone(),
            rated_mts: s.jedec.as_ref().map(|j| j.mts),
            spd: Some(s),
            ..Default::default()
        }));
        return;
    }
    let mut left: Vec<SpdInfo> = Vec::new();
    for s in spds {
        let by_serial = s.serial.as_deref().map(norm_serial).and_then(|ser| {
            modules.iter().position(|m| {
                m.spd.is_none()
                    && m.serial.as_deref().map(norm_serial).as_deref() == Some(ser.as_str())
            })
        });
        let by_part = || {
            let pn = s.part_number.as_deref()?;
            let hits: Vec<usize> = modules
                .iter()
                .enumerate()
                .filter(|(_, m)| m.spd.is_none() && m.part_number.as_deref() == Some(pn))
                .map(|(i, _)| i)
                .collect();
            (hits.len() == 1).then(|| hits[0])
        };
        match by_serial.or_else(by_part) {
            Some(i) => modules[i].spd = Some(s),
            None => left.push(s),
        }
    }
    for s in left {
        if let Some(m) = modules.iter_mut().find(|m| m.spd.is_none()) {
            m.spd = Some(s);
        }
    }
}

/// `MemTotal:       65536000 kB` → 65536000
fn field_kib(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k.trim() == key).then(|| v.split_whitespace().next()?.parse().ok())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spd(serial: &str, part: &str) -> SpdInfo {
        SpdInfo {
            serial: Some(serial.into()),
            part_number: Some(part.into()),
            source: serial.into(),
            ..Default::default()
        }
    }

    #[test]
    fn matches_by_serial_then_part() {
        let mut mods = vec![
            MemoryModule {
                locator: Some("A1".into()),
                serial: Some("0x0000ABCD".into()),
                part_number: Some("P".into()),
                ..Default::default()
            },
            MemoryModule {
                locator: Some("B1".into()),
                serial: Some("1234".into()),
                part_number: Some("P".into()),
                ..Default::default()
            },
        ];
        // Arrive in the "wrong" order; serials must win.
        attach_spd(&mut mods, vec![spd("00001234", "P"), spd("0000ABCD", "P")]);
        assert_eq!(mods[0].spd.as_ref().unwrap().source, "0000ABCD");
        assert_eq!(mods[1].spd.as_ref().unwrap().source, "00001234");
    }

    #[test]
    fn spd_only_becomes_modules() {
        let mut mods = Vec::new();
        attach_spd(&mut mods, vec![spd("01", "X")]);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].part_number.as_deref(), Some("X"));
    }
}
