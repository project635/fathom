//! Batteries and mains adapters from /sys/class/power_supply.

use crate::model::{BatteryInfo, PowerInfo};
use crate::root::Root;

const PS: &str = "/sys/class/power_supply";

pub fn collect(root: &Root) -> PowerInfo {
    let mut info = PowerInfo::default();
    for name in root.list(PS) {
        let d = format!("{PS}/{name}");
        let v = |f: &str| root.value(&format!("{d}/{f}"));
        let n = |f: &str| root.u64(&format!("{d}/{f}"));
        match v("type").as_deref() {
            Some("Mains") => {
                let online = v("online").as_deref() == Some("1");
                info.ac_online = Some(info.ac_online.unwrap_or(false) || online);
            }
            // Peripheral batteries (mice, headsets) report scope "Device".
            Some("Battery") if v("scope").as_deref() != Some("Device") => {
                // Prefer energy (µWh); fall back to charge (µAh) × design voltage (µV).
                let volts = n("voltage_min_design").map(|uv| uv as f64 / 1e6);
                let wh = |energy: &str, charge: &str| -> Option<f64> {
                    n(energy)
                        .map(|uwh| uwh as f64 / 1e6)
                        .or_else(|| Some(n(charge)? as f64 / 1e6 * volts?))
                        .filter(|&w| w > 0.0)
                };
                let design = wh("energy_full_design", "charge_full_design");
                let full = wh("energy_full", "charge_full");
                info.batteries.push(BatteryInfo {
                    manufacturer: v("manufacturer"),
                    model: v("model_name"),
                    technology: v("technology"),
                    status: v("status"),
                    charge_percent: n("capacity").map(|c| c as u32),
                    health_percent: match (full, design) {
                        (Some(f), Some(d)) => Some((f / d * 1000.0).round() / 10.0),
                        _ => None,
                    },
                    design_wh: design.map(round1),
                    full_wh: full.map(round1),
                    cycle_count: n("cycle_count").map(|c| c as u32).filter(|&c| c > 0),
                    name,
                });
            }
            _ => {}
        }
    }
    info
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
