//! SPD EEPROM decoder for DDR4 (JESD21-C, 512 bytes) and DDR5 (JESD400-5,
//! 1024 bytes), including XMP 2.0 / XMP 3.0 and AMD EXPO profiles.
//!
//! Byte offsets were cross-checked against two independent, field-tested
//! decoders: Memtest86+ (system/spd.c) and ZenStates-Core
//! (Ddr5ProfileDecoder.cs). Every read is bounds-checked; a short or
//! unknown dump yields `None` rather than wrong numbers.

use crate::jep106;
use crate::model::{SpdInfo, SpdProfile};

pub fn decode(b: &[u8], source: &str) -> Option<SpdInfo> {
    match b.get(2)? {
        0x0C if b.len() >= 384 => Some(ddr4(b, source)),
        0x12 if b.len() >= 640 => Some(ddr5(b, source)),
        _ => None,
    }
}

fn u16le(b: &[u8], off: usize) -> u32 {
    match (b.get(off), b.get(off + 1)) {
        (Some(&lo), Some(&hi)) => u16::from_le_bytes([lo, hi]) as u32,
        _ => 0,
    }
}

fn at(b: &[u8], off: usize) -> u8 {
    b.get(off).copied().unwrap_or(0)
}

/// MTB (125 ps) + signed fine offset (1 ps), in picoseconds.
fn mtb_fine(b: &[u8], mtb: usize, fine: usize) -> i32 {
    at(b, mtb) as i32 * 125 + at(b, fine) as i8 as i32
}

/// Clock count for a time, rounding up with a 10% tolerance (JEDEC practice,
/// as Memtest86+ does with its 0.9 rounding factor).
fn nck(t_ps: i32, tck_ps: i32) -> u32 {
    if tck_ps <= 0 || t_ps <= 0 {
        return 0;
    }
    ((t_ps as f64 / tck_ps as f64) + 0.9) as u32
}

/// DDR5 rounding: ((t + tCK - 30 ps) / tCK), integer.
fn nck5(t_ps: u32, tck_ps: u32) -> u32 {
    if tck_ps == 0 || t_ps == 0 {
        return 0;
    }
    (t_ps + tck_ps).saturating_sub(30) / tck_ps
}

/// DDR4 data rate from tCK, snapped to the standard x00/x33/x66 grades
/// (e.g. 0.750 ns → 2666, 0.625 ns → 3200).
fn ddr4_mts(tck_ps: i32) -> u32 {
    if tck_ps <= 0 {
        return 0;
    }
    let mts = 2_000_000.0 / tck_ps as f64;
    let thirds = (mts * 3.0 / 100.0).round();
    (thirds * 100.0 / 3.0) as u32
}

fn ddr5_mts(tck_ps: u32) -> u32 {
    if tck_ps == 0 {
        return 0;
    }
    ((2_000_000.0 / tck_ps as f64 / 100.0).round() * 100.0) as u32
}

fn ascii(b: &[u8], off: usize, len: usize) -> Option<String> {
    let s: String = b
        .get(off..off + len)?
        .iter()
        .take_while(|&&c| (0x20..0x7F).contains(&c))
        .map(|&c| c as char)
        .collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn bcd(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 0x0F)
}

fn date(year: u8, week: u8) -> Option<String> {
    let (y, w) = (bcd(year), bcd(week));
    (year != 0 && year != 0xFF && w <= 53).then(|| {
        if w == 0 {
            format!("{}", 2000 + y as u32)
        } else {
            format!("{}, week {}", 2000 + y as u32, w)
        }
    })
}

fn serial(b: &[u8], off: usize) -> Option<String> {
    let s = b.get(off..off + 4)?;
    (s != [0, 0, 0, 0] && s != [0xFF; 4]).then(|| s.iter().map(|x| format!("{x:02X}")).collect())
}

