//! Fake /sys + /proc + /run tree for a desktop with a discrete GPU, a DP
//! monitor, an NVMe SSD, the Fathom USB stick, Ethernet and a laptop-style
//! battery. Uses real symlinks the way sysfs does, so path resolution
//! (drivers, NVMe → PCI, USB detection, boot stick) is exercised.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use fathom_core::root::Root;

fn put(base: &Path, rel: &str, body: impl AsRef<[u8]>) {
    let p = base.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

fn link(base: &Path, rel: &str, target: &str) {
    let p = base.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    symlink(target, p).unwrap();
}

/// Minimal valid EDID: "GSM" (LG), 3840x2160@60 (533.25 MHz, 3920x2222), 60x34 cm, name "LG ULTRAFINE".
fn edid() -> Vec<u8> {
    let mut b = vec![0u8; 128];
    b[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
    let c = |ch: u8| (ch - b'A' + 1) as u16;
    b[8..10].copy_from_slice(&((c(b'G') << 10) | (c(b'S') << 5) | c(b'M')).to_be_bytes());
    b[10..12].copy_from_slice(&0x5B09u16.to_le_bytes());
    b[17] = 32; // 2022
    b[18] = 1;
    b[19] = 4;
    b[21] = 60;
    b[22] = 34;
    let d = &mut b[54..72];
    d[0..2].copy_from_slice(&53325u16.to_le_bytes());
    d[2] = (3840 & 0xFF) as u8;
    d[3] = (80 & 0xFF) as u8;
    d[4] = ((3840 >> 8) << 4) as u8;
    d[5] = (2160 & 0xFF) as u8;
    d[6] = 62;
    d[7] = ((2160 >> 8) << 4) as u8;
    let d = &mut b[72..90];
    d[3] = 0xFC;
    d[5..18].copy_from_slice(b"LG ULTRAFINE\n");
    let sum: u32 = b[..127].iter().map(|&x| x as u32).sum();
    b[127] = ((256 - sum % 256) % 256) as u8;
    b
}

fn build(r: &Path) {
    // ID databases
    put(r, "usr/share/misc/pci.ids", "10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]\n\t\t1043 889d  ROG Strix GeForce RTX 4090\n144d  Samsung Electronics Co Ltd\n\ta80c  NVMe SSD Controller S4LV008[Pascal]\n8086  Intel Corporation\n\t125c  Ethernet Controller I226-V\nC 03  Display controller\n\t00  VGA compatible controller\nC 01  Mass storage controller\n\t08  Non-Volatile memory controller\n\t\t02  NVM Express\nC 02  Network controller\n\t00  Ethernet controller\n");
    put(
        r,
        "usr/share/misc/usb.ids",
        "0781  SanDisk Corp.\n\t5583  Ultra Fit\n",
    );
    put(
        r,
        "usr/share/hwdata/pnp.ids",
        "GSM\tGoldstar Company Ltd\nDEL\tDell Inc.\n",
    );

    // PCI: GPU (running x8 Gen3 in a x16 Gen4 slot), NVMe, Ethernet.
    let pci = |r: &Path,
               addr: &str,
               v: &str,
               d: &str,
               class: &str,
               drv: &str,
               cur: (&str, u8),
               max: (&str, u8)| {
        let dir = format!("sys/devices/pci0000:00/{addr}");
        put(r, &format!("{dir}/vendor"), format!("0x{v}\n"));
        put(r, &format!("{dir}/device"), format!("0x{d}\n"));
        put(r, &format!("{dir}/class"), format!("{class}\n"));
        put(
            r,
            &format!("{dir}/current_link_speed"),
            format!("{} GT/s PCIe\n", cur.0),
        );
        put(
            r,
            &format!("{dir}/current_link_width"),
            format!("{}\n", cur.1),
        );
        put(
            r,
            &format!("{dir}/max_link_speed"),
            format!("{} GT/s PCIe\n", max.0),
        );
        put(r, &format!("{dir}/max_link_width"), format!("{}\n", max.1));
        link(
            r,
            &format!("{dir}/driver"),
            &format!("../../../bus/pci/drivers/{drv}"),
        );
        link(
            r,
            &format!("sys/bus/pci/devices/{addr}"),
            &format!("../../../devices/pci0000:00/{addr}"),
        );
    };
    pci(
        r,
        "0000:01:00.0",
        "10de",
        "2684",
        "0x030000",
        "nouveau",
        ("8.0", 8),
        ("16.0", 16),
    );
    put(
        r,
        "sys/devices/pci0000:00/0000:01:00.0/subsystem_vendor",
        "0x1043\n",
    );
    put(
        r,
        "sys/devices/pci0000:00/0000:01:00.0/subsystem_device",
        "0x889d\n",
    );
    put(r, "sys/devices/pci0000:00/0000:01:00.0/boot_vga", "1\n");
    pci(
        r,
        "0000:04:00.0",
        "144d",
        "a80c",
        "0x010802",
        "nvme",
        ("16.0", 4),
        ("16.0", 4),
    );
    pci(
        r,
        "0000:05:00.0",
        "8086",
        "125c",
        "0x020000",
        "igc",
        ("5.0", 1),
        ("5.0", 1),
    );

    // Display on DP-1.
    put(r, "sys/class/drm/card0-DP-1/status", "connected\n");
    put(r, "sys/class/drm/card0-DP-1/edid", edid());
    put(
        r,
        "sys/class/drm/card0-DP-1/modes",
        "3840x2160\n3840x2160\n2560x1440\n",
    );
    put(r, "sys/class/drm/card0-HDMI-A-1/status", "disconnected\n");

    // NVMe: /sys/block/nvme0n1 -> namespace under controller nvme0 (PCI 04:00.0).
    let ctrl = "sys/devices/pci0000:00/0000:04:00.0/nvme/nvme0";
    put(
        r,
        &format!("{ctrl}/model"),
        "Samsung SSD 990 PRO 2TB                 \n",
    );
    put(r, &format!("{ctrl}/serial"), "S6Z2NJ0W123456\n");
    put(r, &format!("{ctrl}/firmware_rev"), "4B2QJXD7\n");
    link(r, &format!("{ctrl}/device"), "../../../0000:04:00.0");
    let ns = format!("{ctrl}/nvme0n1");
    put(r, &format!("{ns}/size"), "3907029168\n");
    put(r, &format!("{ns}/dev"), "259:0\n");
    put(r, &format!("{ns}/queue/rotational"), "0\n");
    put(r, &format!("{ns}/removable"), "0\n");
    link(r, &format!("{ns}/device"), "../../nvme0");
    put(r, &format!("{ns}/nvme0n1p1/partition"), "1\n");
    put(r, &format!("{ns}/nvme0n1p1/size"), "204800\n");
    put(r, &format!("{ns}/nvme0n1p1/dev"), "259:1\n");
    link(
        r,
        "sys/block/nvme0n1",
        "../devices/pci0000:00/0000:04:00.0/nvme/nvme0/nvme0n1",
    );
    put(r, "run/udev/data/b259:0", "E:ID_PART_TABLE_TYPE=gpt\n");
    put(
        r,
        "run/udev/data/b259:1",
        "E:ID_FS_TYPE=vfat\nE:ID_PART_ENTRY_TYPE=c12a7328-f81f-11d2-ba4b-00a0c93ec93b\n",
    );

    // USB stick sdb (the Fathom boot medium).
    let usbdev = "sys/devices/pci0000:00/0000:00:14.0/usb2/2-1";
    put(r, &format!("{usbdev}/idVendor"), "0781\n");
    put(r, &format!("{usbdev}/idProduct"), "5583\n");
    put(r, &format!("{usbdev}/bDeviceClass"), "00\n");
    put(r, &format!("{usbdev}/speed"), "5000\n");
    put(r, &format!("{usbdev}/version"), " 3.20\n");
    put(r, &format!("{usbdev}/2-1:1.0/bInterfaceClass"), "08\n");
    link(
        r,
        &format!("{usbdev}/2-1:1.0/driver"),
        "../../../../../../bus/usb/drivers/usb-storage",
    );
    link(
        r,
        "sys/bus/usb/devices/2-1",
        "../../../devices/pci0000:00/0000:00:14.0/usb2/2-1",
    );
    link(
        r,
        "sys/bus/usb/devices/2-1:1.0",
        "../../../devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0",
    );
    link(
        r,
        "sys/bus/usb/devices/usb2",
        "../../../devices/pci0000:00/0000:00:14.0/usb2",
    );
    let sdb = format!("{usbdev}/2-1:1.0/host6/block/sdb");
    put(r, &format!("{sdb}/size"), "62531584\n");
    put(r, &format!("{sdb}/dev"), "8:16\n");
    put(r, &format!("{sdb}/queue/rotational"), "1\n"); // USB bridges often lie
    put(r, &format!("{sdb}/removable"), "1\n");
    put(r, &format!("{sdb}/device/model"), "Ultra Fit       \n");
    put(r, &format!("{sdb}/sdb1/partition"), "1\n");
    put(r, &format!("{sdb}/sdb1/size"), "1331200\n");
    put(r, &format!("{sdb}/sdb1/dev"), "8:17\n");
    link(
        r,
        "sys/block/sdb",
        "../devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/block/sdb",
    );
    put(
        r,
        "run/udev/data/b8:17",
        "E:ID_FS_TYPE=vfat\nE:ID_FS_LABEL=FATHOM\nE:ID_PART_ENTRY_NAME=FATHOM\n",
    );
    put(
        r,
        "proc/mounts",
        "/dev/sdb1 /run/live/medium vfat ro 0 0\noverlay / overlay rw 0 0\n",
    );
    // A loop device must be ignored.
    put(r, "sys/block/loop0/size", "100\n");

    // Ethernet enp5s0 on PCI 05:00.0, link up at 2.5 Gb/s.
    let net = "sys/devices/pci0000:00/0000:05:00.0/net/enp5s0";
    put(r, &format!("{net}/type"), "1\n");
    put(r, &format!("{net}/address"), "a8:5e:45:12:34:56\n");
    put(r, &format!("{net}/operstate"), "up\n");
    put(r, &format!("{net}/speed"), "2500\n");
    link(r, &format!("{net}/device"), "../../../0000:05:00.0");
    link(
        r,
        "sys/class/net/enp5s0",
        "../../devices/pci0000:00/0000:05:00.0/net/enp5s0",
    );
    put(r, "sys/class/net/lo/type", "772\n");

    // Battery at 85% health, plus mains adapter; a mouse battery to ignore.
    let bat = "sys/class/power_supply/BAT0";
    put(r, &format!("{bat}/type"), "Battery\n");
    put(r, &format!("{bat}/energy_full_design"), "57000000\n");
    put(r, &format!("{bat}/energy_full"), "48450000\n");
    put(r, &format!("{bat}/capacity"), "80\n");
    put(r, &format!("{bat}/status"), "Discharging\n");
    put(r, &format!("{bat}/cycle_count"), "312\n");
    put(r, &format!("{bat}/technology"), "Li-ion\n");
    put(r, "sys/class/power_supply/AC/type", "Mains\n");
    put(r, "sys/class/power_supply/AC/online", "0\n");
    put(
        r,
        "sys/class/power_supply/hidpp_battery_0/type",
        "Battery\n",
    );
    put(
        r,
        "sys/class/power_supply/hidpp_battery_0/scope",
        "Device\n",
    );
}

#[test]
fn desktop_devices() {
    let dir = tempfile::tempdir().unwrap();
    build(dir.path());
    let s = fathom_core::snapshot_from(&Root::at(dir.path()));

    // PCI names and links
    assert_eq!(s.pci.len(), 3);
    let gpu_pci = s.pci.iter().find(|p| p.address == "0000:01:00.0").unwrap();
    assert_eq!(gpu_pci.name.as_deref(), Some("AD102 [GeForce RTX 4090]"));
    assert_eq!(gpu_pci.class.as_deref(), Some("VGA compatible controller"));
    assert_eq!(gpu_pci.driver.as_deref(), Some("nouveau"));

    // GPU: link downgrade visible, board name from subsystem, primary.
    assert_eq!(s.graphics.len(), 1);
    let g = &s.graphics[0];
    assert!(g.primary && !g.integrated);
    assert_eq!(g.board.as_deref(), Some("ROG Strix GeForce RTX 4090"));
    let l = g.link.as_ref().unwrap();
    assert_eq!(
        (l.gen, l.width, l.max_gen, l.max_width),
        (Some(3), Some(8), Some(4), Some(16))
    );

    // Display
    assert_eq!(s.displays.len(), 1, "disconnected HDMI ignored");
    let d = &s.displays[0];
    assert_eq!(d.connection, "DisplayPort");
    assert_eq!(d.name.as_deref(), Some("LG ULTRAFINE"));
    assert_eq!(d.manufacturer.as_deref(), Some("Goldstar Company Ltd"));
    assert_eq!((d.native_width, d.native_height), (Some(3840), Some(2160)));
    assert_eq!(
        d.modes,
        vec!["3840x2160", "2560x1440"],
        "duplicates collapsed"
    );
    assert_eq!(d.diagonal_in, Some(27.2)); // 60x34 cm = 27.15"

    // Storage: loop skipped, NVMe first, stick last and flagged.
    let names: Vec<_> = s.storage.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, vec!["nvme0n1", "sdb"]);
    let n = &s.storage[0];
    assert_eq!(n.interface, "NVMe");
    assert_eq!(n.media, "SSD");
    assert_eq!(n.model.as_deref(), Some("Samsung SSD 990 PRO 2TB"));
    assert_eq!(n.size_bytes, 3907029168 * 512);
    assert_eq!(n.partition_table.as_deref(), Some("GPT"));
    assert_eq!(n.partitions[0].kind.as_deref(), Some("EFI System"));
    let nl = n.link.as_ref().expect("NVMe link via controller -> PCI");
    assert_eq!((nl.gen, nl.width), (Some(4), Some(4)));
    let st = &s.storage[1];
    assert_eq!(st.interface, "USB");
    assert_eq!(st.media, "Flash");
    assert!(st.boot_medium && st.removable);
    assert_eq!(st.partitions[0].label.as_deref(), Some("FATHOM"));

    // USB device class via interface, driver from interface
    assert_eq!(s.usb.len(), 1, "root hub and interface entries skipped");
    let u = &s.usb[0];
    assert_eq!(u.name.as_deref(), Some("Ultra Fit"));
    assert_eq!(u.class.as_deref(), Some("Mass storage"));
    assert_eq!(u.driver.as_deref(), Some("usb-storage"));
    assert_eq!(u.speed_mbps, Some(5000.0));

    // Network
    assert_eq!(s.network.len(), 1, "lo skipped");
    let e = &s.network[0];
    assert_eq!(e.kind, "Ethernet");
    assert_eq!(e.name.as_deref(), Some("Ethernet Controller I226-V"));
    assert_eq!(e.driver.as_deref(), Some("igc"));
    assert_eq!(e.speed_mbps, Some(2500));

    // Power
    assert_eq!(s.power.ac_online, Some(false));
    assert_eq!(s.power.batteries.len(), 1, "peripheral battery skipped");
    let b = &s.power.batteries[0];
    assert_eq!(b.health_percent, Some(85.0));
    assert_eq!((b.design_wh, b.full_wh), (Some(57.0), Some(48.5)));
    assert_eq!(b.cycle_count, Some(312));

    // Unprivileged read: no SMBIOS table, so not privileged.
    assert!(!s.privileged);
}
