//! Stability test: load the processor, memory, graphics card and drives
//! together, check every result, and stop at the first error or when a
//! part gets too hot.
//!
//! Checking: each worker repeats work whose answer is known. Processor
//! answers are compared with a reference computed at the start on two
//! different cores; memory is written with patterns and read back; the GPU's
//! output must be identical every round; drives must read without errors.
//! The kernel log is watched for hardware errors (machine checks, memory,
//! PCIe and drive errors) at the same time.

pub mod job;
pub mod model;
mod workers;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::bench::{self, sys};
use crate::model::{SensorFrame, SensorKind};
use crate::root::Root;
use model::*;

pub struct Options {
    pub parts: Vec<StressPart>,
    /// None = until stopped.
    pub duration: Option<Duration>,
    /// Set from outside (SIGTERM handler) to stop early.
    pub stop: Arc<AtomicBool>,
}

/// Temperatures that stop the test.
pub const GPU_LIMIT_C: f32 = 90.0;
pub const CPU_LIMIT_C: f32 = 95.0;
/// Samples sent with each live update (the saved run keeps them all).
const LIVE_SAMPLES: usize = 600;

/// Shared between workers and the monitor.
pub(crate) struct Shared {
    pub stop: Arc<AtomicBool>,
    pub errors: mpsc::Sender<(StressPart, String)>,
    pub rounds: [AtomicU64; 4],
    /// Bytes verified / read, for memory and drives.
    pub bytes: [AtomicU64; 4],
}

