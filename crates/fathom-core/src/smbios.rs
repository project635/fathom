//! Raw SMBIOS table parser (DMTF DSP0134), used for memory arrays (type 16)
//! and memory devices (type 17). The table comes from
//! /sys/firmware/dmi/tables/DMI, which only root can read. On Windows
//! (Fathom for Windows) it comes from GetSystemFirmwareTable('RSMB'), and the
//! system, board and BIOS fields (types 0–3) are read here too, since there
//! is no /sys/class/dmi.

use crate::model::MemoryModule;
use crate::root::clean_value;

#[derive(Debug)]
pub struct Structure<'a> {
    pub kind: u8,
    /// Formatted area, including the 4-byte header.
    pub data: &'a [u8],
    pub strings: Vec<String>,
}

impl Structure<'_> {
    fn byte(&self, off: usize) -> Option<u8> {
        self.data.get(off).copied()
    }
    fn word(&self, off: usize) -> Option<u16> {
        Some(u16::from_le_bytes([
            *self.data.get(off)?,
            *self.data.get(off + 1)?,
        ]))
    }
    fn dword(&self, off: usize) -> Option<u32> {
        let b = self.data.get(off..off + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn qword(&self, off: usize) -> Option<u64> {
        let b = self.data.get(off..off + 8)?;
        Some(u64::from_le_bytes(b.try_into().ok()?))
    }
    /// String field: the byte at `off` is a 1-based index into the string set.
    fn string(&self, off: usize) -> Option<String> {
        let idx = self.byte(off)? as usize;
        let s = self.strings.get(idx.checked_sub(1)?)?;
        clean_memory_string(s)
    }
}

/// Split the table into structures. Stops at end-of-table (type 127) or at
/// the first malformed entry, keeping what was read so far.
pub fn parse(table: &[u8]) -> Vec<Structure<'_>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 4 <= table.len() {
        let kind = table[pos];
        let len = table[pos + 1] as usize;
        if len < 4 || pos + len > table.len() {
            break;
        }
        let data = &table[pos..pos + len];
        // String set: NUL-terminated strings, ended by an extra NUL.
        let mut strings = Vec::new();
        let mut p = pos + len;
        if table.get(p..p + 2) == Some(&[0, 0]) {
            p += 2;
        } else {
            loop {
                let Some(end) = table[p..].iter().position(|&b| b == 0) else {
                    return out;
                };
                strings.push(String::from_utf8_lossy(&table[p..p + end]).into_owned());
                p += end + 1;
                if table.get(p) == Some(&0) {
                    p += 1;
                    break;
                }
            }
        }
        out.push(Structure {
            kind,
            data,
            strings,
        });
        if kind == 127 {
            break;
        }
        pos = p;
    }
    out
}

/// Memory placeholders BIOSes leave in type 17 strings.
fn clean_memory_string(s: &str) -> Option<String> {
    let v = clean_value(s)?;
    let lower = v.to_ascii_lowercase();
    const JUNK: &[&str] = &[
        "unknown",
        "undefined",
        "no dimm",
        "empty",
        "not available",
        "dimm_serial",
        "partnum0",
        "serialnum0",
        "manufacturer0",
        "00000000",
        "0000000000000000",
        "ffffffff",
        "0x00000000",
    ];
    (!JUNK.contains(&lower.as_str()) && !lower.starts_with("[empty]")).then_some(v)
}

/// (slot count, max capacity in bytes) summed over system-memory arrays.
pub fn memory_arrays(structs: &[Structure]) -> (Option<u32>, Option<u64>) {
    let mut slots = 0u32;
    let mut max = 0u64;
    let mut found = false;
    for s in structs.iter().filter(|s| s.kind == 16) {
        // Byte 0x05 "Use": 0x03 = system memory (skip video/flash arrays).
        if s.byte(0x05) != Some(0x03) {
            continue;
        }
        found = true;
        slots += s.word(0x0D).unwrap_or(0) as u32;
        max += match s.dword(0x07) {
            Some(0x8000_0000) => s.qword(0x0F).unwrap_or(0),
            Some(kib) => kib as u64 * 1024,
            None => 0,
        };
    }
    if !found {
        return (None, None);
    }
    ((slots > 0).then_some(slots), (max > 0).then_some(max))
}

