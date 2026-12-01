//! Graphics adapters: PCI display-class devices enriched with DRM data.

use crate::model::{GpuInfo, PciDevice};
use crate::root::Root;

pub fn collect(root: &Root, pci: &[PciDevice]) -> Vec<GpuInfo> {
    let mut gpus: Vec<GpuInfo> = pci
        .iter()
        .filter(|d| d.class_code.starts_with("0x03"))
        .map(|d| {
            let dir = format!("/sys/bus/pci/devices/{}", d.address);
            let name = d.name.clone();
            GpuInfo {
                address: d.address.clone(),
                vendor: d.vendor.clone(),
                board: d.subsystem.clone().filter(|s| !s.contains(':')),
                driver: d.driver.clone(),
                // amdgpu reports dedicated VRAM; other drivers do not expose it here.
                vram_bytes: root
                    .u64(&format!("{dir}/mem_info_vram_total"))
                    .filter(|&b| b > 0),
                primary: root.value(&format!("{dir}/boot_vga")).as_deref() == Some("1"),
                integrated: is_integrated(&d.vendor_id, name.as_deref().unwrap_or("")),
                link: d.link.clone(),
                name,
            }
        })
        .collect();
    // Boot GPU first, then discrete before integrated.
    gpus.sort_by_key(|g| (!g.primary, g.integrated));
    gpus
}

/// Best-effort integrated/discrete split from vendor and pci.ids name.
/// Intel: everything except Arc. AMD: everything except discrete families.
fn is_integrated(vendor_id: &str, name: &str) -> bool {
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match vendor_id {
        "8086" => !has(&["Arc", "DG2", "Alchemist", "Battlemage", "BMG"]),
        "1002" => !has(&[
            "Navi",
            "Radeon RX",
            "Radeon Pro",
            "Polaris",
            "Ellesmere",
            "Baffin",
            "Lexa",
            "Vega 10",
            "Vega 20",
            "Fiji",
            "Hawaii",
            "Tahiti",
            "Instinct",
        ]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::is_integrated;

    #[test]
    fn integrated_split() {
        assert!(is_integrated(
            "8086",
            "Raptor Lake-S GT1 [UHD Graphics 770]"
        ));
        assert!(!is_integrated("8086", "DG2 [Arc A770]"));
        assert!(is_integrated("1002", "Granite Ridge [Radeon Graphics]"));
        assert!(!is_integrated(
            "1002",
            "Navi 31 [Radeon RX 7900 XT/7900 XTX/7900M]"
        ));
        assert!(!is_integrated("10de", "AD102 [GeForce RTX 4090]"));
    }
}
