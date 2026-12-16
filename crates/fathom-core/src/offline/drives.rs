//! The drives of the PC the stick booted: partitions, what is on them, and
//! mounting them for the Drives panel, the terminal and Hivewright.
//!
//! Mounting and unlocking need root, so they run in `fathom-drives`, a small
//! root helper the app calls through sudo (allowed for exactly that program).
//! Windows partitions mount read-only by default. Changes are allowed only on
//! request, and never while Windows is hibernated or shut down with Fast
//! Startup: writing then would be lost, or damage the files, when Windows
//! resumes. BitLocker drives unlock with their recovery key (or password).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// Mount points: /run/fathom-drives/mnt/<kernel name> (not under fathomd's
/// runtime folder, which systemd removes when fathomd restarts).
pub const MNT_DIR: &str = "/run/fathom-drives/mnt";
/// BitLocker volumes open as /dev/mapper/fathom-<kernel name>.
pub const MAPPER_PREFIX: &str = "fathom-";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum WinState {
    /// Shut down normally: changes are allowed (on request).
    Ready,
    /// Hibernated, or shut down with Fast Startup: read-only.
    Hibernated,
    /// BitLocker, not unlocked yet.
    Locked,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Partition {
    /// Kernel name, e.g. nvme0n1p3.
    pub name: String,
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
    /// ntfs, vfat, exfat, ext4, BitLocker…
    pub fstype: Option<String>,
    pub label: Option<String>,
    pub uuid: Option<String>,
    /// GPT partition name (e.g. "Basic data partition").
    pub part_label: Option<String>,
    /// EFI System, Microsoft reserved, Windows recovery…
    pub role: Option<String>,
    /// Where it is mounted now.
    pub mount: Option<String>,
    pub writable: bool,
    /// BitLocker: the unlocked volume (/dev/mapper/…), when open.
    pub unlocked_as: Option<String>,
    /// Windows found on it (or on its unlocked volume).
    pub windows: Option<String>,
    pub win_state: Option<WinState>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Disk {
    pub name: String,
    pub path: String,
    pub model: Option<String>,
    #[ts(type = "number")]
    pub size: u64,
    /// nvme, sata, usb…
    pub transport: Option<String>,
    pub removable: bool,
    /// The Fathom stick itself (never offered for changes).
    pub is_stick: bool,
    pub partitions: Vec<Partition>,
}

/// GPT type GUIDs worth naming.
fn role(parttype: &str) -> Option<&'static str> {
    match parttype.to_ascii_lowercase().as_str() {
        "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" => Some("EFI System"),
        "e3c9e316-0b5c-4db8-817d-f92df00215ae" => Some("Microsoft reserved"),
        "de94bba4-06d1-4d40-a16a-bfd50179d6ac" => Some("Windows recovery"),
        "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7" => Some("Basic data"),
        "0fc63daf-8483-4772-8e79-3d69d8477de4" => Some("Linux filesystem"),
        "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f" => Some("Linux swap"),
        "0x7" => Some("NTFS/exFAT (MBR)"),
        "0xef" => Some("EFI System (MBR)"),
        "0x27" => Some("Windows recovery (MBR)"),
        _ => None,
    }
}

fn s(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(|x| x.trim().to_string()).filter(|x| !x.is_empty())
}

fn flag(v: &serde_json::Value, k: &str) -> bool {
    match v.get(k) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(x)) => x == "1",
        Some(serde_json::Value::Number(n)) => n.as_u64() == Some(1),
        _ => false,
    }
}

fn num(v: &serde_json::Value, k: &str) -> u64 {
    match v.get(k) {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(x)) => x.parse().unwrap_or(0),
        _ => 0,
    }
}

pub const LSBLK_ARGS: [&str; 5] = ["-J", "-b", "-l", "-o", "NAME,KNAME,PATH,SIZE,TYPE,FSTYPE,LABEL,UUID,PARTTYPE,PARTLABEL,MODEL,TRAN,RM,RO,MOUNTPOINT,PKNAME"];

