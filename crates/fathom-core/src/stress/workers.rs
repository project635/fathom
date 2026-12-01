//! Stability test workers. Each loops until `Shared::stop`, checking its own
//! results and reporting the first fault through `Shared::fail`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use super::{idx, Shared};
use crate::bench::{cpu, disk, gpu, memory::Buf, sys};
use crate::stress::model::StressPart;

/// Test hook: makes one processor worker report a wrong answer once.
pub(crate) static INJECT: AtomicBool = AtomicBool::new(false);

type Started = (Vec<JoinHandle<()>>, String);

/// Start the workers for `part`. Err explains why the part cannot run here.
pub(super) fn start(
    part: StressPart,
    sh: &Arc<Shared>,
    cpus: &[usize],
    parts: &[StressPart],
    available: u64,
) -> Result<Started, String> {
    match part {
        StressPart::Cpu => start_cpu(sh, cpus),
        StressPart::Memory => start_memory(sh, cpus, parts, available),
        StressPart::Gpu => start_gpu(sh),
        StressPart::Drives => start_drives(sh),
    }
}

/// Plain progress text for the page.
pub(super) fn detail(part: StressPart, rounds: u64, bytes: u64, active: bool) -> String {
    if !active {
        return String::new();
    }
    let gb = bytes as f64 / 1e9;
    match part {
        StressPart::Cpu | StressPart::Gpu => format!("{} rounds checked", thousands(rounds)),
        StressPart::Memory => format!("{gb:.1} GB written and verified"),
        StressPart::Drives => format!("{gb:.1} GB read"),
    }
}

/// 2481220 -> "2,481,220"
pub(super) fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// --- Processor ----------------------------------------------------------------------

/// Checked work, cycled by every processor worker. Each returns a value that
/// must equal the reference worked out at the start.
fn cpu_work(k: usize, data: &[u8]) -> (&'static str, u64) {
    match k % 4 {
        0 => ("double-precision math", cpu::mandel_f64().1),
        1 => ("single-precision math", cpu::mandel_f32().1),
        2 => ("integer math", {
            let (nodes, sols) = cpu::queens_count(10);
            nodes ^ (sols << 40)
        }),
        _ => ("hashing", {
            use sha2::Digest;
            let d = sha2::Sha256::digest(data);
            u64::from_le_bytes(d[..8].try_into().expect("32-byte digest"))
        }),
    }
}

fn start_cpu(sh: &Arc<Shared>, cpus: &[usize]) -> Result<Started, String> {
    let data = Arc::new(cpu::sample_text(256 << 10));
    // Reference answers, computed on two different cores; they must agree.
    let on = |cpu_id: usize| {
        let d = data.clone();
        std::thread::spawn(move || {
            sys::pin_to_cpu(cpu_id);
            (0..4).map(|k| cpu_work(k, &d).1).collect::<Vec<u64>>()
        })
        .join()
        .map_err(|_| "a reference calculation crashed".to_string())
    };
    let a = on(cpus[0])?;
    let b = on(*cpus.last().expect("at least one CPU"))?;
    if a != b {
        return Err(format!(
            "Processor gives different answers on CPU {} and CPU {} before the test even starts; this processor is unstable",
            cpus[0],
            cpus.last().unwrap_or(&0)
        ));
    }
    let reference = Arc::new(a);
    let handles = cpus
        .iter()
        .copied()
        .map(|cpu_id| {
            let (sh, data, reference) = (sh.clone(), data.clone(), reference.clone());
            std::thread::spawn(move || {
                sys::pin_to_cpu(cpu_id);
                let mut k = cpu_id; // stagger so cores do different work at once
                while !sh.stopped() {
                    let (what, mut got) = cpu_work(k, &data);
                    if cpu_id == 0 && INJECT.swap(false, Ordering::Relaxed) {
                        got ^= 1;
                    }
                    if got != reference[k % 4] {
                        sh.fail(
                            StressPart::Cpu,
                            format!("CPU {cpu_id} gave a wrong result in {what}"),
                        );
                        return;
                    }
                    sh.rounds[idx(StressPart::Cpu)].fetch_add(1, Ordering::Relaxed);
                    k += 1;
                }
            })
        })
        .collect();
    Ok((handles, format!("{} threads, all cores", cpus.len())))
}