fn ddr4(b: &[u8], source: &str) -> SpdInfo {
    // Capacity: density per die × (bus width / device width) × ranks × dies.
    const DENSITY_MBIT: [u64; 10] = [256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 12288, 24576];
    let density = DENSITY_MBIT.get((at(b, 4) & 0x0F) as usize).copied();
    let bus = 8u64 << (at(b, 13) & 0x07);
    let dev = 4u64 << (at(b, 12) & 0x07);
    let ranks = ((at(b, 12) >> 3) & 0x07) as u64 + 1;
    let dies = if at(b, 6) & 0x03 == 0x02 {
        ((at(b, 6) >> 4) & 0x07) as u64 + 1
    } else {
        1
    };
    let capacity_bytes = density.map(|d| d / 8 * bus / dev * ranks * dies * 1024 * 1024);

    let tck = mtb_fine(b, 18, 125);
    let jedec = SpdProfile {
        name: "JEDEC".into(),
        mts: ddr4_mts(tck),
        cl: nck(mtb_fine(b, 24, 123), tck),
        trcd: nck(mtb_fine(b, 25, 122), tck),
        trp: nck(mtb_fine(b, 26, 121), tck),
        tras: nck(
            (at(b, 28) as i32 + (at(b, 27) as i32 & 0x0F) * 256) * 125,
            tck,
        ),
        vdd_mv: Some(1200),
    };

    let mut profiles = Vec::new();
    // XMP 2.0 header "0C 4A" at 384; profile 1 timings at 393+.
    if b.len() >= 432 && at(b, 384) == 0x0C && at(b, 385) == 0x4A && at(b, 386) & 0x01 != 0 {
        let xtck = mtb_fine(b, 396, 431);
        if xtck > 0 {
            profiles.push(SpdProfile {
                name: "XMP 1".into(),
                mts: ddr4_mts(xtck),
                cl: nck(mtb_fine(b, 401, 430), xtck),
                trcd: nck(mtb_fine(b, 402, 429), xtck),
                trp: nck(mtb_fine(b, 403, 428), xtck),
                tras: nck(
                    (at(b, 405) as i32 + (at(b, 404) as i32 & 0x0F) * 256) * 125
                        + at(b, 427) as i8 as i32,
                    xtck,
                ),
                vdd_mv: None,
            });
        }
    }

    SpdInfo {
        kind: "DDR4".into(),
        source: source.into(),
        capacity_bytes,
        module_type: module_type(at(b, 3) & 0x0F).map(str::to_string),
        manufacturer: jep106::manufacturer(at(b, 320), at(b, 321)).map(str::to_string),
        dram_manufacturer: jep106::manufacturer(at(b, 350), at(b, 351)).map(str::to_string),
        part_number: ascii(b, 329, 20),
        serial: serial(b, 325),
        manufactured: date(at(b, 323), at(b, 324)),
        ecc: (at(b, 13) >> 3) & 0x01 == 1,
        jedec: (jedec.mts > 0).then_some(jedec),
        profiles,
    }
}

fn ddr5(b: &[u8], source: &str) -> SpdInfo {
    // Capacity, following Memtest86+: per die density, dies per package,
    // channels, bus width per channel, I/O width, ranks (asymmetric aware).
    const DENSITY_MBIT: [u64; 9] = [0, 4096, 8192, 12288, 16384, 24576, 32768, 49152, 65536];
    let mut total_mbit = 0u64;
    for half in 1..=2 {
        let sb = at(b, half * 4);
        let mut cur = DENSITY_MBIT.get((sb & 0x1F) as usize).copied().unwrap_or(0);
        let dies = sb >> 5;
        if (2..=5).contains(&dies) {
            cur *= 1 << (dies - 1);
        }
        let bus = at(b, 235);
        if (bus >> 5) & 0x03 == 1 {
            cur *= 2; // two sub-channels
        }
        cur *= 1 << ((bus & 0x03) + 3);
        cur /= 1 << (((at(b, half * 4 + 2) >> 5) & 0x03) + 2);
        let org = at(b, 234);
        let mut ranks = ((org >> 3) & 0x07) as u64 + 1;
        let asymmetric = org & 0x40 != 0;
        if asymmetric {
            ranks = if half == 1 {
                ranks.div_ceil(2)
            } else {
                ranks / 2
            };
        }
        total_mbit += cur * ranks;
        if !asymmetric {
            break;
        }
    }
    let capacity_bytes = (total_mbit > 0).then_some(total_mbit / 8 * 1024 * 1024);

    let profile = |name: String, base: usize, tck_off: usize, cl_off: usize, vdd: Option<u8>| {
        let tck = u16le(b, base + tck_off);
        let t = |o: usize| u16le(b, base + cl_off + o);
        let mut cl = nck5(t(0), tck);
        cl += cl % 2; // DDR5 CAS latencies are even
        SpdProfile {
            name,
            mts: ddr5_mts(tck),
            cl,
            trcd: nck5(t(2), tck),
            trp: nck5(t(4), tck),
            tras: nck5(t(6), tck),
            vdd_mv: vdd.and_then(voltage_mv),
        }
    };
    let valid_tck = |off: usize| (100..2000).contains(&u16le(b, off));

    let jedec = profile("JEDEC".into(), 0, 20, 30, None);
    let has_expo = b.len() >= 960 && b.get(832..836) == Some(b"EXPO");

    let mut profiles = Vec::new();
    // XMP 3.0: header "0C 4A" at 640, three 64-byte profiles from 704
    // (tCK at +5, tAA/tRCD/tRP/tRAS from +13, VDD code at +1). On modules
    // that also carry EXPO, the third XMP slot holds the EXPO block instead.
    if b.len() >= 896 && at(b, 640) == 0x0C && at(b, 641) == 0x4A {
        for i in 0..3 {
            let base = 704 + i * 64;
            if has_expo && base + 64 > 832 {
                break;
            }
            if valid_tck(base + 5) {
                profiles.push(profile(
                    format!("XMP {}", i + 1),
                    base,
                    5,
                    13,
                    Some(at(b, base + 1)),
                ));
            }
        }
    }
    // EXPO: "EXPO" at 832, enable bits at 837, two 40-byte profiles from 842
    // (VDD code at +0, tCK at +4, tAA/tRCD/tRP/tRAS from +6).
    if has_expo {
        let enabled = at(b, 837);
        for (i, mask) in [(0usize, 0x01u8), (1, 0x0E)] {
            let base = 842 + i * 40;
            if enabled & mask != 0 && valid_tck(base + 4) {
                profiles.push(profile(
                    format!("EXPO {}", i + 1),
                    base,
                    4,
                    6,
                    Some(at(b, base)),
                ));
            }
        }
    }

    SpdInfo {
        kind: "DDR5".into(),
        source: source.into(),
        capacity_bytes,
        module_type: module_type(at(b, 3) & 0x0F).map(str::to_string),
        manufacturer: jep106::manufacturer(at(b, 512), at(b, 513)).map(str::to_string),
        dram_manufacturer: jep106::manufacturer(at(b, 552), at(b, 553)).map(str::to_string),
        part_number: ascii(b, 521, 30),
        serial: serial(b, 517),
        manufactured: date(at(b, 515), at(b, 516)),
        ecc: (at(b, 235) >> 3) & 0x03 > 0,
        jedec: (jedec.mts > 0).then_some(jedec),
        profiles,
    }
}

