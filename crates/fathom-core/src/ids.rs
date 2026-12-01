//! Name lookups from the hwdata ID databases (pci.ids, usb.ids, pnp.ids).
//!
//! The files are plain text and shipped in the image by the hwdata, pci.ids
//! and usb.ids packages. Missing files simply mean no names, never an error.

use std::collections::HashMap;

use crate::root::Root;

/// Vendor/device/subsystem/class names from a pci.ids- or usb.ids-format file.
#[derive(Debug, Default)]
pub struct IdDb {
    vendors: HashMap<u16, String>,
    devices: HashMap<(u16, u16), String>,
    subsystems: HashMap<(u16, u16, u16, u16), String>,
    classes: HashMap<u8, String>,
    subclasses: HashMap<(u8, u8), String>,
    prog_ifs: HashMap<(u8, u8, u8), String>,
}

const PCI_IDS: &[&str] = &["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"];
const USB_IDS: &[&str] = &["/usr/share/misc/usb.ids", "/usr/share/hwdata/usb.ids"];
const PNP_IDS: &[&str] = &["/usr/share/hwdata/pnp.ids", "/usr/share/misc/pnp.ids"];

fn first_readable(root: &Root, paths: &[&str]) -> Option<String> {
    paths.iter().find_map(|p| root.read(p).ok())
}

impl IdDb {
    pub fn pci(root: &Root) -> Self {
        first_readable(root, PCI_IDS)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn usb(root: &Root) -> Self {
        first_readable(root, USB_IDS)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    /// Parse the shared pci.ids/usb.ids layout:
    ///   vvvv  Vendor
    ///   \tdddd  Device
    ///   \t\tssss ssss  Subsystem          (pci.ids only)
    ///   C cc  Class / \tss  Subclass / \t\tpp  Prog-if
    /// usb.ids also has other sections (AT, HID, L …) that end the device
    /// list; they are skipped.
    pub fn parse(text: &str) -> Self {
        let mut db = Self::default();
        let mut vendor: Option<u16> = None;
        let mut device: Option<u16> = None;
        let mut class: Option<u8> = None;
        let mut subclass: Option<u8> = None;
        // Inside a section we do not use (usb.ids "AT", "HID"…): skip lines.
        let mut skipping = false;

        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let tabs = line.bytes().take_while(|&b| b == b'\t').count();
            let body = &line[tabs..];
            let (key, name) = match body.split_once("  ") {
                Some((k, n)) => (k.trim(), n.trim().to_string()),
                None => continue,
            };

            if tabs == 0 {
                vendor = None;
                device = None;
                class = None;
                subclass = None;
                skipping = false;
                if let Some(c) = key.strip_prefix("C ") {
                    class = u8::from_str_radix(c.trim(), 16).ok();
                    if let Some(c) = class {
                        db.classes.insert(c, name);
                    }
                } else if let Ok(v) = u16::from_str_radix(key, 16) {
                    if key.len() == 4 {
                        vendor = Some(v);
                        db.vendors.insert(v, name);
                    }
                } else {
                    skipping = true;
                }
                continue;
            }
            if skipping {
                continue;
            }

            match (tabs, vendor, class) {
                (1, Some(v), _) => {
                    if let Ok(d) = u16::from_str_radix(key, 16) {
                        device = Some(d);
                        db.devices.insert((v, d), name);
                    }
                }
                (2, Some(v), _) => {
                    let mut it = key.split_whitespace();
                    if let (Some(d), Some(sv), Some(sd)) = (device, it.next(), it.next()) {
                        if let (Ok(sv), Ok(sd)) =
                            (u16::from_str_radix(sv, 16), u16::from_str_radix(sd, 16))
                        {
                            db.subsystems.insert((v, d, sv, sd), name);
                        }
                    }
                }
                (1, None, Some(c)) => {
                    if let Ok(sc) = u8::from_str_radix(key, 16) {
                        subclass = Some(sc);
                        db.subclasses.insert((c, sc), name);
                    }
                }
                (2, None, Some(c)) => {
                    if let (Some(sc), Ok(pi)) = (subclass, u8::from_str_radix(key, 16)) {
                        db.prog_ifs.insert((c, sc, pi), name);
                    }
                }
                _ => {}
            }
        }
        db
    }

    pub fn vendor(&self, v: u16) -> Option<&str> {
        self.vendors.get(&v).map(String::as_str)
    }

    pub fn device(&self, v: u16, d: u16) -> Option<&str> {
        self.devices.get(&(v, d)).map(String::as_str)
    }

    pub fn subsystem(&self, v: u16, d: u16, sv: u16, sd: u16) -> Option<&str> {
        self.subsystems.get(&(v, d, sv, sd)).map(String::as_str)
    }

    /// Most specific class name available for a 24-bit PCI class code.
    pub fn class(&self, code: u32) -> Option<&str> {
        let (c, s, p) = ((code >> 16) as u8, (code >> 8) as u8, code as u8);
        self.prog_ifs
            .get(&(c, s, p))
            .filter(|_| p != 0)
            .or_else(|| self.subclasses.get(&(c, s)))
            .or_else(|| self.classes.get(&c))
            .map(String::as_str)
    }
}

/// Monitor manufacturer names keyed by 3-letter PNP code ("DEL" → "Dell Inc.").
pub fn pnp_vendors(root: &Root) -> HashMap<String, String> {
    first_readable(root, PNP_IDS)
        .map(|t| {
            t.lines()
                .filter_map(|l| {
                    let (code, name) = l.split_once('\t')?;
                    (code.len() == 3).then(|| (code.to_string(), name.trim().to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# comment
10de  NVIDIA Corporation
\t2684  AD102 [GeForce RTX 4090]
\t\t1043 889d  ROG Strix GeForce RTX 4090
8086  Intel Corporation
\t1533  I210 Gigabit Network Connection
C 03  Display controller
\t00  VGA compatible controller
\t\t00  VGA controller
C 01  Mass storage controller
\t08  Non-Volatile memory controller
\t\t02  NVM Express
";

    #[test]
    fn pci_names() {
        let db = IdDb::parse(SAMPLE);
        assert_eq!(db.vendor(0x10de), Some("NVIDIA Corporation"));
        assert_eq!(db.device(0x10de, 0x2684), Some("AD102 [GeForce RTX 4090]"));
        assert_eq!(
            db.subsystem(0x10de, 0x2684, 0x1043, 0x889d),
            Some("ROG Strix GeForce RTX 4090")
        );
        // prog-if 00 falls back to the subclass name
        assert_eq!(db.class(0x030000), Some("VGA compatible controller"));
        assert_eq!(db.class(0x010802), Some("NVM Express"));
        assert_eq!(db.class(0x019900), Some("Mass storage controller"));
    }

    #[test]
    fn usb_sections_are_skipped() {
        let usb =
            "046d  Logitech, Inc.\n\tc52b  Unifying Receiver\nHID 01  Usage page\n\t01  Pointer\n";
        let db = IdDb::parse(usb);
        assert_eq!(db.device(0x046d, 0xc52b), Some("Unifying Receiver"));
        assert_eq!(db.vendors.len(), 1);
    }
}
