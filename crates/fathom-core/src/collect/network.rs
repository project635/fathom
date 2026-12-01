//! Network adapters from /sys/class/net (physical devices only).

use crate::collect::pci::driver_name;
use crate::model::{NetAdapter, PciDevice, UsbDevice};
use crate::root::Root;

const NET: &str = "/sys/class/net";

pub fn collect(root: &Root, pci: &[PciDevice], usb: &[UsbDevice]) -> Vec<NetAdapter> {
    root.list(NET)
        .into_iter()
        .filter(|n| n != "lo" && root.exists(&format!("{NET}/{n}/device")))
        .map(|iface| {
            let d = format!("{NET}/{iface}");
            let wifi =
                root.exists(&format!("{d}/wireless")) || root.exists(&format!("{d}/phy80211"));
            let kind = if wifi {
                "Wi-Fi"
            } else if root.value(&format!("{d}/type")).as_deref() == Some("1") {
                "Ethernet"
            } else {
                "Other"
            };
            // Resolve the device to its PCI address or USB port for a name.
            let real = std::fs::canonicalize(root.path(&format!("{d}/device")))
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let leaf = real.rsplit('/').next().unwrap_or("").to_string();
            let (bus, name) = if real.contains("/usb") {
                // Interface dir like "3-2:1.0" → device "3-2".
                let port = leaf.split(':').next().unwrap_or("");
                (
                    "USB",
                    usb.iter()
                        .find(|u| u.port == port)
                        .and_then(|u| u.name.clone()),
                )
            } else {
                (
                    "PCIe",
                    pci.iter()
                        .find(|p| p.address == leaf)
                        .and_then(|p| p.name.clone()),
                )
            };
            NetAdapter {
                kind: kind.into(),
                name,
                driver: driver_name(root, &format!("{d}/device")),
                mac: root
                    .value(&format!("{d}/address"))
                    .filter(|m| m != "00:00:00:00:00:00"),
                state: root.value(&format!("{d}/operstate")),
                // Reading `speed` fails while the link is down.
                speed_mbps: root
                    .value(&format!("{d}/speed"))
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|&s| s > 0)
                    .map(|s| s as u32),
                bus: Some(bus.into()),
                interface: iface,
            }
        })
        .collect()
}