// --- Memory -------------------------------------------------------------------------

/// Pattern word for position `i` in round `r`. Rounds come in pairs: an
/// address-dependent pattern, then its exact inverse, so every bit is
/// written and checked as both 0 and 1; each pair uses a new pattern, so
/// address mix-ups show up too.
#[inline(always)]
fn pattern(i: usize, r: u64) -> u64 {
    let x = (i as u64 ^ (r / 2).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_mul(0xD1B5_4A32_D192_ED03);
    let x = x ^ (x >> 29);
    if r.is_multiple_of(2) {
        x
    } else {
        !x
    }
}

fn start_memory(
    sh: &Arc<Shared>,
    cpus: &[usize],
    parts: &[StressPart],
    available: u64,
) -> Result<Started, String> {
    // 70% of free memory, leaving at least 512 MiB for the app and kernel.
    let total = ((available as f64 * 0.7) as u64).min(available.saturating_sub(512 << 20));
    if total < 64 << 20 {
        return Err("Not enough free memory to test".into());
    }
    // Sharing the processor with its own workers: a quarter of the CPUs
    // stream memory; alone, all of them do.
    let n = if parts.contains(&StressPart::Cpu) {
        (cpus.len() / 4).max(1)
    } else {
        cpus.len()
    };
    let per = (total / n as u64) as usize;
    // Reserve everything first, so a shortfall starts nothing.
    let bufs: Vec<Buf> = (0..n)
        .map(|_| Buf::try_new(per))
        .collect::<Option<_>>()
        .ok_or("Could not reserve memory to test")?;
    let mut handles = Vec::new();
    for (t, mut buf) in bufs.into_iter().enumerate() {
        let cpu_id = cpus[(t * 4) % cpus.len()];
        let sh = sh.clone();
        handles.push(std::thread::spawn(move || {
            sys::pin_to_cpu(cpu_id);
            // A small block that fits in the core's L2 cache, checked between
            // the big passes: exercises the caches as well as RAM.
            let mut small = Buf::new(256 << 10);
            let mut r = t as u64 * 1000;
            while !sh.stopped() {
                for b in [&mut small, &mut buf] {
                    let words = b.slice_mut();
                    for (i, w) in words.iter_mut().enumerate() {
                        *w = pattern(i, r);
                    }
                    for (i, &w) in words.iter().enumerate() {
                        let want = pattern(i, r);
                        if w != want {
                            let bits = (w ^ want).count_ones();
                            sh.fail(StressPart::Memory, format!(
                                "Memory error: a word read back with {bits} bit(s) changed (offset {:#x} of a {} MiB block)",
                                i * 8, (words.len() * 8) >> 20
                            ));
                            return;
                        }
                        if i % (1 << 20) == 0 && sh.stopped() {
                            return;
                        }
                    }
                    sh.bytes[idx(StressPart::Memory)].fetch_add((words.len() * 8) as u64, Ordering::Relaxed);
                    sh.rounds[idx(StressPart::Memory)].fetch_add(1, Ordering::Relaxed);
                    r += 1;
                }
            }
        }));
    }
    let gib = (per * n) as f64 / (1u64 << 30) as f64;
    Ok((
        handles,
        format!(
            "{gib:.1} GB of memory, {n} thread{}",
            if n == 1 { "" } else { "s" }
        ),
    ))
}

// --- Graphics -----------------------------------------------------------------------

fn start_gpu(sh: &Arc<Shared>) -> Result<Started, String> {
    let g = gpu::list()
        .into_iter()
        .next()
        .ok_or("No Vulkan driver for a graphics card")?;
    let index = g.index;
    let name = g.name.clone();
    // Prepare on the worker thread (Vulkan objects stay on it).
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let sh = sh.clone();
    let h = std::thread::spawn(move || {
        let mut load = match gpu::Load::new(index, Duration::from_millis(200)) {
            Ok(l) => {
                let _ = ready_tx.send(Ok(()));
                l
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
                return;
            }
        };
        while !sh.stopped() {
            if let Err(e) = load.round() {
                sh.fail(StressPart::Gpu, format!("Graphics card: {e}"));
                return;
            }
            sh.rounds[idx(StressPart::Gpu)].fetch_add(1, Ordering::Relaxed);
        }
    });
    ready_rx
        .recv()
        .unwrap_or(Err("the graphics worker stopped".into()))?;
    let what = if g.software {
        format!("{name} (software renderer: no GPU driver, loads the processor)")
    } else {
        name
    };
    Ok((vec![h], what))
}

// --- Drives -------------------------------------------------------------------------

fn start_drives(sh: &Arc<Shared>) -> Result<Started, String> {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        return Err("Reading drives directly needs the Fathom service".into());
    }
    let mut notes = Vec::new();
    use std::os::unix::fs::OpenOptionsExt;
    // Only drives in good health that open for direct reads. A drive that
    // cannot be opened is left out (not a fault); read errors later are.
    let open = |d: &crate::model::DriveInfo| {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECT)
            .open(std::path::Path::new("/dev").join(&d.name))
            .is_ok()
    };
    let drives: Vec<_> =
        crate::collect::storage::collect(&crate::root::Root::live(), true, &mut notes)
            .into_iter()
            .filter(|d| disk::unsafe_to_test(d).is_none() && d.size_bytes > 64 << 20 && open(d))
            .collect();
    if drives.is_empty() {
        return Err("No drive that is safe to read".into());
    }
    let n = drives.len();
    let handles = drives
        .into_iter()
        .map(|d| {
            let sh = sh.clone();
            std::thread::spawn(move || {
                let dev = std::path::Path::new("/dev").join(&d.name);
                if let Err(e) = read_loop(&dev, d.size_bytes, &sh) {
                    sh.fail(
                        StressPart::Drives,
                        format!(
                            "Drive {}: read failed ({e})",
                            d.model.as_deref().unwrap_or(&d.name)
                        ),
                    );
                }
            })
        })
        .collect();
    Ok((
        handles,
        format!("{n} drive{}, read only", if n == 1 { "" } else { "s" }),
    ))
}