/// Disks and partitions from `lsblk` JSON (flat list). `stick` names the
/// Fathom stick's disk. Device-mapper volumes are folded into the partition
/// they unlock.
pub fn parse_lsblk(json: &str, stick: Option<&str>) -> Vec<Disk> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let rows = v.get("blockdevices").and_then(|b| b.as_array()).cloned().unwrap_or_default();
    let mut disks: Vec<Disk> = rows
        .iter()
        .filter(|r| s(r, "type").as_deref() == Some("disk") && num(r, "size") > 0)
        .filter(|r| !s(r, "kname").unwrap_or_default().starts_with("zram"))
        .map(|r| {
            let name = s(r, "kname").unwrap_or_default();
            Disk {
                is_stick: stick == Some(name.as_str()),
                path: s(r, "path").unwrap_or_else(|| format!("/dev/{name}")),
                model: s(r, "model"),
                size: num(r, "size"),
                transport: s(r, "tran"),
                removable: flag(r, "rm"),
                partitions: Vec::new(),
                name,
            }
        })
        .collect();
    for r in rows.iter().filter(|r| s(r, "type").as_deref() == Some("part")) {
        let Some(parent) = s(r, "pkname") else { continue };
        let Some(d) = disks.iter_mut().find(|d| d.name == parent) else { continue };
        let name = s(r, "kname").unwrap_or_default();
        let fstype = s(r, "fstype");
        let mut p = Partition {
            path: s(r, "path").unwrap_or_else(|| format!("/dev/{name}")),
            size: num(r, "size"),
            label: s(r, "label"),
            uuid: s(r, "uuid"),
            part_label: s(r, "partlabel"),
            role: s(r, "parttype").and_then(|t| role(&t)).map(String::from),
            mount: s(r, "mountpoint"),
            writable: false,
            unlocked_as: None,
            windows: None,
            win_state: (fstype.as_deref() == Some("BitLocker")).then_some(WinState::Locked),
            fstype,
            name: name.clone(),
        };
        // An unlocked BitLocker volume is a "crypt" row whose parent is this partition.
        if let Some(c) = rows.iter().find(|c| s(c, "type").as_deref() == Some("crypt") && s(c, "pkname").as_deref() == Some(name.as_str())) {
            p.unlocked_as = s(c, "path");
            p.mount = s(c, "mountpoint").or(p.mount);
            if let Some(ft) = s(c, "fstype") {
                p.fstype = Some(format!("BitLocker ({ft})"));
            }
            p.win_state = None;
        }
        d.partitions.push(p);
    }
    disks
}

/// The disk the Fathom stick booted from (holds FATHOM-DATA or the live medium).
pub fn stick_disk(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let rows = v.get("blockdevices")?.as_array()?.clone();
    rows.iter()
        .find(|r| {
            s(r, "label").as_deref() == Some("FATHOM-DATA") || matches!(s(r, "mountpoint").as_deref(), Some("/run/live/medium") | Some("/var/lib/fathom/data"))
        })
        .and_then(|r| s(r, "pkname"))
}

/// Size of hiberfil.sys's header that ntfs-3g reads.
const HIBERFILE_HEADER: usize = 4096;

/// Windows will resume from its hibernation file: hibernated, or shut down
/// with Fast Startup. The same test ntfs-3g uses before mounting read-write
/// (ntfs_volume_check_hiberfile in libntfs-3g/volume.c), so Fathom never
/// blocks a drive that ntfs-3g itself would open for changes:
/// - no hiberfil.sys: not hibernated;
/// - header starts with "hibr" or "HIBR": hibernated;
/// - shorter than its 4 KB header, or unreadable: treated as hibernated;
/// - anything else is not. That includes "wake", which Windows writes after
///   it has resumed, and zeros after a full shutdown. (Fathom 1.5.0 and
///   earlier also counted "wake" and so wrongly blocked changes.)
pub fn hibernated(mount: &Path) -> bool {
    let Some(p) = super::windows::find_ci(mount, "hiberfil.sys") else { return false };
    let mut header = vec![0u8; HIBERFILE_HEADER];
    use std::io::Read as _;
    match std::fs::File::open(&p).and_then(|mut f| f.read_exact(&mut header)) {
        Ok(()) => header.starts_with(b"hibr") || header.starts_with(b"HIBR"),
        Err(_) => true,
    }
}

/// A partition name the helper will act on: plain kernel names only.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 32 && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn mount_point(name: &str) -> PathBuf {
    Path::new(MNT_DIR).join(name)
}

// --- Calls from the app (unprivileged): run the root helper through sudo -------------

/// Path of the root helper on the image.
pub const HELPER: &str = "/usr/bin/fathom-drives";

/// Run `fathom-drives` as root. `stdin` carries a BitLocker key (never an argument).
pub fn helper(args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("sudo");
    cmd.arg("-n").arg(HELPER).args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().map_err(|e| format!("Could not run the drive helper: {e}"))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        use std::io::Write as _;
        let _ = pipe.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        // The helper prints {"error": "..."} on failure.
        let msg = serde_json::from_str::<serde_json::Value>(&stdout)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
            .unwrap_or_else(|| String::from_utf8_lossy(&out.stderr).trim().to_string());
        Err(if msg.is_empty() { "The drive helper failed.".into() } else { msg })
    }
}

