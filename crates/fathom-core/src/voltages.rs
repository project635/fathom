//! Motherboard voltages: names and scaling for the Super I/O chip's inputs.
//!
//! The kernel drivers (nct6775, it87…) report each voltage input as the chip
//! sees it. The 12 V and 5 V rails reach the chip through a resistor divider
//! on the board, and which input carries which rail is the board maker's
//! choice, so the raw value of "in4" means nothing until the board is known.
//!
//! Board layouts come from LibreHardwareMonitor (`voltage_boards.rs`, generated
//! by tools/port-lhm-voltages.py, MPL-2.0). LHM works on the chip's unscaled
//! 8 mV reading, while Linux already doubles the inputs the chip measures
//! through an internal divider; `apply` undoes that first, then LHM's own
//! formula applies unchanged.
//!
//! Boards without a layout: the inputs the chip itself defines (3VCC, 3VSB,
//! VBAT, AVCC on NCT6779 and newer) are still named; every other input stays
//! raw and is marked unscaled, so nothing is shown as a rail it may not be.

use crate::model::{Sensor, SensorKind};

pub use crate::voltage_boards::BOARDS;

/// Which chips a layout applies to, and how Linux scales their inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// NCT6771F/NCT6776F (LHM GetNuvotonConfigurationF): Linux "nct6775"/"nct6776".
    Nct6775Family,
    /// NCT6779D, NCT679xD (LHM GetNuvotonConfigurationD): Linux "nct6779", "nct679x".
    Nct6779Plus,
}

impl Family {
    pub fn of(chip: &str) -> Option<Family> {
        match chip {
            "nct6775" | "nct6776" => Some(Family::Nct6775Family),
            "nct6779" | "nct6791" | "nct6792" | "nct6793" | "nct6795" | "nct6796" | "nct6797"
            | "nct6798" | "nct6799" => Some(Family::Nct6779Plus),
            _ => None,
        }
    }
}

/// Linux's scale for input `n` of `chip`, in the kernel's units (8 mV × factor
/// × 100): 800 = reported as read, 1600 = doubled by the driver. Copied from
/// drivers/hwmon/nct6775-core.c (scale_in, scale_in_6798).
fn kernel_scale(chip: &str, n: usize) -> f64 {
    const SCALE_IN: [u16; 15] = [
        800, 800, 1600, 1600, 800, 800, 800, 1600, 1600, 800, 800, 800, 800, 800, 800,
    ];
    const SCALE_IN_6798: [u16; 18] = [
        800, 800, 1600, 1600, 800, 800, 800, 1600, 1600, 1600, 1600, 1600, 800, 800, 800, 800,
        1600, 800,
    ];
    let table: &[u16] = if matches!(chip, "nct6798" | "nct6799") {
        &SCALE_IN_6798
    } else {
        &SCALE_IN
    };
    f64::from(table.get(n).copied().unwrap_or(800))
}

/// One voltage input on a known board, in LibreHardwareMonitor's terms.
#[derive(Debug, Clone, Copy)]
pub struct Rail {
    /// Input number (`in{input}_input`; the same order in LHM and Linux).
    pub input: u8,
    pub name: &'static str,
    /// LHM: voltage = value + (value − vf) × ri / rf, on the unscaled reading.
    pub ri: f64,
    pub rf: f64,
    pub vf: f64,
    /// Expected value for the tolerance check; None for rails that vary by
    /// design (CPU core, DRAM set by XMP/EXPO, SoC) or have a floor instead.
    pub nominal: Option<f64>,
}

impl Rail {
    pub const fn lhm(
        input: u8,
        name: &'static str,
        ri: f64,
        rf: f64,
        vf: f64,
        nominal: Option<f64>,
    ) -> Rail {
        Rail {
            input,
            name,
            ri,
            rf,
            vf,
            nominal,
        }
    }
    fn apply(&self, raw: f64) -> f64 {
        if self.rf == 0.0 {
            raw
        } else {
            raw + (raw - self.vf) * self.ri / self.rf
        }
    }
}