/// Installed memory devices (type 17). Empty slots (size 0) are skipped.
pub fn memory_devices(structs: &[Structure]) -> Vec<MemoryModule> {
    structs
        .iter()
        .filter(|s| s.kind == 17)
        .filter_map(|s| {
            let size_bytes = match s.word(0x0C)? {
                0 => return None, // empty slot
                0xFFFF => None,   // unknown
                0x7FFF => s
                    .dword(0x1C)
                    .map(|mb| (mb & 0x7FFF_FFFF) as u64 * 1024 * 1024),
                w if w & 0x8000 != 0 => Some((w & 0x7FFF) as u64 * 1024), // KiB units
                w => Some(w as u64 * 1024 * 1024),
            };
            let speed = |w_off: usize, d_off: usize| -> Option<u32> {
                match s.word(w_off)? {
                    0 => None,
                    0xFFFF => s.dword(d_off).filter(|&v| v > 0),
                    v => Some(v as u32),
                }
            };
            Some(MemoryModule {
                locator: s.string(0x10),
                bank: s.string(0x11),
                size_bytes,
                kind: s.byte(0x12).and_then(memory_type).map(str::to_string),
                form_factor: s.byte(0x0E).and_then(form_factor).map(str::to_string),
                rated_mts: speed(0x15, 0x54),
                configured_mts: speed(0x20, 0x58),
                manufacturer: s.string(0x17),
                serial: s.string(0x18),
                part_number: s.string(0x1A),
                ranks: s.byte(0x1B).map(|a| a & 0x0F).filter(|&r| r > 0),
                configured_voltage_mv: s.word(0x26).map(u32::from).filter(|&v| v > 0),
                spd: None,
            })
        })
        .collect()
}

fn memory_type(code: u8) -> Option<&'static str> {
    Some(match code {
        0x12 => "DDR",
        0x13 => "DDR2",
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x20 => "HBM",
        0x21 => "HBM2",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        0x24 => "HBM3",
        0x07 => "RAM",
        _ => return None,
    })
}

fn form_factor(code: u8) -> Option<&'static str> {
    Some(match code {
        0x09 => "DIMM",
        0x0B => "Soldered (row of chips)",
        0x0C => "RIMM",
        0x0D => "SO-DIMM",
        0x0F => "FB-DIMM",
        0x10 => "Die",
        0x11 => "CAMM",
        _ => return None,
    })
}

/// The table inside a Windows `GetSystemFirmwareTable('RSMB')` buffer:
/// an 8-byte RawSMBIOSData header (…, u32 length) followed by the table.
pub fn from_windows_rsmb(blob: &[u8]) -> &[u8] {
    let Some(len) = blob.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize) else { return &[] };
    blob.get(8..8 + len).or_else(|| blob.get(8..)).unwrap_or(&[])
}

/// System, board, chassis and BIOS identity (types 0, 1, 2, 3), as the
/// kernel exposes them in /sys/class/dmi/id on the stick.
pub fn system_info(structs: &[Structure]) -> crate::model::SystemInfo {
    let first = |kind: u8| structs.iter().find(|s| s.kind == kind);
    let mut info = crate::model::SystemInfo::default();
    if let Some(b) = first(0) {
        info.bios_vendor = b.string(0x04);
        info.bios_version = b.string(0x05);
        info.bios_date = b.string(0x08);
    }
    if let Some(s) = first(1) {
        info.manufacturer = s.string(0x04);
        info.product = s.string(0x05);
        info.version = s.string(0x06);
        info.serial = s.string(0x07);
        info.uuid = s.data.get(0x08..0x18).and_then(uuid);
        info.family = s.string(0x1A);
    }
    if let Some(b) = first(2) {
        info.board_vendor = b.string(0x04);
        info.board_name = b.string(0x05);
        info.board_version = b.string(0x06);
        info.board_serial = b.string(0x07);
    }
    if let Some(c) = first(3) {
        info.chassis = c.byte(0x05).and_then(|t| crate::collect::system::chassis_name(t & 0x7f)).map(String::from);
    }
    info
}

