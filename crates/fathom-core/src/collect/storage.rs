//! Drives and partitions from /sys/block plus the udev database
//! (/run/udev/data), with optional SMART health via `smartctl --json`.

use std::collections::HashMap;
use std::path::Path;

use crate::collect::pci;
use crate::model::{DriveInfo, Note, PartitionInfo, SmartInfo};
use crate::root::Root;

const BLOCK: &str = "/sys/block";
/// Virtual or irrelevant block devices.
const SKIP: &[&str] = &["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd", "zd"];

pub fn collect(root: &Root, run_smart: bool, notes: &mut Vec<Note>) -> Vec<DriveInfo> {
    let boot_disk = boot_disk(root);
    let mut drives: Vec<DriveInfo> = root
        .list(BLOCK)
        .into_iter()
        .filter(|n| !SKIP.iter().any(|p| n.starts_with(p)))
        .filter_map(|name| drive(root, &name, boot_disk.as_deref()))
        .collect();

    if run_smart {
        for d in &mut drives {
            match smartctl(&d.name) {
                Ok(json) => d.smart = parse_smart(&json),
                Err(e) => notes.push(Note {
                    area: "storage".into(),
                    message: format!("SMART for {}: {e}", d.name),
                }),
            }
        }
    }
    // Internal drives first, the Fathom stick last.
    drives.sort_by_key(|d| (d.boot_medium, d.removable, d.name.clone()));
    drives
}

fn drive(root: &Root, name: &str, boot_disk: Option<&str>) -> Option<DriveInfo> {
    let base = format!("{BLOCK}/{name}");
    let sectors = root.u64(&format!("{base}/size"))?;
    if sectors == 0 {
        return None; // empty card reader slot
    }
    let udev = udev_props(root, &base);
    let real = std::fs::canonicalize(root.path(&base))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let interface = interface(name, &real, udev.get("ID_BUS").map(String::as_str));
    let rotational = root.value(&format!("{base}/queue/rotational")).as_deref() == Some("1");
    let removable =
        root.value(&format!("{base}/removable")).as_deref() == Some("1") || interface == "USB";
    let media = match interface.as_str() {
        "NVMe" => "SSD",
        "SD/eMMC" => "Flash",
        "USB" if !rotational || removable => "Flash",
        _ if rotational => "HDD",
        _ => "SSD",
    };

    // NVMe: the namespace's `device` is the controller, whose parent is PCI.
    let link = (interface == "NVMe")
        .then(|| {
            let ctrl = std::fs::canonicalize(root.path(&format!("{base}/device/device"))).ok()?;
            let addr = ctrl.file_name()?.to_string_lossy().into_owned();
            pci::link(root, &format!("/sys/bus/pci/devices/{addr}"))
        })
        .flatten();

    let partitions = root
        .list(&base)
        .into_iter()
        .filter(|p| p.starts_with(name) && root.exists(&format!("{base}/{p}/partition")))
        .map(|p| {
            let pb = format!("{base}/{p}");
            let u = udev_props(root, &pb);
            PartitionInfo {
                size_bytes: root.u64(&format!("{pb}/size")).unwrap_or(0) * 512,
                filesystem: u.get("ID_FS_TYPE").cloned(),
                label: u.get("ID_FS_LABEL").cloned(),
                kind: u
                    .get("ID_PART_ENTRY_NAME")
                    .cloned()
                    .filter(|n| !n.is_empty())
                    .or_else(|| {
                        u.get("ID_PART_ENTRY_TYPE")
                            .and_then(|t| part_type(t))
                            .map(str::to_string)
                    }),
                name: p,
            }
        })
        .collect();

    Some(DriveInfo {
        name: name.to_string(),
        model: root
            .value(&format!("{base}/device/model"))
            .or_else(|| udev.get("ID_MODEL").map(|m| m.replace('_', " "))),
        serial: root
            .value(&format!("{base}/device/serial"))
            .or_else(|| udev.get("ID_SERIAL_SHORT").cloned()),
        firmware: root
            .value(&format!("{base}/device/firmware_rev"))
            .or_else(|| root.value(&format!("{base}/device/rev"))),
        size_bytes: sectors * 512,
        media: media.into(),
        removable,
        boot_medium: boot_disk == Some(name),
        partition_table: udev.get("ID_PART_TABLE_TYPE").map(|t| t.to_uppercase()),
        partitions,
        link,
        smart: None,
        interface,
    })
}

