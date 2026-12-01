//! fathom-drives: the root helper behind the Drives panel.
//!
//! The kiosk user may run exactly this program as root through sudo
//! (/etc/sudoers.d/fathom). It acts only on partitions of the PC's own disks
//! (never the Fathom stick), mounts them under /run/fathom-drives/mnt, and prints
//! JSON: the result, or {"error": "..."} with exit code 1.
//!
//!   fathom-drives list
//!   fathom-drives mount <partition> ro|rw
//!   fathom-drives unmount <partition>
//!   fathom-drives unlock <partition>      (recovery key or password on stdin)
//!   fathom-drives lock <partition>

#[cfg(fathom_live)]
fn main() {
    live::main()
}

#[cfg(not(fathom_live))]
fn main() {
    eprintln!("fathom-drives runs on the Fathom stick only");
    std::process::exit(2);
}

#[cfg(fathom_live)]
mod live {
    use std::io::Read as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use fathom_core::offline::drives::{self, Disk, Partition, WinState, MAPPER_PREFIX, MNT_DIR};
    use fathom_core::offline::windows::Windows;

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let result = match a.as_slice() {
            ["list"] => list().map(|d| serde_json::to_string(&d).unwrap_or_default()),
            ["mount", name, mode @ ("ro" | "rw")] => mount(name, *mode == "rw").map(|p| serde_json::to_string(&p).unwrap_or_default()),
            ["unmount", name] => unmount(name).map(|_| "true".into()),
            ["unlock", name] => unlock(name).map(|_| "true".into()),
            ["lock", name] => lock(name).map(|_| "true".into()),
            _ => Err("usage: fathom-drives list | mount <part> ro|rw | unmount <part> | unlock <part> | lock <part>".into()),
        };
        match result {
            Ok(json) => println!("{json}"),
            Err(e) => {
                println!("{}", serde_json::json!({ "error": e }));
                std::process::exit(1);
            }
        }
    }

    fn run(cmd: &mut Command) -> Result<String, String> {
        let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("{e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn lsblk() -> Result<String, String> {
        run(Command::new("lsblk").args(drives::LSBLK_ARGS)).map_err(|e| format!("Could not list drives: {e}"))
    }

    /// The kiosk user (sudo's caller): mounted files belong to them.
    fn owner() -> (String, String) {
        let uid = std::env::var("SUDO_UID").ok().filter(|v| v.bytes().all(|b| b.is_ascii_digit()));
        let gid = std::env::var("SUDO_GID").ok().filter(|v| v.bytes().all(|b| b.is_ascii_digit()));
        (uid.unwrap_or_else(|| "1000".into()), gid.unwrap_or_else(|| "1000".into()))
    }

    /// Is a mount point mounted read-write? (/proc/mounts options.)
    fn mounted_rw(point: &str) -> Option<bool> {
        let m = std::fs::read_to_string("/proc/mounts").ok()?;
        m.lines().find_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.get(1) == Some(&point)).then(|| f.get(3).is_some_and(|o| o.split(',').any(|x| x == "rw")))
        })
    }

    fn is_ntfs(p: &Partition) -> bool {
        p.fstype.as_deref().is_some_and(|f| f == "ntfs" || f == "BitLocker (ntfs)")
    }

    /// What is on an NTFS volume: Windows (and its state).
    fn inspect(p: &mut Partition, at: &Path) {
        if Windows::detect(at) {
            p.windows = Some(Windows::open(at).map(|w| w.info.product).unwrap_or_else(|_| "Windows".into()));
        }
        p.win_state = Some(if drives::hibernated(at) { WinState::Hibernated } else { WinState::Ready });
    }

    fn list() -> Result<Vec<Disk>, String> {
        let json = lsblk()?;
        let stick = drives::stick_disk(&json);
        let mut disks = drives::parse_lsblk(&json, stick.as_deref());
        for d in disks.iter_mut().filter(|d| !d.is_stick) {
            for p in d.partitions.iter_mut() {
                if let Some(m) = p.mount.clone() {
                    p.writable = mounted_rw(&m).unwrap_or(false);
                    if is_ntfs(p) {
                        inspect(p, Path::new(&m));
                    }
                    continue;
                }
                if !is_ntfs(p) {
                    continue;
                }
                // Look inside without keeping it mounted: read-only, then unmount.
                let probe = PathBuf::from("/run/fathom-drives/probe").join(&p.name);
                let _ = std::fs::create_dir_all(&probe);
                let dev = p.unlocked_as.clone().unwrap_or_else(|| p.path.clone());
                if run(Command::new("mount").args(["-t", "ntfs-3g", "-o", "ro", &dev]).arg(&probe)).is_ok() {
                    inspect(p, &probe);
                    let _ = run(Command::new("umount").arg(&probe));
                }
                let _ = std::fs::remove_dir(&probe);
            }
        }
        Ok(disks)
    }

    /// The partition by kernel name, refusing the stick and unknown names.
    fn find(name: &str) -> Result<Partition, String> {
        if !drives::valid_name(name) {
            return Err("Unknown partition.".into());
        }
        let json = lsblk()?;
        let stick = drives::stick_disk(&json);
        for d in drives::parse_lsblk(&json, stick.as_deref()) {
            if let Some(p) = d.partitions.into_iter().find(|p| p.name == name) {
                if d.is_stick {
                    return Err("That is the Fathom stick.".into());
                }
                return Ok(p);
            }
        }
        Err(format!("No partition {name} on this PC."))
    }

    fn mount(name: &str, write: bool) -> Result<String, String> {
        let p = find(name)?;
        if p.win_state == Some(WinState::Locked) {
            return Err("This drive is locked with BitLocker. Unlock it with its recovery key first.".into());
        }
        let point = drives::mount_point(name);
        let point_s = point.to_string_lossy().to_string();
        if let Some(cur) = &p.mount {
            if cur != &point_s {
                return Err(format!("It is already mounted at {cur}."));
            }
            if mounted_rw(cur) == Some(write) {
                return Ok(point_s);
            }
            run(Command::new("umount").arg(&point)).map_err(|e| format!("Could not switch it: {e}"))?;
        }
        std::fs::create_dir_all(MNT_DIR).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&point).map_err(|e| e.to_string())?;
        let dev = p.unlocked_as.clone().unwrap_or_else(|| p.path.clone());
        let (uid, gid) = owner();
        let fs = p.fstype.clone().unwrap_or_default();
        let ntfs = is_ntfs(&p);

        if ntfs && write {
            // Never write to a Windows that will resume from hibernation:
            // check through a read-only mount first.
            run(Command::new("mount").args(["-t", "ntfs-3g", "-o", "ro", &dev]).arg(&point)).map_err(|e| format!("Could not read the partition: {e}"))?;
            let hib = drives::hibernated(&point);
            let _ = run(Command::new("umount").arg(&point));
            if hib {
                let _ = std::fs::remove_dir(&point);
                return Err("Windows on this drive is hibernated or was shut down with Fast Startup, so changes are blocked: Windows would overwrite them, or be damaged, when it resumes. Start Windows and shut it down fully (hold Shift while choosing Shut down), or turn off Fast Startup, then try again.".into());
            }
        }
        let mode = if write { "rw" } else { "ro" };
        let mut cmd = Command::new("mount");
        if ntfs {
            cmd.args(["-t", "ntfs-3g", "-o", &format!("{mode},uid={uid},gid={gid},umask=022,windows_names")]);
        } else if matches!(fs.as_str(), "vfat" | "exfat") {
            cmd.args(["-o", &format!("{mode},uid={uid},gid={gid},umask=022")]);
        } else {
            cmd.args(["-o", mode]);
        }
        cmd.arg(&dev).arg(&point);
        if let Err(e) = run(&mut cmd) {
            let _ = std::fs::remove_dir(&point);
            return Err(if e.contains("hibernat") || e.contains("unclean") {
                "Windows on this drive was not shut down fully (hibernation, Fast Startup or a crash), so ntfs-3g allows reading only. Start Windows and shut it down fully, then try again.".into()
            } else {
                format!("Could not mount it: {e}")
            });
        }
        // ntfs-3g quietly falls back to read-only when Windows is not shut
        // down cleanly; report that instead of pretending changes are allowed.
        if write && mounted_rw(&point_s) != Some(true) {
            let _ = run(Command::new("umount").arg(&point));
            let _ = std::fs::remove_dir(&point);
            return Err("Windows on this drive was not shut down fully (hibernation, Fast Startup or a crash), so it can only be opened read-only. Start Windows and shut it down fully, then try again.".into());
        }
        Ok(point_s)
    }

    fn unmount(name: &str) -> Result<(), String> {
        let p = find(name)?;
        let point = drives::mount_point(name);
        if p.mount.as_deref() == Some(point.to_string_lossy().as_ref()) {
            run(Command::new("umount").arg(&point)).map_err(|e| {
                if e.contains("busy") {
                    "It is in use (a terminal or Hivewright has it open). Close that first.".into()
                } else {
                    format!("Could not unmount it: {e}")
                }
            })?;
        }
        let _ = std::fs::remove_dir(&point);
        Ok(())
    }

    fn unlock(name: &str) -> Result<(), String> {
        let p = find(name)?;
        if p.unlocked_as.is_some() {
            return Ok(());
        }
        if p.win_state != Some(WinState::Locked) {
            return Err("This partition is not BitLocker-encrypted.".into());
        }
        let mut key = String::new();
        std::io::stdin().take(4096).read_to_string(&mut key).map_err(|e| e.to_string())?;
        let key = drives::normalize_key(&key);
        if key.is_empty() {
            return Err("Enter the recovery key or password.".into());
        }
        let mut child = Command::new("cryptsetup")
            .args(["open", "--type", "bitlk", "--key-file=-", &p.path, &format!("{MAPPER_PREFIX}{name}")])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cryptsetup is missing: {e}"))?;
        if let Some(mut pipe) = child.stdin.take() {
            use std::io::Write as _;
            let _ = pipe.write_all(key.as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(if err.contains("No key available") || err.contains("passphrase") {
                "That recovery key or password did not unlock the drive.".into()
            } else {
                format!("Could not unlock it: {}", err.trim())
            });
        }
        Ok(())
    }

    fn lock(name: &str) -> Result<(), String> {
        let p = find(name)?;
        if p.mount.is_some() {
            unmount(name)?;
        }
        if p.unlocked_as.is_some() {
            run(Command::new("cryptsetup").args(["close", &format!("{MAPPER_PREFIX}{name}")])).map_err(|e| format!("Could not lock it: {e}"))?;
        }
        Ok(())
    }
}