/// Voltage layout of one board family.
#[derive(Debug, Clone, Copy)]
pub struct Board {
    /// DMI board vendor prefixes, lower case ("asustek", "asus ").
    pub vendors: &'static [&'static str],
    /// DMI board names this layout fits, matched exactly (case-insensitive).
    pub products: &'static [&'static str],
    pub family: Family,
    pub rails: &'static [Rail],
}

/// Inputs every NCT6779-or-newer chip measures internally (kernel comment
/// for scale_in_6798: "CPUVC, IN1, AVSB, 3VCC, IN0, IN8, IN4, 3VSB, VBAT…"),
/// through the chip's own ×2 divider, so they are right on any board. In
/// LHM's terms that divider is Ri = Rf (×2 on the unscaled reading), which
/// gives back exactly the value Linux reports.
static CHIP_RAILS: &[Rail] = &[
    Rail::lhm(2, "AVCC", 1.0, 1.0, 0.0, Some(3.3)),
    Rail::lhm(3, "+3.3V", 1.0, 1.0, 0.0, Some(3.3)),
    Rail::lhm(7, "+3.3V standby", 1.0, 1.0, 0.0, Some(3.3)),
    Rail::lhm(8, CMOS_BATTERY, 1.0, 1.0, 0.0, None),
];

/// Chips whose voltage inputs depend on the board (Super I/O). Inputs of
/// other chips (GPUs, laptops, nct6683/nct6687 on MSI) are named and scaled
/// by their drivers already.
pub fn is_board_chip(chip: &str) -> bool {
    ["nct6", "it8", "w83", "f71", "f81"]
        .iter()
        .any(|p| chip.starts_with(p))
        && !chip.starts_with("nct6683")
        && !chip.starts_with("nct6687")
}

/// The layout for this board and chip, if Fathom knows it.
pub fn board_for(
    table: &'static [Board],
    vendor: &str,
    product: &str,
    chip: &str,
) -> Option<&'static Board> {
    let v = vendor.trim().to_ascii_lowercase();
    let p = product.trim();
    let family = Family::of(chip)?;
    table.iter().find(|b| {
        b.family == family
            && b.vendors.iter().any(|x| v.starts_with(x))
            && b.products.iter().any(|x| x.eq_ignore_ascii_case(p))
    })
}

