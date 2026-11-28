//! EDID 1.x base-block decoder (VESA E-EDID). Reads identity, size, the
//! native (preferred) mode and range limits. Extension blocks are ignored.

#[derive(Debug, Default, PartialEq)]
pub struct Edid {
    pub manufacturer_code: String,
    pub product_code: u16,
    pub serial_number: Option<u32>,
    pub serial_text: Option<String>,
    pub name: Option<String>,
    pub year: Option<u16>,
    pub version: String,
    /// Physical size in cm (width, height).
    pub size_cm: Option<(u32, u32)>,
    /// Preferred timing: (width, height, refresh Hz).
    pub native: Option<(u32, u32, f64)>,
    pub max_refresh_hz: Option<u32>,
}

const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

pub fn parse(b: &[u8]) -> Option<Edid> {
    if b.len() < 128 || b[..8] != HEADER {
        return None;
    }
    // Checksum: all 128 bytes sum to 0 mod 256. Bad checksums are common on
    // cheap KVMs and adapters, so decode anyway; identity bytes are usually fine.

    // Manufacturer: three 5-bit letters, big-endian, 1 = 'A'.
    let m = u16::from_be_bytes([b[8], b[9]]);
    let letter = |shift: u16| (((m >> shift) & 0x1F) as u8 + b'A' - 1) as char;
    let manufacturer_code: String = [letter(10), letter(5), letter(0)].iter().collect();

    let serial = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
    // Byte 17 is model year when byte 16 (week) is 0xFF, else manufacture year.
    let year = (b[17] > 0).then(|| 1990 + b[17] as u16);

    let mut e = Edid {
        manufacturer_code,
        product_code: u16::from_le_bytes([b[10], b[11]]),
        serial_number: (serial != 0 && serial != 0x01010101).then_some(serial),
        year,
        version: format!("{}.{}", b[18], b[19]),
        size_cm: (b[21] > 0 && b[22] > 0).then(|| (b[21] as u32, b[22] as u32)),
        ..Default::default()
    };

    for i in 0..4 {
        let d = &b[54 + i * 18..72 + i * 18];
        let pixel_clock = u16::from_le_bytes([d[0], d[1]]) as u32;
        if pixel_clock != 0 {
            // Detailed timing descriptor; the first is the preferred mode.
            if e.native.is_none() {
                let h_active = d[2] as u32 | ((d[4] as u32 & 0xF0) << 4);
                let h_blank = d[3] as u32 | ((d[4] as u32 & 0x0F) << 8);
                let v_active = d[5] as u32 | ((d[7] as u32 & 0xF0) << 4);
                let v_blank = d[6] as u32 | ((d[7] as u32 & 0x0F) << 8);
                let total = (h_active + h_blank) * (v_active + v_blank);
                if total > 0 {
                    let hz = pixel_clock as f64 * 10_000.0 / total as f64;
                    e.native = Some((h_active, v_active, (hz * 100.0).round() / 100.0));
                }
            }
            continue;
        }
        // Display descriptor: tag at byte 3, text in bytes 5..18.
        let text = || {
            let s: String = d[5..18]
                .iter()
                .take_while(|&&c| c != 0x0A)
                .map(|&c| c as char)
                .collect();
            let s = s.trim().to_string();
            (!s.is_empty()).then_some(s)
        };
        match d[3] {
            0xFC => e.name = text(),
            0xFF => e.serial_text = text(),
            0xFD => {
                // Range limits: byte 8 = max vertical rate; +255 offset flag in byte 4 bit 1.
                let offset = if d[4] & 0x02 != 0 { 255 } else { 0 };
                e.max_refresh_hz = Some(d[8] as u32 + offset);
            }
            _ => {}
        }
    }
    Some(e)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Build a valid EDID: "DEL" Dell, product 0xA0F2, 2560x1440@60 CVT-RB
    /// (241.5 MHz, 2720x1481 total), 60x34 cm, name "DELL S2721DGF",
    /// range limits up to 165 Hz, made 2021.
    pub fn sample() -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[..8].copy_from_slice(&HEADER);
        let code = |c: u8| (c - b'A' + 1) as u16;
        let m = (code(b'D') << 10) | (code(b'E') << 5) | code(b'L');
        b[8..10].copy_from_slice(&m.to_be_bytes());
        b[10..12].copy_from_slice(&0xA0F2u16.to_le_bytes());
        b[12..16].copy_from_slice(&0x4C4B3241u32.to_le_bytes());
        b[16] = 10;
        b[17] = 31; // 2021
        b[18] = 1;
        b[19] = 4;
        b[21] = 60;
        b[22] = 34;
        // DTD 1: 241.5 MHz, 2560 + 160 blank, 1440 + 41 blank.
        let d = &mut b[54..72];
        d[0..2].copy_from_slice(&24150u16.to_le_bytes());
        d[2] = (2560 & 0xFF) as u8;
        d[3] = (160 & 0xFF) as u8;
        d[4] = ((2560 >> 8) << 4) as u8; // h-active high nibble; h-blank 160 fits in 8 bits
        d[5] = (1440 & 0xFF) as u8;
        d[6] = 41;
        d[7] = ((1440 >> 8) << 4) as u8;
        // Name descriptor.
        let d = &mut b[72..90];
        d[3] = 0xFC;
        let name = b"DELL S2721DGF\n";
        d[5..5 + 13].copy_from_slice(&name[..13]);
        // Range limits: max 165 Hz.
        let d = &mut b[90..108];
        d[3] = 0xFD;
        d[8] = 165;
        // Serial text.
        let d = &mut b[108..126];
        d[3] = 0xFF;
        d[5..13].copy_from_slice(b"8KF2A12\n");
        let sum: u32 = b[..127].iter().map(|&x| x as u32).sum();
        b[127] = ((256 - sum % 256) % 256) as u8;
        b
    }

    #[test]
    fn decodes_identity_and_native_mode() {
        let e = parse(&sample()).unwrap();
        assert_eq!(e.manufacturer_code, "DEL");
        assert_eq!(e.product_code, 0xA0F2);
        assert_eq!(e.name.as_deref(), Some("DELL S2721DGF"));
        assert_eq!(e.serial_text.as_deref(), Some("8KF2A12"));
        assert_eq!(e.year, Some(2021));
        assert_eq!(e.version, "1.4");
        assert_eq!(e.size_cm, Some((60, 34)));
        let (w, h, hz) = e.native.unwrap();
        assert_eq!((w, h), (2560, 1440));
        assert!((hz - 59.95).abs() < 0.01, "got {hz}");
        assert_eq!(e.max_refresh_hz, Some(165));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(&[0u8; 128]).is_none());
        assert!(parse(&[0u8; 10]).is_none());
    }
}