/// SMBIOS 2.6+ UUID: the first three fields are little-endian. All-zero and
/// all-FF mean "not set".
fn uuid(b: &[u8]) -> Option<String> {
    if b.iter().all(|&x| x == 0) || b.iter().all(|&x| x == 0xff) {
        return None;
    }
    Some(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[3], b[2], b[1], b[0], b[5], b[4], b[7], b[6], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Build one SMBIOS structure from a formatted area and strings.
    pub fn structure(kind: u8, body: &[u8], strings: &[&str]) -> Vec<u8> {
        let mut v = vec![kind, (body.len() + 4) as u8, 0x00, 0x10];
        v.extend_from_slice(body);
        if strings.is_empty() {
            v.extend_from_slice(&[0, 0]);
        } else {
            for s in strings {
                v.extend_from_slice(s.as_bytes());
                v.push(0);
            }
            v.push(0);
        }
        v
    }

    /// Type 17, SMBIOS 3.2 layout (0x5C bytes), DDR5 32 GiB.
    pub fn dimm(locator: &str, size_mb: u16, configured: u16, part: &str, serial: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x5C - 4];
        let at = |b: &mut Vec<u8>, off: usize, bytes: &[u8]| {
            b[off - 4..off - 4 + bytes.len()].copy_from_slice(bytes)
        };
        at(&mut b, 0x08, &72u16.to_le_bytes()); // total width
        at(&mut b, 0x0A, &64u16.to_le_bytes()); // data width
        at(&mut b, 0x0C, &size_mb.to_le_bytes());
        at(&mut b, 0x0E, &[0x09]); // DIMM
        at(&mut b, 0x10, &[1, 2]); // locator, bank strings
        at(&mut b, 0x12, &[0x22]); // DDR5
        at(&mut b, 0x15, &4800u16.to_le_bytes()); // rated
        at(&mut b, 0x17, &[3, 4, 0, 5]); // manufacturer, serial, asset, part
        at(&mut b, 0x1B, &[0x02]); // 2 ranks
        at(&mut b, 0x20, &configured.to_le_bytes());
        at(&mut b, 0x26, &1100u16.to_le_bytes()); // configured 1.10 V
        structure(17, &b, &[locator, "BANK 0", "G Skill Intl", serial, part])
    }

    pub fn array(slots: u16, max_kib: u32) -> Vec<u8> {
        let mut b = vec![0u8; 0x17 - 4];
        b[0x05 - 4] = 0x03; // system memory
        b[0x07 - 4..0x07].copy_from_slice(&max_kib.to_le_bytes());
        b[0x0D - 4..0x0D - 2].copy_from_slice(&slots.to_le_bytes());
        structure(16, &b, &[])
    }

    #[test]
    fn memory_table() {
        let mut t = array(4, 192 * 1024 * 1024);
        t.extend(dimm(
            "DIMM_A2",
            0x7FFF,
            6000,
            "F5-6000J3038F16G    ",
            "0A1B2C3D",
        ));
        t.extend(structure(
            17,
            &{
                // Empty slot: size 0
                let mut b = vec![0u8; 0x28 - 4];
                b[0x10 - 4] = 1;
                b
            },
            &["DIMM_A1"],
        ));
        t.extend(structure(127, &[], &[]));

        // Extended size field (0x1C) carries 32768 MiB when size is 0x7FFF.
        let mut t2 = t.clone();
        let base = array(4, 0).len();
        let ext_off = base + 0x1C;
        t2[ext_off..ext_off + 4].copy_from_slice(&32768u32.to_le_bytes());

        let structs = parse(&t2);
        assert_eq!(
            memory_arrays(&structs),
            (Some(4), Some(192 * 1024 * 1024 * 1024))
        );
        let mods = memory_devices(&structs);
        assert_eq!(mods.len(), 1, "empty slot skipped");
        let m = &mods[0];
        assert_eq!(m.locator.as_deref(), Some("DIMM_A2"));
        assert_eq!(m.size_bytes, Some(32 * 1024 * 1024 * 1024));
        assert_eq!(m.kind.as_deref(), Some("DDR5"));
        assert_eq!(m.form_factor.as_deref(), Some("DIMM"));
        assert_eq!((m.rated_mts, m.configured_mts), (Some(4800), Some(6000)));
        assert_eq!(m.part_number.as_deref(), Some("F5-6000J3038F16G"));
        assert_eq!(m.serial.as_deref(), Some("0A1B2C3D"));
        assert_eq!(m.ranks, Some(2));
        assert_eq!(m.configured_voltage_mv, Some(1100));
    }

    #[test]
    fn truncated_table_keeps_what_was_read() {
        let mut t = array(2, 64 * 1024 * 1024);
        t.extend_from_slice(&[17, 0x5C, 0, 0, 1]); // claims 0x5C bytes, has 5
        assert_eq!(parse(&t).len(), 1);
    }

    #[test]
    fn system_board_bios_from_raw_table() {
        let mut t = structure(0, &[1, 2, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0], &["American Megatrends Inc.", "3607", "03/15/2026"]);
        let mut sys = vec![1u8, 2, 3, 4];
        sys.extend_from_slice(&[0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        sys.extend_from_slice(&[6, 0, 5]); // wake-up type, SKU, family
        t.extend(structure(1, &sys, &["ASUS", "System Product Name", "1.0", "SN123", "Desktop"]));
        t.extend(structure(2, &[1, 2, 3, 4], &["ASUSTeK COMPUTER INC.", "ROG STRIX X670E-E GAMING WIFI", "Rev 1.xx", "BSN9"]));
        t.extend(structure(3, &[1, 0x03], &["Default string"]));
        t.extend(structure(127, &[], &[]));
        // Wrapped the way Windows returns it.
        let mut blob = vec![0, 3, 6, 0];
        blob.extend_from_slice(&(t.len() as u32).to_le_bytes());
        blob.extend_from_slice(&t);
        let s = system_info(&parse(from_windows_rsmb(&blob)));
        assert_eq!(s.board_name.as_deref(), Some("ROG STRIX X670E-E GAMING WIFI"));
        assert_eq!(s.board_vendor.as_deref(), Some("ASUSTeK COMPUTER INC."));
        assert_eq!((s.bios_version.as_deref(), s.bios_date.as_deref()), (Some("3607"), Some("03/15/2026")));
        assert_eq!(s.uuid.as_deref(), Some("00112233-4455-6677-8899-aabbccddeeff"));
        assert_eq!((s.serial.as_deref(), s.family.as_deref()), (Some("SN123"), Some("Desktop")));
        assert_eq!(s.chassis.as_deref(), Some("Desktop"));
    }
}