impl Shared {
    pub fn fail(&self, part: StressPart, msg: String) {
        let _ = self.errors.send((part, msg));
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

fn idx(p: StressPart) -> usize {
    StressPart::ALL.iter().position(|&x| x == p).expect("listed")
}

/// Run the stability test; `on_update` is called about once a second.
pub fn run(o: &Options, mut on_update: impl FnMut(&StressRun)) -> StressRun {
    let root = Root::live();
    let (tx, rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        stop: o.stop.clone(),
        errors: tx,
        rounds: Default::default(),
        bytes: Default::default(),
    });

    let cpus = sys::online_cpus();
    let mut notes = Vec::new();
    let memory = crate::collect::memory::collect(&root, &mut notes);
    let cpu_info = crate::collect::cpu::collect(&root, &mut notes);
    let sysinfo = crate::collect::system::collect(&root);

    let mut run = StressRun {
        schema_version: STRESS_SCHEMA_VERSION,
        started_at: crate::now_rfc3339(),
        planned_s: o.duration.map(|d| d.as_secs()),
        cpu_limit_c: CPU_LIMIT_C,
        gpu_limit_c: GPU_LIMIT_C,
        app_version: env!("CARGO_PKG_VERSION").into(),
        machine: crate::bench::model::BenchMachine {
            key: bench::pc_key(&sysinfo, &cpu_info, &memory),
            label: [sysinfo.manufacturer.as_deref(), sysinfo.product.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" "),
            cpu: cpu_info.brand.clone(),
            memory: None,
            gpu: None,
        },
        ..Default::default()
    };

    let perf = sys::PerformanceMode::enable(&cpus);
    let mut handles = Vec::new();
    for part in StressPart::ALL {
        let wanted = o.parts.contains(&part);
        let mut status = PartStatus { part, active: false, rounds: 0, detail: String::new(), note: None };
        if wanted {
            match workers::start(part, &shared, &cpus, &o.parts, memory.available_bytes.unwrap_or(1 << 30)) {
                Ok((hs, note)) => {
                    handles.extend(hs);
                    status.active = true;
                    status.note = Some(note);
                }
                Err(why) => status.note = Some(why),
            }
        } else {
            status.note = Some("Not selected".into());
        }
        run.parts.push(status);
    }

    // The clock starts once every worker is running: reserving and touching
    // many gigabytes of memory can take several seconds on a big PC.
    let started = Instant::now();
    on_update(&run);

    // Monitor: sensors every second, kernel log every 2 s, errors as they come.
    let mut sampler = crate::sensors::Sampler::new();
    let kernel_base = kernel_errors();
    let throttle_base = sys::throttle_events(&root);
    let mut gpu_temp_seen = false;
    let mut tick = 0u64;
    loop {
        std::thread::sleep(Duration::from_millis(1000));
        tick += 1;
        let t = started.elapsed().as_secs_f64();
        let frame = sampler.sample(&root);
        let s = sample_from(&frame, t);
        gpu_temp_seen |= s.gpu_temp_c.is_some();
        run.max_cpu_temp_c = max_opt(run.max_cpu_temp_c, s.cpu_temp_c);
        run.max_gpu_temp_c = max_opt(run.max_gpu_temp_c, s.gpu_temp_c);
        let (cpu_hot, gpu_hot) = (s.cpu_temp_c.is_some_and(|c| c >= CPU_LIMIT_C), s.gpu_temp_c.is_some_and(|g| g >= GPU_LIMIT_C));
        run.samples.push(s);
        run.elapsed_s = t;

        for (part, msg) in rx.try_iter() {
            run.errors.push(StressError { at_s: t, part, message: msg });
        }
        if tick.is_multiple_of(2) {
            for msg in new_kernel_errors(&kernel_base) {
                run.errors.push(StressError { at_s: t, part: StressPart::Cpu, message: msg });
            }
        }
        run.throttled |= sys::throttle_events(&root) > throttle_base;
        for (i, p) in run.parts.iter_mut().enumerate() {
            p.rounds = shared.rounds[i].load(Ordering::Relaxed);
            p.detail = workers::detail(p.part, p.rounds, shared.bytes[i].load(Ordering::Relaxed), p.active);
        }

        // Decide whether to stop, most serious reason first.
        let outcome = if !run.errors.is_empty() {
            Some(StressOutcome::Failed)
        } else if cpu_hot || gpu_hot {
            let which = if cpu_hot { "processor" } else { "graphics card" };
            run.warnings.push(format!("Stopped because the {which} reached its temperature limit."));
            Some(StressOutcome::Overheated)
        } else if o.duration.is_some_and(|d| started.elapsed() >= d) {
            Some(StressOutcome::Passed)
        } else if o.stop.load(Ordering::Relaxed) {
            Some(StressOutcome::Stopped)
        } else {
            None
        };
        if let Some(out) = outcome {
            run.outcome = out;
            break;
        }
        let mut live = run.clone();
        let n = live.samples.len();
        live.samples.drain(..n.saturating_sub(LIVE_SAMPLES));
        on_update(&live);
    }

    shared.stop.store(true, Ordering::Relaxed);
    for h in handles {
        let _ = h.join();
    }
    // Errors found while the workers were stopping still count.
    for (part, msg) in rx.try_iter() {
        run.errors.push(StressError { at_s: started.elapsed().as_secs_f64(), part, message: msg });
        run.outcome = StressOutcome::Failed;
    }
    drop(perf);
    if o.parts.contains(&StressPart::Gpu) && !gpu_temp_seen && run.parts.iter().any(|p| p.part == StressPart::Gpu && p.active) {
        run.warnings.push("No graphics card temperature was available, so the graphics part ran without a heat limit.".into());
    }
    if run.throttled {
        run.warnings.push("The processor slowed itself down from heat during the test.".into());
    }
    run.elapsed_s = started.elapsed().as_secs_f64();
    run
}

fn max_opt(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

/// The graph point for one sensor frame. CPU: hottest CPU temperature.
/// GPU: the core temperature (not hotspot or memory, which run hotter by
/// design and have their own, higher limits).
pub fn sample_from(f: &SensorFrame, t_s: f64) -> StressSample {
    let temps = |pred: &dyn Fn(&crate::model::Sensor) -> bool| {
        f.sensors
            .iter()
            .filter(|s| s.kind == SensorKind::Temperature && pred(s))
            .map(|s| s.value as f32)
            .fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.max(v))))
    };
    StressSample {
        t_s: (t_s * 10.0).round() / 10.0,
        cpu_temp_c: temps(&|s| s.device == "CPU"),
        gpu_temp_c: temps(&|s| {
            s.device.starts_with("GPU") && {
                let l = s.label.to_ascii_lowercase();
                !l.contains("hotspot") && !l.contains("junction") && !l.contains("memory") && !l.contains("mem")
            }
        }),
        cpu_mhz: f.cpu_mhz,
        cpu_power_w: f.cpu_power_w,
        cpu_usage: f.cpu_usage,
    }
}

/// Kinds of kernel log events that mean a hardware fault.
const FAULT_KINDS: [(&str, &str); 7] = [
    ("machine_check", "The processor reported a hardware error (machine check)"),
    ("memory_uncorrected", "The memory controller reported an uncorrectable memory error"),
    ("memory_corrected", "The memory controller corrected a memory error (ECC)"),
    ("pcie_uncorrected", "A PCIe device reported an uncorrectable error"),
    ("nvme_error", "An NVMe drive reported an error"),
    ("disk_io", "A drive returned a read error"),
    ("lockup", "The kernel detected a stalled processor core"),
];

