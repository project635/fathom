//! Machine, board and BIOS identity from the kernel's SMBIOS export
//! (`/sys/class/dmi/id`). Most fields are world-readable; serial numbers and
//! the UUID are root-only, so they appear only in privileged reads.

use crate::model::SystemInfo;
use crate::root::Root;

const DMI: &str = "/sys/class/dmi/id";

pub fn collect(root: &Root) -> SystemInfo {
    let f = |name: &str| root.value(&format!("{DMI}/{name}"));
    SystemInfo {
        manufacturer: f("sys_vendor"),
        product: f("product_name"),
        version: f("product_version"),
        family: f("product_family"),
        chassis: root
            .u64(&format!("{DMI}/chassis_type"))
            .and_then(|n| chassis_name(n as u8))
            .map(str::to_string),
        board_vendor: f("board_vendor"),
        board_name: f("board_name"),
        board_version: f("board_version"),
        bios_vendor: f("bios_vendor"),
        bios_version: f("bios_version"),
        bios_date: f("bios_date"),
        serial: f("product_serial"),
        uuid: f("product_uuid"),
        board_serial: f("board_serial"),
    }
}

/// SMBIOS 3.x chassis types (DSP0134, table 17). Unknown/Other return `None`.
pub fn chassis_name(t: u8) -> Option<&'static str> {
    Some(match t & 0x7f {
        3 => "Desktop",
        4 => "Low-profile desktop",
        5 => "Pizza box",
        6 => "Mini tower",
        7 => "Tower",
        8 => "Portable",
        9 => "Laptop",
        10 => "Notebook",
        11 => "Handheld",
        12 => "Docking station",
        13 => "All-in-one",
        14 => "Sub-notebook",
        15 => "Space-saving",
        16 => "Lunch box",
        17 => "Main server chassis",
        23 => "Rack mount",
        24 => "Sealed-case PC",
        30 => "Tablet",
        31 => "Convertible",
        32 => "Detachable",
        33 => "IoT gateway",
        34 => "Embedded PC",
        35 => "Mini PC",
        36 => "Stick PC",
        _ => return None,
    })
}
