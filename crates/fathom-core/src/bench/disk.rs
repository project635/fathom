//! Drive benchmarks. Read-only on the PC's own drives: the device is opened
//! O_RDONLY, so nothing on it can change. Writing is tested only on the
//! Fathom stick's FATHOM-DATA partition, with a temporary file.
//!
//! O_DIRECT bypasses the page cache, so each figure is the drive (and its
//! connection), not memory.
//!   seq     1 MiB reads, 4 streams in different areas of the drive
//!   rand32  4 KiB reads at random places, 32 at once (busy-PC pattern)
//!   rand1   4 KiB reads at random places, one at a time (responsiveness)

use std::fs::{File, OpenOptions};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use super::memory::Buf;
use crate::model::DriveInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Seq,
    Rand32,
    Rand1,
}

impl Pattern {
    pub fn key(self) -> &'static str {
        match self {
            Pattern::Seq => "seq",
            Pattern::Rand32 => "rand32",
            Pattern::Rand1 => "rand1",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Pattern::Seq => "Sequential read",
            Pattern::Rand32 => "Random 4K read, 32 at once",
            Pattern::Rand1 => "Random 4K read, one at a time",
        }
    }
}

fn open_direct(dev: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECT)
        .open(dev)
}

/// Read speed in MB/s (10^6 bytes/s) of `dev` (size `size` bytes) for about `dur`.
pub fn read(dev: &Path, size: u64, p: Pattern, dur: Duration) -> std::io::Result<f64> {
    let (threads, block) = match p {
        Pattern::Seq => (4usize, 1usize << 20),
        Pattern::Rand32 => (32, 4096),
        Pattern::Rand1 => (1, 4096),
    };
    let blocks = size / block as u64;
    if blocks < threads as u64 * 4 {
        return Err(std::io::Error::other("drive too small"));
    }
    open_direct(dev)?; // fail early (no device, no permission, no O_DIRECT)
    let barrier = Arc::new(Barrier::new(threads));
    let handles: Vec<_> = (0..threads)
        .map(|t| {
            let (dev, barrier) = (dev.to_path_buf(), barrier.clone());
            std::thread::spawn(move || -> std::io::Result<(u64, Duration)> {
                let f = open_direct(&dev)?;
                let mut buf = Buf::new(block); // page-aligned, as O_DIRECT needs
                let bytes = buf.bytes().min(block);
                let raw = buf.slice_mut();
                // SAFETY: viewing the u64 buffer as bytes (same allocation).
                let b =
                    unsafe { std::slice::from_raw_parts_mut(raw.as_mut_ptr() as *mut u8, bytes) };
                // Each sequential stream owns a quarter of the drive.
                let (first, span) = (blocks * t as u64 / threads as u64, blocks / threads as u64);
                let mut rng =
                    0x9E37_79B9_7F4A_7C15u64 ^ (t as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03);
                let mut i = 0u64;
                barrier.wait();
                let start = Instant::now();
                let mut done = 0u64;
                while start.elapsed() < dur {
                    let blk = match p {
                        Pattern::Seq => first + i % span,
                        _ => {
                            rng ^= rng << 13;
                            rng ^= rng >> 7;
                            rng ^= rng << 17;
                            rng % blocks
                        }
                    };
                    f.read_exact_at(b, blk * block as u64)?;
                    done += block as u64;
                    i += 1;
                }
                Ok((done, start.elapsed()))
            })
        })
        .collect();
    let mut total = 0u64;
    let mut longest = Duration::ZERO;
    for h in handles {
        let (d, t) = h
            .join()
            .map_err(|_| std::io::Error::other("drive test thread panicked"))??;
        total += d;
        longest = longest.max(t);
    }
    Ok(total as f64 / longest.as_secs_f64() / 1e6)
}

/// Write speed (MB/s) on a mounted filesystem: a temporary file in `dir`,
/// 1 MiB direct writes for up to `max_bytes` or about `dur`, including the
/// final flush to the device. The file is removed afterwards.
pub fn write(dir: &Path, max_bytes: u64, dur: Duration) -> std::io::Result<f64> {
    let path = dir.join(".fathom-bench-write.tmp");
    let result = (|| {
        let f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(libc::O_DIRECT)
            .open(&path)?;
        let mut buf = Buf::new(1 << 20);
        for (i, w) in buf.slice_mut().iter_mut().enumerate() {
            *w = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); // incompressible
        }
        let raw = buf.slice();
        // SAFETY: viewing the u64 buffer as bytes (same allocation).
        let b = unsafe { std::slice::from_raw_parts(raw.as_ptr() as *const u8, 1 << 20) };
        let start = Instant::now();
        let mut done = 0u64;
        while done < max_bytes && start.elapsed() < dur {
            f.write_all_at(b, done)?;
            done += b.len() as u64;
        }
        f.sync_all()?;
        Ok(done as f64 / start.elapsed().as_secs_f64() / 1e6)
    })();
    let _ = std::fs::remove_file(&path);
    result
}