fn interface(name: &str, real_path: &str, id_bus: Option<&str>) -> String {
    let s = if name.starts_with("nvme") {
        "NVMe"
    } else if real_path.contains("/usb") {
        "USB"
    } else if name.starts_with("mmcblk") {
        "SD/eMMC"
    } else if real_path.contains("/virtio") || name.starts_with("vd") {
        "Virtual"
    } else if real_path.contains("/ata") {
        "SATA"
    } else {
        match id_bus {
            Some("ata") => "SATA",
            Some("usb") => "USB",
            Some("scsi") => "SAS/SCSI",
            _ => "Other",
        }
    };
    s.to_string()
}

/// `E:KEY=value` lines from /run/udev/data/b<major>:<minor>.
fn udev_props(root: &Root, sys_dir: &str) -> HashMap<String, String> {
    let Some(dev) = root.value(&format!("{sys_dir}/dev")) else {
        return HashMap::new();
    };
    root.read(&format!("/run/udev/data/b{dev}"))
        .map(|t| {
            t.lines()
                .filter_map(|l| l.strip_prefix("E:")?.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Disk holding the live medium (e.g. "sdb"), from /proc/mounts.
fn boot_disk(root: &Root) -> Option<String> {
    let mounts = root.read("/proc/mounts").ok()?;
    let dev = mounts.lines().find_map(|l| {
        let mut f = l.split_whitespace();
        let (src, target) = (f.next()?, f.next()?);
        (target == "/run/live/medium").then(|| src.to_string())
    })?;
    let part = Path::new(&dev).file_name()?.to_string_lossy().into_owned();
    // Find the /sys/block entry that contains this partition.
    root.list(BLOCK)
        .into_iter()
        .find(|d| part.starts_with(d.as_str()) && root.exists(&format!("{BLOCK}/{d}/{part}")))
}

fn part_type(guid: &str) -> Option<&'static str> {
    Some(match guid.to_ascii_lowercase().as_str() {
        "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" => "EFI System",
        "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7" => "Basic data",
        "e3c9e316-0b5c-4db8-817d-f92df00215ae" => "Microsoft reserved",
        "de94bba4-06d1-4d40-a16a-bfd50179d6ac" => "Windows recovery",
        "0fc63daf-8483-4772-8e79-3d69d8477de4" => "Linux filesystem",
        "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f" => "Linux swap",
        "21686148-6449-6e6f-744e-656564454649" => "BIOS boot",
        "7c3457ef-0000-11aa-aa11-00306543ecac" => "Apple APFS",
        _ => return None,
    })
}

/// Run `smartctl -a -j /dev/<name>` with a 20 s limit. smartctl's exit code
/// is a bit mask of findings, so the JSON is used whenever it parses.
fn smartctl(name: &str) -> Result<serde_json::Value, String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut child = Command::new("smartctl")
        .args(["-a", "-j", &format!("/dev/{name}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run smartctl ({e})"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > Duration::from_secs(20) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("smartctl timed out".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|e| format!("unreadable smartctl output ({e})"))
}

/// Pull the fields Fathom shows out of smartctl's JSON (schema 1.x).
pub fn parse_smart(j: &serde_json::Value) -> Option<SmartInfo> {
    let u = |p: &str| j.pointer(p).and_then(|v| v.as_u64());
    let s = |p: &str| j.pointer(p).and_then(|v| v.as_str()).map(str::to_string);
    let nvme = "/nvme_smart_health_information_log";

    // ATA attribute raw values by ID.
    let attr = |id: u64| -> Option<u64> {
        j.pointer("/ata_smart_attributes/table")?
            .as_array()?
            .iter()
            .find(|a| a.get("id").and_then(|v| v.as_u64()) == Some(id))?
            .pointer("/raw/value")?
            .as_u64()
    };

    let info = SmartInfo {
        passed: j.pointer("/smart_status/passed").and_then(|v| v.as_bool()),
        temperature_c: j
            .pointer("/temperature/current")
            .and_then(|v| v.as_i64())
            .map(|t| t as i32),
        power_on_hours: u("/power_on_time/hours"),
        power_cycles: u("/power_cycle_count"),
        percent_used: u(&format!("{nvme}/percentage_used")).map(|v| v as u32),
        available_spare: u(&format!("{nvme}/available_spare")).map(|v| v as u32),
        spare_threshold: u(&format!("{nvme}/available_spare_threshold")).map(|v| v as u32),
        critical_warning: u(&format!("{nvme}/critical_warning")).map(|v| v as u32),
        media_errors: u(&format!("{nvme}/media_errors")),
        unsafe_shutdowns: u(&format!("{nvme}/unsafe_shutdowns")),
        // NVMe data units are 1000 × 512 bytes.
        data_written_bytes: u(&format!("{nvme}/data_units_written")).map(|n| n * 512_000),
        reallocated_sectors: attr(5),
        pending_sectors: attr(197),
        uncorrectable_sectors: attr(198),
        link_current: s("/interface_speed/current/string"),
        link_max: s("/interface_speed/max/string"),
        rpm: u("/rotation_rate").map(|r| r as u32).filter(|&r| r > 1),
    };
    // A device smartctl could not talk to yields an empty record: drop it.
    let any =
        info.passed.is_some() || info.temperature_c.is_some() || info.power_on_hours.is_some();
    any.then_some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvme_smart() {
        let j: serde_json::Value = serde_json::from_str(
            r#"{
              "device": {"name": "/dev/nvme0", "protocol": "NVMe"},
              "smart_status": {"passed": true, "nvme": {"value": 0}},
              "temperature": {"current": 38},
              "power_on_time": {"hours": 4211},
              "power_cycle_count": 902,
              "nvme_smart_health_information_log": {
                "critical_warning": 0, "temperature": 38, "available_spare": 100,
                "available_spare_threshold": 10, "percentage_used": 3,
                "data_units_read": 51234567, "data_units_written": 40000000,
                "power_cycles": 902, "power_on_hours": 4211,
                "unsafe_shutdowns": 41, "media_errors": 0
              }
            }"#,
        )
        .unwrap();
        let s = parse_smart(&j).unwrap();
        assert_eq!(s.passed, Some(true));
        assert_eq!(s.temperature_c, Some(38));
        assert_eq!(s.power_on_hours, Some(4211));
        assert_eq!(s.percent_used, Some(3));
        assert_eq!(s.available_spare, Some(100));
        assert_eq!((s.spare_threshold, s.critical_warning), (Some(10), Some(0)));
        assert_eq!(s.data_written_bytes, Some(40_000_000 * 512_000));
        assert_eq!(s.unsafe_shutdowns, Some(41));
        assert_eq!(s.reallocated_sectors, None);
    }

    #[test]
    fn sata_hdd_smart() {
        let j: serde_json::Value = serde_json::from_str(
            r#"{
              "smart_status": {"passed": false},
              "temperature": {"current": 44},
              "power_on_time": {"hours": 39001},
              "rotation_rate": 7200,
              "interface_speed": {"max": {"string": "6.0 Gb/s"}, "current": {"string": "3.0 Gb/s"}},
              "ata_smart_attributes": {"table": [
                {"id": 5, "name": "Reallocated_Sector_Ct", "raw": {"value": 112}},
                {"id": 197, "name": "Current_Pending_Sector", "raw": {"value": 8}},
                {"id": 198, "name": "Offline_Uncorrectable", "raw": {"value": 8}}
              ]}
            }"#,
        )
        .unwrap();
        let s = parse_smart(&j).unwrap();
        assert_eq!(s.passed, Some(false));
        assert_eq!(
            (
                s.reallocated_sectors,
                s.pending_sectors,
                s.uncorrectable_sectors
            ),
            (Some(112), Some(8), Some(8))
        );
        assert_eq!(s.rpm, Some(7200));
        assert_eq!(s.link_current.as_deref(), Some("3.0 Gb/s"));
    }

    #[test]
    fn unreachable_device_is_none() {
        let j: serde_json::Value =
            serde_json::from_str(r#"{"smartctl": {"exit_status": 2}}"#).unwrap();
        assert!(parse_smart(&j).is_none());
    }

    #[test]
    fn interfaces() {
        assert_eq!(
            interface(
                "nvme0n1",
                "/sys/devices/pci0000:00/0000:00:01.1/0000:01:00.0/nvme/nvme0/nvme0n1",
                None
            ),
            "NVMe"
        );
        assert_eq!(
            interface(
                "sda",
                "/sys/devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0/block/sda",
                None
            ),
            "SATA"
        );
        assert_eq!(interface("sdb", "/sys/devices/pci0000:00/0000:00:14.0/usb2/2-3/2-3:1.0/host6/target6:0:0/6:0:0:0/block/sdb", None), "USB");
        assert_eq!(
            interface("mmcblk0", "/sys/devices/platform/mmc/mmcblk0", None),
            "SD/eMMC"
        );
    }
}