pub fn list() -> Result<Vec<Disk>, String> {
    serde_json::from_str(&helper(&["list"], None)?).map_err(|e| e.to_string())
}

/// Mount a partition (read-only unless `write`). Returns the mount point.
pub fn mount(name: &str, write: bool) -> Result<String, String> {
    let out = helper(&["mount", name, if write { "rw" } else { "ro" }], None)?;
    serde_json::from_str::<String>(&out).map_err(|e| e.to_string())
}

pub fn unmount(name: &str) -> Result<(), String> {
    helper(&["unmount", name], None).map(|_| ())
}

/// Unlock a BitLocker partition with its recovery key or password.
pub fn unlock(name: &str, key: &str) -> Result<(), String> {
    helper(&["unlock", name], Some(key)).map(|_| ())
}

pub fn lock(name: &str) -> Result<(), String> {
    helper(&["lock", name], None).map(|_| ())
}

/// A BitLocker recovery key as cryptsetup wants it: 8 groups of 6 digits
/// separated by dashes. Anything else is passed as a password.
pub fn normalize_key(input: &str) -> String {
    let digits: String = input.chars().filter(|c| c.is_ascii_digit()).collect();
    let only_digits_and_seps = input.chars().all(|c| c.is_ascii_digit() || c == '-' || c.is_whitespace());
    if digits.len() == 48 && only_digits_and_seps {
        digits.as_bytes().chunks(6).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect::<Vec<_>>().join("-")
    } else {
        input.trim_end_matches(['\n', '\r']).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LSBLK: &str = r#"{"blockdevices":[
      {"name":"nvme0n1","kname":"nvme0n1","path":"/dev/nvme0n1","size":1000204886016,"type":"disk","fstype":null,"label":null,"uuid":null,"parttype":null,"partlabel":null,"model":"Samsung SSD 990 PRO 1TB","tran":"nvme","rm":false,"ro":false,"mountpoint":null,"pkname":null},
      {"name":"nvme0n1p1","kname":"nvme0n1p1","path":"/dev/nvme0n1p1","size":104857600,"type":"part","fstype":"vfat","label":null,"uuid":"A1B2-C3D4","parttype":"c12a7328-f81f-11d2-ba4b-00a0c93ec93b","partlabel":"EFI system partition","model":null,"tran":"nvme","rm":false,"ro":false,"mountpoint":null,"pkname":"nvme0n1"},
      {"name":"nvme0n1p2","kname":"nvme0n1p2","path":"/dev/nvme0n1p2","size":16777216,"type":"part","fstype":null,"label":null,"uuid":null,"parttype":"e3c9e316-0b5c-4db8-817d-f92df00215ae","partlabel":"Microsoft reserved partition","model":null,"tran":"nvme","rm":false,"ro":false,"mountpoint":null,"pkname":"nvme0n1"},
      {"name":"nvme0n1p3","kname":"nvme0n1p3","path":"/dev/nvme0n1p3","size":998000000000,"type":"part","fstype":"BitLocker","label":null,"uuid":null,"parttype":"ebd0a0a2-b9e5-4433-87c0-68b6b72699c7","partlabel":"Basic data partition","model":null,"tran":"nvme","rm":false,"ro":false,"mountpoint":null,"pkname":"nvme0n1"},
      {"name":"sda","kname":"sda","path":"/dev/sda","size":2000398934016,"type":"disk","fstype":null,"label":null,"uuid":null,"parttype":null,"partlabel":null,"model":"ST2000DM008","tran":"sata","rm":"0","ro":"0","mountpoint":null,"pkname":null},
      {"name":"sda1","kname":"sda1","path":"/dev/sda1","size":2000397795328,"type":"part","fstype":"ntfs","label":"Games","uuid":"0123456789ABCDEF","parttype":"ebd0a0a2-b9e5-4433-87c0-68b6b72699c7","partlabel":null,"model":null,"tran":"sata","rm":"0","ro":"0","mountpoint":"/run/fathom-drives/mnt/sda1","pkname":"sda"},
      {"name":"sdb","kname":"sdb","path":"/dev/sdb","size":64023257088,"type":"disk","fstype":null,"label":null,"uuid":null,"parttype":null,"partlabel":null,"model":"Ultra","tran":"usb","rm":true,"ro":false,"mountpoint":null,"pkname":null},
      {"name":"sdb1","kname":"sdb1","path":"/dev/sdb1","size":4000000000,"type":"part","fstype":"iso9660","label":"FATHOM","uuid":null,"parttype":null,"partlabel":null,"model":null,"tran":"usb","rm":true,"ro":false,"mountpoint":"/run/live/medium","pkname":"sdb"},
      {"name":"sdb3","kname":"sdb3","path":"/dev/sdb3","size":60000000000,"type":"part","fstype":"exfat","label":"FATHOM-DATA","uuid":null,"parttype":null,"partlabel":null,"model":null,"tran":"usb","rm":true,"ro":false,"mountpoint":"/var/lib/fathom/data","pkname":"sdb"},
      {"name":"zram0","kname":"zram0","path":"/dev/zram0","size":1000,"type":"disk","fstype":null,"label":null,"uuid":null,"parttype":null,"partlabel":null,"model":null,"tran":null,"rm":false,"ro":false,"mountpoint":"[SWAP]","pkname":null}
    ]}"#;

    #[test]
    fn disks_partitions_roles_and_the_stick() {
        let stick = stick_disk(LSBLK);
        assert_eq!(stick.as_deref(), Some("sdb"));
        let d = parse_lsblk(LSBLK, stick.as_deref());
        assert_eq!(d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["nvme0n1", "sda", "sdb"]);
        assert!(d[2].is_stick && d[2].removable);
        let nv = &d[0];
        assert_eq!(nv.partitions.len(), 3);
        assert_eq!(nv.partitions[0].role.as_deref(), Some("EFI System"));
        assert_eq!(nv.partitions[2].win_state, Some(WinState::Locked));
        assert_eq!(d[1].partitions[0].mount.as_deref(), Some("/run/fathom-drives/mnt/sda1"));
        assert!(!d[1].removable, "\"0\" strings from older lsblk");
    }

    #[test]
    fn unlocked_bitlocker_folds_into_its_partition() {
        let json = LSBLK.replace(
            r#"{"name":"sda","#,
            r#"{"name":"fathom-nvme0n1p3","kname":"dm-0","path":"/dev/mapper/fathom-nvme0n1p3","size":998000000000,"type":"crypt","fstype":"ntfs","label":null,"uuid":"X","parttype":null,"partlabel":null,"model":null,"tran":null,"rm":false,"ro":false,"mountpoint":"/run/fathom-drives/mnt/nvme0n1p3","pkname":"nvme0n1p3"},
            {"name":"sda","#,
        );
        let d = parse_lsblk(&json, None);
        let p = &d[0].partitions[2];
        assert_eq!(p.unlocked_as.as_deref(), Some("/dev/mapper/fathom-nvme0n1p3"));
        assert_eq!(p.mount.as_deref(), Some("/run/fathom-drives/mnt/nvme0n1p3"));
        assert_eq!(p.fstype.as_deref(), Some("BitLocker (ntfs)"));
        assert_eq!(p.win_state, None);
    }

    #[test]
    fn hibernation_file() {
        let header = |magic: &[u8]| {
            let mut b = magic.to_vec();
            b.resize(HIBERFILE_HEADER, 0);
            b
        };
        // Each case in a fresh folder: NTFS (and Windows) names are
        // case-insensitive, so HIBERFIL.SYS and hiberfil.sys are one file.
        let case = |name: &str, bytes: &[u8]| {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join(name), bytes).unwrap();
            hibernated(d.path())
        };
        assert!(!hibernated(tempfile::tempdir().unwrap().path()), "no hiberfil.sys");
        assert!(!case("hiberfil.sys", &header(b"")), "zeros: shut down fully");
        assert!(!case("hiberfil.sys", &header(b"wake")), "wake: Windows resumed, ntfs-3g mounts it read-write");
        assert!(!case("hiberfil.sys", &header(b"WAKE")), "WAKE");
        assert!(!case("hiberfil.sys", &header(b"RSTR")), "other headers");
        assert!(case("hiberfil.sys", &header(b"hibr")), "hibr: hibernated or Fast Startup");
        assert!(case("HIBERFIL.SYS", &header(b"HIBR")), "HIBR, any file name case");
        assert!(case("hiberfil.sys", b"hibr"), "shorter than the header (ntfs-3g refuses too)");
        assert!(case("hiberfil.sys", &[0u8; 100]), "short, even if zero");
    }

    #[test]
    fn names_and_keys() {
        assert!(valid_name("nvme0n1p3") && valid_name("sda1"));
        assert!(!valid_name("../sda") && !valid_name("sda 1") && !valid_name(""));
        let k = "123456-234567-345678-456789-567890-678901-789012-890123";
        assert_eq!(normalize_key(k), k);
        assert_eq!(normalize_key(&k.replace('-', " ")), k);
        assert_eq!(normalize_key(&k.replace('-', "")), k);
        assert_eq!(normalize_key("my password\n"), "my password");
    }
}
