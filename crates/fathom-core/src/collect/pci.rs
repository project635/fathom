//! PCI devices from /sys/bus/pci/devices, named via pci.ids, with PCIe link
//! state (current vs maximum generation and lane width).

use crate::ids::IdDb;
use crate::model::{PciDevice, PciLink};
use crate::root::Root;

const PCI: &str = "/sys/bus/pci/devices";

pub fn collect(root: &Root, ids: &IdDb) -> Vec<PciDevice> {
    root.list(PCI)
        .into_iter()
        .filter_map(|addr| device(root, ids, &addr))
        .collect()
}

pub fn device(root: &Root, ids: &IdDb, addr: &str) -> Option<PciDevice> {
    let d = format!("{PCI}/{addr}");
    let hex = |f: &str| -> Option<u32> {
        let v = root.value(&format!("{d}/{f}"))?;
        u32::from_str_radix(v.trim_start_matches("0x"), 16).ok()
    };
    let vendor = hex("vendor")? as u16;
    let device = hex("device")? as u16;
    let class = hex("class").unwrap_or(0);
    let sub = match (hex("subsystem_vendor"), hex("subsystem_device")) {
        (Some(sv), Some(sd)) if sv != 0 => Some((sv as u16, sd as u16)),
        _ => None,
    };

    Some(PciDevice {
        address: addr.to_string(),
        vendor_id: format!("{vendor:04x}"),
        device_id: format!("{device:04x}"),
        subsystem: sub.map(|(sv, sd)| {
            ids.subsystem(vendor, device, sv, sd)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{sv:04x}:{sd:04x}"))
        }),
        vendor: ids.vendor(vendor).map(str::to_string),
        name: ids.device(vendor, device).map(str::to_string),
        class: ids.class(class).map(str::to_string),
        class_code: format!("0x{class:06x}"),
        driver: driver_name(root, &d),
        link: link(root, &d),
    })
}

/// Basename of the `driver` symlink, if a driver is bound.
pub fn driver_name(root: &Root, dev_dir: &str) -> Option<String> {
    std::fs::read_link(root.path(&format!("{dev_dir}/driver")))
        .ok()?
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

/// PCIe link state. Absent for conventional PCI / integrated devices.
pub fn link(root: &Root, dev_dir: &str) -> Option<PciLink> {
    let read = |f: &str| root.value(&format!("{dev_dir}/{f}"));
    let l = PciLink {
        gen: read("current_link_speed").and_then(|s| speed_to_gen(&s)),
        width: read("current_link_width")
            .and_then(|w| w.parse().ok())
            .filter(|&w| w > 0),
        max_gen: read("max_link_speed").and_then(|s| speed_to_gen(&s)),
        max_width: read("max_link_width")
            .and_then(|w| w.parse().ok())
            .filter(|&w| w > 0),
    };
    (l.gen.is_some() || l.max_gen.is_some()).then_some(l)
}

/// "16.0 GT/s PCIe" → 4. Unknown or "Unknown" → None.
pub fn speed_to_gen(s: &str) -> Option<u8> {
    let gts: f64 = s.split_whitespace().next()?.parse().ok()?;
    Some(match gts {
        x if x < 3.0 => 1,
        x if x < 6.0 => 2,
        x if x < 10.0 => 3,
        x if x < 20.0 => 4,
        x if x < 40.0 => 5,
        x if x < 80.0 => 6,
        _ => 7,
    })
}

#[cfg(test)]
mod tests {
    use super::speed_to_gen;

    #[test]
    fn gens() {
        assert_eq!(speed_to_gen("2.5 GT/s PCIe"), Some(1));
        assert_eq!(speed_to_gen("8.0 GT/s PCIe"), Some(3));
        assert_eq!(speed_to_gen("16.0 GT/s PCIe"), Some(4));
        assert_eq!(speed_to_gen("32.0 GT/s PCIe"), Some(5));
        assert_eq!(speed_to_gen("64.0 GT/s PCIe"), Some(6));
        assert_eq!(speed_to_gen("Unknown"), None);
    }
}