/// Why a drive must not be read hard, if it is already failing.
pub fn unsafe_to_test(d: &DriveInfo) -> Option<&'static str> {
    let s = d.smart.as_ref()?;
    if s.passed == Some(false) {
        return Some("its own health check reports failure");
    }
    if s.pending_sectors.unwrap_or(0) > 0 || s.uncorrectable_sectors.unwrap_or(0) > 0 {
        return Some("it has unreadable sectors");
    }
    // NVMe critical warning: spare below threshold, reliability degraded, read-only.
    if s.critical_warning.unwrap_or(0) & 0b1101 != 0 {
        return Some("it reports a critical warning");
    }
    None
}

/// What the drive's connection allows (MB/s), with a plain explanation.
/// Not for hard disks: their platters, not the cable, set the pace, so a
/// share of the link would read as a fault when it is normal.
pub fn link_limit(d: &DriveInfo) -> Option<(f64, String)> {
    if d.media == "HDD" {
        return None;
    }
    if let Some(l) = &d.link {
        let (g, w) = (l.gen?, l.width?);
        // Usable bytes per second per lane after line encoding.
        let per_lane = match g {
            1 => 250.0,
            2 => 500.0,
            3 => 984.6,
            4 => 1969.2,
            5 => 3938.5,
            6 => 7563.0,
            _ => return None,
        };
        let mbs = per_lane * w as f64;
        return Some((
            mbs,
            format!("PCIe {g}.0 ×{w} connection: up to {mbs:.0} MB/s"),
        ));
    }
    let cur = d.smart.as_ref()?.link_current.as_deref()?;
    let gbps: f64 = cur.split_whitespace().next()?.parse().ok()?;
    // SATA uses 8b/10b encoding: 6.0 Gb/s carries 600 MB/s.
    let mbs = gbps * 100.0;
    Some((mbs, format!("SATA {cur} connection: up to {mbs:.0} MB/s")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PciLink, SmartInfo};

    #[test]
    fn link_limits() {
        let nvme = DriveInfo {
            link: Some(PciLink {
                gen: Some(4),
                width: Some(4),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(link_limit(&nvme).unwrap().0.round(), 7877.0);
        let mut sata = DriveInfo {
            media: "SSD".into(),
            smart: Some(SmartInfo {
                link_current: Some("6.0 Gb/s".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(link_limit(&sata).unwrap().0, 600.0);
        sata.media = "HDD".into();
        assert!(
            link_limit(&sata).is_none(),
            "hard disks are limited by their platters"
        );
        assert!(link_limit(&DriveInfo::default()).is_none());
    }

    #[test]
    fn failing_drives_are_left_alone() {
        let d = |s: SmartInfo| DriveInfo {
            smart: Some(s),
            ..Default::default()
        };
        assert!(unsafe_to_test(&d(SmartInfo {
            passed: Some(false),
            ..Default::default()
        }))
        .is_some());
        assert!(unsafe_to_test(&d(SmartInfo {
            pending_sectors: Some(3),
            ..Default::default()
        }))
        .is_some());
        assert!(unsafe_to_test(&d(SmartInfo {
            critical_warning: Some(0b100),
            ..Default::default()
        }))
        .is_some());
        assert!(unsafe_to_test(&d(SmartInfo {
            critical_warning: Some(0b10),
            ..Default::default()
        }))
        .is_none()); // temperature only
        assert!(unsafe_to_test(&d(SmartInfo {
            passed: Some(true),
            ..Default::default()
        }))
        .is_none());
    }

    #[test]
    fn reads_a_file_directly_and_writes_a_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let ms = Duration::from_millis(80);
        match write(dir.path(), 16 << 20, ms) {
            Ok(w) => assert!(w > 0.0),
            // tmpfs has no O_DIRECT; the test machine's /tmp may be tmpfs.
            Err(e) if e.raw_os_error() == Some(libc::EINVAL) => return,
            Err(e) => panic!("{e}"),
        }
        assert!(
            !dir.path().join(".fathom-bench-write.tmp").exists(),
            "temp file removed"
        );
        let f = dir.path().join("disk.img");
        std::fs::write(&f, vec![7u8; 16 << 20]).unwrap();
        for p in [Pattern::Seq, Pattern::Rand32, Pattern::Rand1] {
            assert!(read(&f, 16 << 20, p, ms).unwrap() > 0.0, "{p:?}");
        }
    }
}
