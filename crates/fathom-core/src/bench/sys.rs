//! System plumbing for benchmarks: CPU lists and pinning, maximum-performance
//! mode for the run (restored afterwards), and throttle/temperature watching.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::root::Root;

/// Pin the calling thread to one logical CPU (best effort).
pub fn pin_to_cpu(cpu: usize) {
    // SAFETY: cpu_set_t is plain data; sched_setaffinity(0) targets this thread.
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        libc::CPU_SET(cpu, &mut set);
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}

/// Logical CPUs this process may run on.
pub fn online_cpus() -> Vec<usize> {
    // SAFETY: as above; sched_getaffinity fills `set`.
    let set = unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &mut set) != 0 {
            return (0..std::thread::available_parallelism().map_or(1, |n| n.get())).collect();
        }
        set
    };
    // SAFETY: reading bits of an initialized cpu_set_t.
    (0..libc::CPU_SETSIZE as usize)
        .filter(|&c| unsafe { libc::CPU_ISSET(c, &set) })
        .collect()
}

/// One logical CPU per physical core (the first SMT sibling), so per-core
/// cache tests do not share a core's L1/L2 between two threads.
pub fn one_per_core(root: &Root, cpus: &[usize]) -> Vec<usize> {
    let mut seen = std::collections::BTreeSet::new();
    cpus.iter()
        .copied()
        .filter(|c| {
            let sib = root.value(&format!(
                "/sys/devices/system/cpu/cpu{c}/topology/thread_siblings_list"
            ));
            seen.insert(sib.unwrap_or_else(|| c.to_string()))
        })
        .collect()
}

/// While alive, every CPU runs with the "performance" governor and energy
/// preference; the previous settings come back on drop. Needs root; without
/// it nothing changes and `active` is false.
pub struct PerformanceMode {
    saved: Vec<(String, String)>,
    pub active: bool,
}

impl PerformanceMode {
    pub fn enable(cpus: &[usize]) -> PerformanceMode {
        let mut saved = Vec::new();
        for c in cpus {
            for (file, want) in [
                ("scaling_governor", "performance"),
                ("energy_performance_preference", "performance"),
            ] {
                let path = format!("/sys/devices/system/cpu/cpu{c}/cpufreq/{file}");
                let Ok(old) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let old = old.trim().to_string();
                if old != want && std::fs::write(&path, want).is_ok() {
                    saved.push((path, old));
                }
            }
        }
        let active = !saved.is_empty();
        PerformanceMode { saved, active }
    }
}

impl Drop for PerformanceMode {
    fn drop(&mut self) {
        // Governor first: the energy preference can only change under it.
        for (path, old) in self.saved.iter().rev() {
            let _ = std::fs::write(path, old);
        }
    }
}

/// Intel's per-core thermal throttle event counters (absent on AMD).
pub fn throttle_events(root: &Root) -> u64 {
    root.list("/sys/devices/system/cpu")
        .iter()
        .filter(|n| n.starts_with("cpu") && n[3..].chars().all(|c| c.is_ascii_digit()))
        .filter_map(|n| {
            root.u64(&format!(
                "/sys/devices/system/cpu/{n}/thermal_throttle/core_throttle_count"
            ))
        })
        .sum()
}

/// Highest CPU temperature right now, from the CPU's own hwmon sensor.
pub fn cpu_temp_c(root: &Root) -> Option<f64> {
    root.list("/sys/class/hwmon")
        .iter()
        .filter(|h| {
            let name = root
                .value(&format!("/sys/class/hwmon/{h}/name"))
                .unwrap_or_default();
            matches!(name.as_str(), "k10temp" | "coretemp" | "zenpower")
        })
        .flat_map(|h| {
            root.list(&format!("/sys/class/hwmon/{h}"))
                .into_iter()
                .filter(|f| f.starts_with("temp") && f.ends_with("_input"))
                .filter_map(move |f| root.u64(&format!("/sys/class/hwmon/{h}/{f}")))
                .collect::<Vec<_>>()
        })
        .map(|milli| milli as f64 / 1000.0)
        .fold(None, |m: Option<f64>, t| Some(m.map_or(t, |m| m.max(t))))
}

/// Watches temperature and throttling in the background for the whole run.
pub struct Watch {
    stop: Arc<AtomicBool>,
    max_temp: Arc<Mutex<Option<f64>>>,
    handle: Option<JoinHandle<()>>,
    throttle_start: u64,
}

impl Watch {
    pub fn start() -> Watch {
        let root = Root::live();
        let stop = Arc::new(AtomicBool::new(false));
        let max_temp = Arc::new(Mutex::new(None));
        let (s, m) = (stop.clone(), max_temp.clone());
        let handle = std::thread::spawn(move || {
            let root = Root::live();
            while !s.load(Ordering::Relaxed) {
                if let Some(t) = cpu_temp_c(&root) {
                    let mut g = m.lock().unwrap_or_else(|p| p.into_inner());
                    *g = Some(g.map_or(t, |old: f64| old.max(t)));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        Watch {
            stop,
            max_temp,
            handle: Some(handle),
            throttle_start: throttle_events(&root),
        }
    }

    /// (throttled, highest temperature seen)
    pub fn finish(mut self) -> (bool, Option<f64>) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let throttled = throttle_events(&Root::live()) > self.throttle_start;
        let t = *self.max_temp.lock().unwrap_or_else(|p| p.into_inner());
        (throttled, t)
    }
}

/// True when the machine is running on battery (any AC adapter offline).
pub fn on_battery(root: &Root) -> bool {
    root.list("/sys/class/power_supply").iter().any(|p| {
        root.value(&format!("/sys/class/power_supply/{p}/type"))
            .as_deref()
            == Some("Mains")
            && root
                .value(&format!("/sys/class/power_supply/{p}/online"))
                .as_deref()
                == Some("0")
    })
}
