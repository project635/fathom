//! USB devices from /sys/bus/usb/devices (devices only; interfaces such as
//! "1-2:1.0" and root hubs are skipped), named via usb.ids.

use crate::collect::pci::driver_name;
use crate::ids::IdDb;
use crate::model::UsbDevice;
use crate::root::Root;

const USB: &str = "/sys/bus/usb/devices";

pub fn collect(root: &Root, ids: &IdDb) -> Vec<UsbDevice> {
    let mut out: Vec<UsbDevice> = root
        .list(USB)
        .into_iter()
        // "usb1" are root hubs; "1-2:1.0" are interfaces.
        .filter(|n| !n.starts_with("usb") && !n.contains(':'))
        .filter_map(|port| device(root, ids, &port))
        .collect();
    out.sort_by_key(|d| natural(&d.port));
    out
}

fn device(root: &Root, ids: &IdDb, port: &str) -> Option<UsbDevice> {
    let d = format!("{USB}/{port}");
    let v = root.value(&format!("{d}/idVendor"))?;
    let p = root.value(&format!("{d}/idProduct"))?;
    let (vid, pid) = (
        u16::from_str_radix(&v, 16).ok()?,
        u16::from_str_radix(&p, 16).ok()?,
    );

    // Device class 00 means "defined per interface": use the first interface.
    let mut class = root
        .value(&format!("{d}/bDeviceClass"))
        .and_then(|c| u8::from_str_radix(&c, 16).ok())
        .unwrap_or(0);
    let mut iface_driver = None;
    if class == 0 {
        if let Some(iface) = root
            .list(&d)
            .into_iter()
            .find(|n| n.starts_with(&format!("{port}:")))
        {
            let i = format!("{d}/{iface}");
            class = root
                .value(&format!("{i}/bInterfaceClass"))
                .and_then(|c| u8::from_str_radix(&c, 16).ok())
                .unwrap_or(0);
            iface_driver = driver_name(root, &i);
        }
    }

    Some(UsbDevice {
        port: port.to_string(),
        vendor_id: v.clone(),
        product_id: p.clone(),
        // The ID database is usually better than what devices report about
        // themselves, but fall back to the device's own strings.
        vendor: ids
            .vendor(vid)
            .map(str::to_string)
            .or_else(|| root.value(&format!("{d}/manufacturer"))),
        name: ids
            .device(vid, pid)
            .map(str::to_string)
            .or_else(|| root.value(&format!("{d}/product"))),
        class: class_name(class).map(str::to_string),
        speed_mbps: root
            .value(&format!("{d}/speed"))
            .and_then(|s| s.parse().ok()),
        version: root.value(&format!("{d}/version")),
        driver: iface_driver.or_else(|| driver_name(root, &d)),
    })
}

/// USB base class names (usb.org defined class codes).
pub fn class_name(c: u8) -> Option<&'static str> {
    Some(match c {
        0x01 => "Audio",
        0x02 => "Communications",
        0x03 => "Human interface (keyboard, mouse…)",
        0x05 => "Physical",
        0x06 => "Imaging",
        0x07 => "Printer",
        0x08 => "Mass storage",
        0x09 => "Hub",
        0x0a => "Communications data",
        0x0b => "Smart card",
        0x0d => "Content security",
        0x0e => "Video",
        0x0f => "Personal healthcare",
        0x10 => "Audio/video",
        0x11 => "Billboard",
        0x12 => "USB-C bridge",
        0xdc => "Diagnostic",
        0xe0 => "Wireless (Bluetooth…)",
        0xef => "Miscellaneous",
        0xfe => "Application specific",
        0xff => "Vendor specific",
        _ => return None,
    })
}

/// Sort key so "3-10" comes after "3-2".
fn natural(port: &str) -> Vec<u32> {
    port.split(['-', '.'])
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}
