//! Motherboard voltages: names and scaling for the Super I/O chip's inputs.
//!
//! The kernel drivers (nct6775, it87, w83627ehf, f71882fg…) report each
//! voltage input as the chip sees it. The 12 V and 5 V rails reach the chip
//! through a resistor divider on the board, and which input carries which rail
//! is the board maker's choice, so the raw value of "in4" means nothing until
//! the board is known. A `Board` entry says, for one board family and chip:
//! input N is "+12V", divided by Ri/Rf, nominally 12 V.
//!
//! Boards without an entry keep their raw inputs, marked unscaled, so nothing
//! is hidden and nothing is shown as a rail voltage it may not be.

use crate::model::{Sensor, SensorKind};

/// One voltage input on a known board.
#[derive(Debug, Clone, Copy)]
pub struct Rail {
    /// hwmon input number (`in{input}_input`).
    pub input: u8,
    pub name: &'static str,
    /// Divider resistors: rail = raw × (ri + rf) / rf + offset.
    /// ri = 0 means the input is not divided (rf is then ignored).
    pub ri: f64,
    pub rf: f64,
    pub offset: f64,
    /// Expected value for the tolerance check; None for rails that vary
    /// by design (CPU core, DRAM set by XMP/EXPO, SoC).
    pub nominal: Option<f64>,
}

impl Rail {
    /// Undivided input with a fixed nominal value.
    pub const fn direct(input: u8, name: &'static str, nominal: Option<f64>) -> Rail {
        Rail { input, name, ri: 0.0, rf: 1.0, offset: 0.0, nominal }
    }
    /// Input behind an Ri/Rf divider.
    pub const fn divided(input: u8, name: &'static str, ri: f64, rf: f64, nominal: Option<f64>) -> Rail {
        Rail { input, name, ri, rf, offset: 0.0, nominal }
    }
    fn scale(&self, raw: f64) -> f64 {
        let v = if self.ri == 0.0 { raw } else { raw * (self.ri + self.rf) / self.rf };
        v + self.offset
    }
}

/// Voltage layout of one board family.
#[derive(Debug, Clone, Copy)]
pub struct Board {
    /// DMI board vendor, matched case-insensitively as a prefix
    /// ("ASUSTeK COMPUTER INC.", "Micro-Star International Co., Ltd.").
    pub vendor: &'static str,
    /// DMI board names this layout fits, matched exactly (case-insensitive).
    pub products: &'static [&'static str],
    /// hwmon chip name the layout is for ("nct6798").
    pub chip: &'static str,
    pub rails: &'static [Rail],
}

/// Known boards. Each entry must come from a documented source (the board
/// maker's tool, the chip datasheet, or an open-source sensor project's
/// verified table) and say which in a comment.
pub static BOARDS: &[Board] = &[];

/// Chips whose voltage inputs depend on the board (Super I/O). Inputs of
/// other chips (GPUs, laptops, nct6687 on MSI) are named and scaled by
/// their drivers already.
pub fn is_board_chip(chip: &str) -> bool {
    ["nct6", "it8", "w83", "f71", "f81"].iter().any(|p| chip.starts_with(p))
        && !chip.starts_with("nct6683")
        && !chip.starts_with("nct6687")
}