/// DDR5 XMP/EXPO voltage code: bits 7:5 = volts, bits 4:0 = 50 mV steps.
fn voltage_mv(code: u8) -> Option<u32> {
    let mv = ((code >> 5) & 0x07) as u32 * 1000 + (code & 0x1F) as u32 * 50;
    (mv > 0).then_some(mv)
}

fn module_type(t: u8) -> Option<&'static str> {
    Some(match t {
        0x1 => "RDIMM",
        0x2 => "UDIMM",
        0x3 => "SO-DIMM",
        0x4 => "LRDIMM",
        0x5 => "Mini-RDIMM",
        0x6 => "Mini-UDIMM",
        0x8 => "72-bit SO-RDIMM",
        0x9 => "72-bit SO-UDIMM",
        0xA => "DDIMM",
        0xB => "Soldered",
        _ => return None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// DDR4-3600 UDIMM, 16 GiB (8 Gb x8, 2 ranks), JEDEC 2666 CL19,
    /// XMP 1: 3600 18-22-22-42, made by G.Skill in 2021 week 23.
    pub fn ddr4_sample() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[2] = 0x0C;
        b[3] = 0x02; // UDIMM
        b[4] = 0x45; // 8 Gb, 16 banks
        b[12] = 0x09; // x8, 2 ranks (bits 5:3 = 1)
        b[13] = 0x03; // 64-bit, no ECC
                      // JEDEC tCK 0.750 ns = 6 MTB + 0 fine → 2666
        b[18] = 6;
        // tAA 14.250 ns = 114 MTB → CL 19
        b[24] = 114;
        b[25] = 114;
        b[26] = 114;
        b[27] = 0x11; // upper nibbles of tRAS/tRC
        b[28] = 0x00; // tRAS = 256 MTB = 32 ns → 43 clocks
                      // Manufacturer G.Skill: bank 5 → 0x04, id 0xCD
        b[320] = 0x04;
        b[321] = 0xCD;
        b[323] = 0x21;
        b[324] = 0x23;
        b[325..329].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        b[329..349].copy_from_slice(b"F4-3600C18-16GTZN   ");
        // XMP 2.0, profile 1 enabled.
        b[384] = 0x0C;
        b[385] = 0x4A;
        b[386] = 0x01;
        b[387] = 0x20;
        // tCK 0.555 ns: 5 MTB (625) + fine -70 → 555 ps → 3603 → 3600
        b[396] = 5;
        b[431] = (-70i8) as u8;
        // tAA 10 ns = 80 MTB → CL 18 (10/0.555 = 18.02)
        b[401] = 80;
        // tRCD/tRP 12.2 ns = 98 MTB - 50 ps → 22
        b[402] = 98;
        b[429] = (-50i8) as u8;
        b[403] = 98;
        b[428] = (-50i8) as u8;
        // tRAS 23.25 ns = 186 MTB → 42 (23.25/0.555 = 41.9)
        b[404] = 0x00;
        b[405] = 186;
        b
    }

    /// DDR5-6000 UDIMM, 16 GiB (16 Gb x8, 1 rank), JEDEC 4800 CL40,
    /// EXPO 1: 6000 30-38-38-96 @ 1.35 V, no XMP.
    pub fn ddr5_expo_sample() -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        b[2] = 0x12;
        b[3] = 0x02;
        b[4] = 0x04; // 16 Gb, 1 die
        b[6] = 0x20; // x8
        b[234] = 0x00; // 1 rank, symmetric
        b[235] = 0x22; // 2 sub-channels, 32-bit each
        let put16 =
            |b: &mut Vec<u8>, off: usize, v: u16| b[off..off + 2].copy_from_slice(&v.to_le_bytes());
        put16(&mut b, 20, 416); // tCK 0.416 ns → 4800
        put16(&mut b, 30, 16_640); // tAA 16.64 ns → CL 40
        put16(&mut b, 32, 16_640);
        put16(&mut b, 34, 16_640);
        put16(&mut b, 36, 32_000); // tRAS 32 ns → 77
        b[512] = 0x04;
        b[513] = 0xCD; // G.Skill
        b[515] = 0x23;
        b[516] = 0x40;
        b[517..521].copy_from_slice(&[0xAB, 0xCD, 0x00, 0x01]);
        b[521..551].copy_from_slice(b"F5-6000J3038F16G              ");
        // EXPO block
        b[832..836].copy_from_slice(b"EXPO");
        b[836] = 0x10;
        b[837] = 0x01;
        let p = 842;
        b[p] = 0x27; // 1.35 V: 1 V (bits 7:5 = 1) + 7 × 50 mV
        put16(&mut b, p + 4, 333); // tCK 0.333 ns → 6006 → 6000
        put16(&mut b, p + 6, 10_000); // tAA 10 ns → 30
        put16(&mut b, p + 8, 12_654); // tRCD → 38
        put16(&mut b, p + 10, 12_654);
        put16(&mut b, p + 12, 31_900); // tRAS 31.9 ns → (31900+303)/333 = 96
        b
    }

    #[test]
    fn ddr4_with_xmp() {
        let s = decode(&ddr4_sample(), "0-0050").unwrap();
        assert_eq!(s.kind, "DDR4");
        assert_eq!(s.capacity_bytes, Some(16 * 1024 * 1024 * 1024));
        assert_eq!(s.module_type.as_deref(), Some("UDIMM"));
        assert_eq!(s.manufacturer.as_deref(), Some("G.Skill"));
        assert_eq!(s.part_number.as_deref(), Some("F4-3600C18-16GTZN"));
        assert_eq!(s.serial.as_deref(), Some("12345678"));
        assert_eq!(s.manufactured.as_deref(), Some("2021, week 23"));
        assert!(!s.ecc);
        let j = s.jedec.as_ref().unwrap();
        assert_eq!((j.mts, j.cl), (2666, 19));
        assert_eq!(s.profiles.len(), 1);
        let x = &s.profiles[0];
        assert_eq!(x.name, "XMP 1");
        assert_eq!((x.mts, x.cl, x.trcd, x.trp, x.tras), (3600, 18, 22, 22, 42));
    }

    #[test]
    fn ddr5_with_expo() {
        let s = decode(&ddr5_expo_sample(), "1-0051").unwrap();
        assert_eq!(s.kind, "DDR5");
        assert_eq!(s.capacity_bytes, Some(16 * 1024 * 1024 * 1024));
        assert_eq!(s.manufacturer.as_deref(), Some("G.Skill"));
        assert_eq!(s.part_number.as_deref(), Some("F5-6000J3038F16G"));
        let j = s.jedec.as_ref().unwrap();
        assert_eq!((j.mts, j.cl), (4800, 40));
        assert_eq!(s.profiles.len(), 1, "EXPO only, no XMP block");
        let e = &s.profiles[0];
        assert_eq!(e.name, "EXPO 1");
        assert_eq!((e.mts, e.cl, e.trcd, e.trp, e.tras), (6000, 30, 38, 38, 96));
        assert_eq!(e.vdd_mv, Some(1350));
    }

    #[test]
    fn unknown_or_short_dumps_are_rejected() {
        assert!(decode(&[0u8; 512], "x").is_none());
        let mut short = ddr4_sample();
        short.truncate(100);
        assert!(decode(&short, "x").is_none());
    }
}