/// Name and scale a chip's voltage sensors in place (see the module notes).
pub fn apply(sensors: &mut [Sensor], board: Option<&Board>) {
    for s in sensors
        .iter_mut()
        .filter(|s| s.kind == SensorKind::Voltage && is_board_chip(&s.chip))
    {
        let input =
            s.id.rsplit('/')
                .next()
                .and_then(|stem| stem.strip_prefix("in"))
                .and_then(|n| n.parse::<u8>().ok());
        let rails: &[Rail] = match board {
            Some(b) => b.rails,
            None if Family::of(&s.chip) == Some(Family::Nct6779Plus) => CHIP_RAILS,
            None => &[],
        };
        match input.and_then(|i| rails.iter().find(|r| r.input == i)) {
            Some(r) => {
                let scale = 800.0 / kernel_scale(&s.chip, usize::from(r.input));
                let to_rail = |linux: f64| r.apply(linux * scale);
                s.value = (to_rail(s.value) * 1000.0).round() / 1000.0;
                s.max = s.max.map(to_rail);
                s.crit = s.crit.map(to_rail);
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

/// LibreHardwareMonitor's rail names in Fathom's words, with the nominal
/// value; None for its unscaled "Voltage #n" inputs. Same mapping as
/// tools/port-lhm-voltages.py uses for the stick's table.
pub fn lhm_rail(name: &str) -> Option<(String, Option<f64>)> {
    if name.starts_with("Voltage #") || name.starts_with('#') {
        return None;
    }
    let k = name.to_ascii_lowercase().replace(' ', "");
    let label = match k.as_str() {
        "vcore" | "cpuvcore" | "cpucore" => "CPU core".to_string(),
        "cmosbattery" | "vbat" | "vbattery" | "battery" => CMOS_BATTERY.to_string(),
        "+3vstandby" | "3vsb" | "+3.3vstandby" | "3vstandby" | "+3vsb" | "+3.3vsb" => "+3.3V standby".to_string(),
        "+5vstandby" | "5vsb" | "+5vsb" => "+5V standby".to_string(),
        _ => name.to_string(),
    };
    let nominal = match label.as_str() {
        "+12V" => Some(12.0),
        "+5V" | "+5V standby" => Some(5.0),
        "+3.3V" | "+3.3V standby" | "AVCC" | "AVSB" | "3VCC" => Some(3.3),
        _ => None,
    };
    Some((label, nominal))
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

    /// ROG STRIX X670E-E (NCT6799D): LHM's layout through Linux's scaling.
    #[test]
    fn x670e_rails_from_linux_readings() {
        let b = board_for(
            BOARDS,
            "ASUSTeK COMPUTER INC.",
            "ROG STRIX X670E-E GAMING WIFI",
            "nct6799",
        )
        .expect("in the table");
        // Linux readings (V): +5V input 1.008 as read; +3.3V input doubled by
        // the driver to 3.344; +12V input 1.008 as read; VBAT doubled.
        let mut s = vec![
            volt("nct6799", 1, 1.008),
            volt("nct6799", 3, 3.344),
            volt("nct6799", 4, 1.008),
            volt("nct6799", 8, 3.12),
            volt("nct6799", 0, 1.21),
        ];
        apply(&mut s, Some(b));
        let get = |l: &str| s.iter().find(|x| x.label == l).map(|x| x.value);
        assert_eq!(get("+5V"), Some(5.04)); // 1.008 + 1.008 × 4/1
        assert_eq!(get("+3.3V"), Some(3.344)); // LHM ×2 on the undoubled 1.672
        assert_eq!(get("+12V"), Some(12.096)); // 1.008 × 12
        assert_eq!(get(CMOS_BATTERY), Some(3.12));
        // LHM flags this board's Vcore numbers as wrong: left raw, marked.
        let vcore = s.iter().find(|x| x.id.ends_with("in0")).unwrap();
        assert!(vcore.unscaled && vcore.value == 1.21);
    }

    #[test]
    fn unknown_nct_board_names_the_chip_rails_only() {
        assert!(board_for(BOARDS, "ASUSTeK COMPUTER INC.", "NO SUCH BOARD", "nct6799").is_none());
        let mut s = vec![
            volt("nct6798", 3, 3.36),
            volt("nct6798", 8, 3.04),
            volt("nct6798", 4, 1.0),
        ];
        apply(&mut s, None);
        assert_eq!(
            (s[0].label.as_str(), s[0].value, s[0].nominal),
            ("+3.3V", 3.36, Some(3.3))
        );
        assert_eq!(s[1].label, CMOS_BATTERY);
        assert!(s[2].unscaled && s[2].label == "Voltage input 4");
    }

    #[test]
    fn drivers_that_scale_themselves_are_left_alone() {
        let mut s = vec![
            volt("amdgpu", 0, 0.9),
            volt("nct6687", 1, 12.1),
            volt("it8689", 4, 1.0),
        ];
        apply(&mut s, None);
        assert!(!s[0].unscaled && !s[1].unscaled);
        // ITE chips: no layouts yet, so raw and marked.
        assert!(s[2].unscaled);
    }

    #[test]
    fn vf_formula_matches_lhm() {
        // LHM: value + (value − vf) × ri / rf.
        let r = Rail::lhm(0, "x", 10.0, 2.0, 0.5, None);
        assert!((r.apply(1.0) - (1.0 + 0.5 * 5.0)).abs() < 1e-12);
    }

    #[test]
    fn the_generated_table_is_sane() {
        assert!(BOARDS.len() > 50);
        for b in BOARDS {
            assert!(
                !b.vendors.is_empty() && !b.products.is_empty(),
                "{:?}",
                b.products
            );
            for r in b.rails {
                assert!(
                    r.input < 18 && r.rf != 0.0,
                    "{} in {:?}",
                    r.name,
                    b.products
                );
            }
        }
    }
}