/// The layout for this board and chip, if Fathom knows it.
pub fn board_for(table: &'static [Board], vendor: &str, product: &str, chip: &str) -> Option<&'static Board> {
    let v = vendor.trim().to_ascii_lowercase();
    let p = product.trim().to_ascii_lowercase();
    table.iter().find(|b| {
        v.starts_with(&b.vendor.to_ascii_lowercase())
            && chip == b.chip
            && b.products.iter().any(|x| x.eq_ignore_ascii_case(&p))
    })
}

/// Name and scale a chip's voltage sensors in place. With a layout, listed
/// inputs get their rail name, scaled value and nominal; unlisted inputs
/// stay raw and are marked unscaled. Without one, every voltage of a board
/// chip is marked unscaled.
pub fn apply(sensors: &mut [Sensor], board: Option<&Board>) {
    for s in sensors.iter_mut().filter(|s| s.kind == SensorKind::Voltage && is_board_chip(&s.chip)) {
        let input = s.id.rsplit('/').next().and_then(|stem| stem.strip_prefix("in")).and_then(|n| n.parse::<u8>().ok());
        let rail = board.and_then(|b| input.and_then(|i| b.rails.iter().find(|r| r.input == i)));
        match rail {
            Some(r) => {
                s.value = (r.scale(s.value) * 1000.0).round() / 1000.0;
                s.max = s.max.map(|m| r.scale(m));
                s.crit = s.crit.map(|c| r.scale(c));
                s.label = r.name.to_string();
                s.labelled = true;
                s.nominal = r.nominal;
                s.unscaled = false;
            }
            None => {
                s.unscaled = true;
                if !s.labelled {
                    s.label = format!("Voltage input {}", input.unwrap_or(0));
                }
            }
        }
    }
}

/// How far a rail is from its nominal value, in percent (signed).
pub fn deviation_pct(s: &Sensor) -> Option<f64> {
    let n = s.nominal?;
    (n > 0.0).then(|| (s.value - n) / n * 100.0)
}

/// ATX allows ±5% on the +12 V, +5 V and +3.3 V rails (±10% on −12 V).
pub const ATX_TOLERANCE_PCT: f64 = 5.0;

/// Rail name used for the coin cell (VBAT); it has a floor, not a tolerance.
pub const CMOS_BATTERY: &str = "CMOS battery";
/// A CR2032 reads about 3.0–3.3 V new; below this it is close to flat.
pub const CMOS_BATTERY_LOW_V: f64 = 2.8;

#[cfg(test)]
mod tests {
    use super::*;

    static TEST: &[Board] = &[Board {
        vendor: "ASUSTeK",
        products: &["TEST BOARD-E"],
        chip: "nct6798",
        rails: &[
            Rail::direct(0, "CPU core", None),
            Rail::divided(1, "+5V", 4.0, 1.0, Some(5.0)),
            Rail::divided(4, "+12V", 11.0, 1.0, Some(12.0)),
            Rail::direct(7, "+3.3V standby", Some(3.3)),
        ],
    }];

    fn volt(chip: &str, input: u8, v: f64) -> Sensor {
        Sensor {
            id: format!("{chip}:Motherboard/in{input}"),
            device: "Motherboard".into(),
            label: format!("Voltage input {input}"),
            kind: SensorKind::Voltage,
            value: v,
            chip: chip.into(),
            ..Default::default()
        }
    }

    #[test]
    fn known_board_is_named_and_scaled() {
        let b = board_for(TEST, "ASUSTeK COMPUTER INC.", "test board-e", "nct6798");
        assert!(b.is_some());
        let mut s = vec![volt("nct6798", 0, 1.21), volt("nct6798", 1, 1.008), volt("nct6798", 4, 1.0), volt("nct6798", 9, 0.9)];
        apply(&mut s, b);
        assert_eq!((s[0].label.as_str(), s[0].value, s[0].nominal), ("CPU core", 1.21, None));
        assert_eq!((s[1].label.as_str(), s[1].value), ("+5V", 5.04));
        assert_eq!((s[2].label.as_str(), s[2].value, s[2].nominal), ("+12V", 12.0, Some(12.0)));
        assert!(!s[2].unscaled && s[2].labelled);
        // Not in the table: kept raw and marked.
        assert!(s[3].unscaled);
        assert_eq!(s[3].value, 0.9);
        assert!((deviation_pct(&s[1]).unwrap() - 0.8).abs() < 1e-9);
    }

    #[test]
    fn unknown_board_is_marked_unscaled() {
        assert!(board_for(TEST, "ASUSTeK COMPUTER INC.", "OTHER BOARD", "nct6798").is_none());
        assert!(board_for(TEST, "Gigabyte", "TEST BOARD-E", "nct6798").is_none());
        let mut s = vec![volt("nct6798", 4, 1.0), volt("amdgpu", 0, 0.9), volt("nct6687", 1, 12.1)];
        apply(&mut s, None);
        assert!(s[0].unscaled);
        // GPUs and MSI's nct6687 are scaled by their drivers.
        assert!(!s[1].unscaled && !s[2].unscaled);
    }
}