/// Sequential 1 MiB reads across the whole drive, wrapping around. Every
/// 64th block is read twice and must come back the same.
fn read_loop(dev: &std::path::Path, size: u64, sh: &Shared) -> std::io::Result<()> {
    use std::os::unix::fs::{FileExt, OpenOptionsExt};
    const BLOCK: usize = 1 << 20;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECT)
        .open(dev)?;
    let (mut a, mut b) = (Buf::new(BLOCK), Buf::new(BLOCK));
    let blocks = size / BLOCK as u64;
    let mut i = 0u64;
    while !sh.stopped() {
        let off = (i % blocks) * BLOCK as u64;
        // SAFETY: byte views of our own page-aligned buffers.
        let ab =
            unsafe { std::slice::from_raw_parts_mut(a.slice_mut().as_mut_ptr() as *mut u8, BLOCK) };
        f.read_exact_at(ab, off)?;
        if i.is_multiple_of(64) {
            // SAFETY: as above.
            let bb = unsafe {
                std::slice::from_raw_parts_mut(b.slice_mut().as_mut_ptr() as *mut u8, BLOCK)
            };
            f.read_exact_at(bb, off)?;
            if a.slice() != b.slice() {
                return Err(std::io::Error::other(format!(
                    "the same data read twice came back different at {}",
                    off
                )));
            }
        }
        sh.bytes[idx(StressPart::Drives)].fetch_add(BLOCK as u64, Ordering::Relaxed);
        i += 1;
        if i.is_multiple_of(256) {
            sh.rounds[idx(StressPart::Drives)].fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(2_481_220), "2,481,220");
    }

    #[test]
    fn patterns_test_every_bit_both_ways() {
        for i in [0usize, 1, 4095, 1 << 30] {
            assert_eq!(
                pattern(i, 6),
                !pattern(i, 7),
                "each pair is a pattern and its inverse"
            );
            assert_ne!(pattern(i, 4), pattern(i + 1, 4), "address-dependent");
            assert_ne!(pattern(i, 4), pattern(i, 6), "new pattern every pair");
        }
    }
}