fn kernel_errors() -> std::collections::BTreeMap<String, u32> {
    crate::collect::kernel::collect(&Root::live()).unwrap_or_default().into_iter().map(|e| (e.kind, e.count)).collect()
}

/// New fault events since `base`, as messages.
fn new_kernel_errors(base: &std::collections::BTreeMap<String, u32>) -> Vec<String> {
    let now = crate::collect::kernel::collect(&Root::live()).unwrap_or_default();
    FAULT_KINDS
        .iter()
        .filter_map(|(kind, text)| {
            let e = now.iter().find(|e| e.kind == *kind)?;
            (e.count > base.get(*kind).copied().unwrap_or(0)).then(|| format!("{text}: {}", e.example))
        })
        .collect()
}

/// Saved stability runs, newest first.
pub fn history(data_dir: &std::path::Path) -> Vec<StressRun> {
    let Ok(rd) = std::fs::read_dir(data_dir.join("Fathom").join("stability")) else { return Vec::new() };
    let mut runs: Vec<StressRun> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    runs.truncate(200);
    runs
}

/// Where runs are saved on FATHOM-DATA.
pub fn save(data_dir: &std::path::Path, run: &StressRun) -> std::io::Result<std::path::PathBuf> {
    let dir = data_dir.join("Fathom").join("stability");
    std::fs::create_dir_all(&dir)?;
    let stamp: String = run.started_at.chars().filter(|c| c.is_ascii_alphanumeric()).take(15).collect();
    let path = dir.join(format!("{stamp}-{}.json", &run.machine.key[..8.min(run.machine.key.len())]));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(run).unwrap_or_default())?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Sensor;

    /// Stability runs load every core and share the INJECT hook: one at a time.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn sensor(device: &str, label: &str, v: f64) -> Sensor {
        Sensor { device: device.into(), label: label.into(), kind: SensorKind::Temperature, value: v, ..Default::default() }
    }

    #[test]
    fn graph_point_uses_core_temperatures() {
        let f = SensorFrame {
            sensors: vec![
                sensor("CPU", "Tctl", 71.0),
                sensor("CPU", "CCD 1", 64.0),
                sensor("GPU: Radeon", "GPU edge", 66.0),
                sensor("GPU: Radeon", "GPU hotspot", 92.0),
                sensor("GPU: Radeon", "GPU memory", 88.0),
                sensor("Motherboard", "System", 40.0),
            ],
            ..Default::default()
        };
        let s = sample_from(&f, 1.0);
        assert_eq!(s.cpu_temp_c, Some(71.0));
        assert_eq!(s.gpu_temp_c, Some(66.0), "hotspot and memory have higher limits of their own");
    }

    #[test]
    fn short_run_passes_and_counts_rounds() {
        let _one = serial();
        let o = Options { parts: vec![StressPart::Cpu, StressPart::Memory], duration: Some(Duration::from_secs(3)), stop: Default::default() };
        let mut updates = 0;
        let run = run(&o, |_| updates += 1);
        assert_eq!(run.outcome, StressOutcome::Passed, "{:?}", run.errors);
        assert!(updates >= 1);
        let cpu = &run.parts[0];
        let mem = &run.parts[1];
        assert!(cpu.active && cpu.rounds > 0, "{cpu:?}");
        // Each checked block counts (the cache-sized one finishes at once).
        assert!(mem.active && mem.rounds > 0, "{mem:?}");
        assert!(!run.parts[2].active && !run.parts[3].active);
    }

    #[test]
    fn injected_fault_fails_the_test() {
        let _one = serial();
        // FATHOM_STRESS_INJECT makes one processor worker report a wrong answer.
        let o = Options { parts: vec![StressPart::Cpu], duration: Some(Duration::from_secs(20)), stop: Default::default() };
        workers::INJECT.store(true, Ordering::Relaxed);
        let run = run(&o, |_| {});
        workers::INJECT.store(false, Ordering::Relaxed);
        assert_eq!(run.outcome, StressOutcome::Failed);
        assert!(run.errors[0].message.contains("wrong result"), "{:?}", run.errors);
        assert!(run.elapsed_s < 10.0, "stops at the first error");
    }

    #[test]
    fn stop_flag_stops() {
        let _one = serial();
        let stop = Arc::new(AtomicBool::new(false));
        let o = Options { parts: vec![StressPart::Cpu], duration: None, stop: stop.clone() };
        let s2 = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            s2.store(true, Ordering::Relaxed);
        });
        let run = run(&o, |_| {});
        assert_eq!(run.outcome, StressOutcome::Stopped);
    }
}
