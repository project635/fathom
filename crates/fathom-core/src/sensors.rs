//! Live sensors: hwmon (temperatures, fans, voltages, power, current), CPU
//! load and clocks, RAPL package power, and NVIDIA GPUs via nvidia-smi.
//!
//! `Sampler` keeps the previous CPU-time and energy counters, because load
//! and power are rates: each `sample()` reports the change since the last.

use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::model::{CoreLive, Sensor, SensorFrame, SensorKind};
use crate::root::{parse_cpu_list, Root};

const HWMON: &str = "/sys/class/hwmon";
const RAPL: &str = "/sys/class/powercap/intel-rapl:0";

#[derive(Default)]
pub struct Sampler {
    prev_stat: Option<HashMap<String, (u64, u64)>>, // cpu name -> (busy, total)
    prev_energy: Option<(u64, Instant)>,
    /// hwmon device names are resolved once (they need several sysfs reads).
    names: HashMap<String, (String, String)>, // hwmon dir -> (chip, device label)
    nvidia_smi: Option<bool>,
    /// DMI board vendor and name, read once, for motherboard voltage names.
    board: Option<(String, String)>,
}

impl Sampler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&mut self, root: &Root) -> SensorFrame {
        let mut frame = SensorFrame {
            at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            ..Default::default()
        };
        self.cpu(root, &mut frame);
        frame.cpu_power_w = self.rapl(root);
        frame.memory_used_bytes = memory_used(root);
        frame.sensors = self.hwmon(root);
        if root.is_live() {
            frame.sensors.extend(self.nvidia());
        }
        frame
    }

    /// Busy % per CPU from /proc/stat deltas, clocks from cpufreq.
    fn cpu(&mut self, root: &Root, frame: &mut SensorFrame) {
        let now = root
            .read("/proc/stat")
            .map(|t| parse_stat(&t))
            .unwrap_or_default();
        let usage = |name: &str| -> Option<f32> {
            let (b0, t0) = *self.prev_stat.as_ref()?.get(name)?;
            let (b1, t1) = *now.get(name)?;
            let dt = t1.checked_sub(t0)?;
            (dt > 0).then(|| (b1.saturating_sub(b0) as f32 / dt as f32 * 100.0).clamp(0.0, 100.0))
        };
        frame.cpu_usage = usage("cpu");

        let online = root
            .read("/sys/devices/system/cpu/online")
            .map(|s| parse_cpu_list(&s))
            .unwrap_or_default();
        let mut sum = 0u64;
        let mut n = 0u64;
        for cpu in online {
            let mhz = root
                .u64(&format!(
                    "/sys/devices/system/cpu/cpu{cpu}/cpufreq/scaling_cur_freq"
                ))
                .map(|khz| (khz / 1000) as u32);
            if let Some(m) = mhz {
                sum += m as u64;
                n += 1;
            }
            frame.cores.push(CoreLive {
                cpu,
                mhz,
                usage: usage(&format!("cpu{cpu}")),
            });
        }
        frame.cpu_mhz = (n > 0).then(|| (sum / n) as u32);
        self.prev_stat = Some(now);
    }

    /// Package power from the RAPL energy counter (µJ), handling wrap-around.
    /// The counter is root-only, so unprivileged reads simply get None.
    fn rapl(&mut self, root: &Root) -> Option<f32> {
        let e = root.u64(&format!("{RAPL}/energy_uj"))?;
        let now = Instant::now();
        let prev = self.prev_energy.replace((e, now));
        let (e0, t0) = prev?;
        let range = root
            .u64(&format!("{RAPL}/max_energy_range_uj"))
            .unwrap_or(u64::MAX);
        let de = if e >= e0 { e - e0 } else { range - e0 + e };
        let dt = now.duration_since(t0).as_secs_f64();
        (dt > 0.05).then(|| (de as f64 / 1e6 / dt) as f32)
    }

    fn hwmon(&mut self, root: &Root) -> Vec<Sensor> {
        let mut out = Vec::new();
        for dir in root.list(HWMON) {
            let base = format!("{HWMON}/{dir}");
            let (chip, device) = match self.names.get(&base) {
                Some(n) => n.clone(),
                None => {
                    let n = identify(root, &base);
                    self.names.insert(base.clone(), n.clone());
                    n
                }
            };
            if matches!(
                chip.as_str(),
                "BAT0" | "BAT1" | "ADP1" | "AC" | "ucsi_source_psy_USBC000:001"
            ) {
                continue; // batteries live on the Power page
            }
            let mut chip_sensors = read_chip(root, &base, &chip, &device);
            if crate::voltages::is_board_chip(&chip) {
                // Name and scale the board's voltage inputs (or mark them unscaled).
                let (vendor, product) = self.board.get_or_insert_with(|| {
                    let dmi = |f: &str| {
                        root.value(&format!("/sys/class/dmi/id/{f}"))
                            .unwrap_or_default()
                    };
                    (dmi("board_vendor"), dmi("board_name"))
                });
                let layout =
                    crate::voltages::board_for(crate::voltages::BOARDS, vendor, product, &chip);
                crate::voltages::apply(&mut chip_sensors, layout);
            }
            out.extend(chip_sensors);
        }
        out
    }

    /// NVIDIA GPUs through nvidia-smi (only present with the NVIDIA driver).
    fn nvidia(&mut self) -> Vec<Sensor> {
        if self.nvidia_smi == Some(false) {
            return Vec::new();
        }
        let out = std::process::Command::new("nvidia-smi")
            .args([
                "--query-gpu=index,name,temperature.gpu,fan.speed,power.draw,clocks.gr,clocks.mem,utilization.gpu",
                "--format=csv,noheader,nounits",
            ])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                self.nvidia_smi = Some(true);
                parse_nvidia_smi(&String::from_utf8_lossy(&o.stdout))
            }
            _ => {
                // Not installed or no NVIDIA GPU bound: stop asking.
                self.nvidia_smi = Some(false);
                Vec::new()
            }
        }
    }
}

/// /proc/stat cpu lines → (busy jiffies, total jiffies). Idle and iowait
/// count as not busy; guest time is already included in user.
pub fn parse_stat(text: &str) -> HashMap<String, (u64, u64)> {
    text.lines()
        .filter(|l| l.starts_with("cpu"))
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let name = f.next()?.to_string();
            let v: Vec<u64> = f.take(8).filter_map(|x| x.parse().ok()).collect();
            if v.len() < 5 {
                return None;
            }
            let total: u64 = v.iter().sum();
            let idle = v[3] + v[4];
            Some((name, (total - idle, total)))
        })
        .collect()
}

fn memory_used(root: &Root) -> Option<u64> {
    let t = root.read("/proc/meminfo").ok()?;
    let kib = |k: &str| -> Option<u64> {
        t.lines().find_map(|l| {
            let (key, v) = l.split_once(':')?;
            (key == k).then(|| v.split_whitespace().next()?.parse().ok())?
        })
    };
    Some((kib("MemTotal")? - kib("MemAvailable")?) * 1024)
}

/// (driver name, friendly device group) for an hwmon directory.
fn identify(root: &Root, base: &str) -> (String, String) {
    let chip = root
        .value(&format!("{base}/name"))
        .unwrap_or_else(|| "unknown".into());
    let dev = std::fs::canonicalize(root.path(&format!("{base}/device")))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let model = |rel: &str| root.value(&format!("{base}/{rel}"));
    let device = match chip.as_str() {
        "k10temp" | "coretemp" | "zenpower" | "via_cputemp" => "CPU".to_string(),
        "nvme" => match model("device/model") {
            Some(m) => format!("NVMe: {m}"),
            None => "NVMe drive".into(),
        },
        "drivetemp" => match model("device/model") {
            Some(m) => format!("Drive: {m}"),
            None => "SATA drive".into(),
        },
        "amdgpu" | "radeon" | "nouveau" | "i915" | "xe" => {
            // Graphics card name from the PCI ID database, when available.
            let addr = dev.rsplit('/').next().unwrap_or("").to_string();
            let ids = crate::ids::IdDb::pci(root);
            crate::collect::pci::device(root, &ids, &addr)
                .and_then(|d| d.name)
                .map(|n| format!("GPU: {n}"))
                .unwrap_or_else(|| "GPU".into())
        }
        "spd5118" | "jc42" | "ee1004" => {
            let addr = dev.rsplit('/').next().unwrap_or("");
            format!("Memory module ({addr})")
        }
        "acpitz" => "Motherboard (ACPI zone)".into(),
        "iwlwifi_1" | "iwlwifi" | "mt7921_phy0" | "mt7921e" => "Wi-Fi".into(),
        c if c.starts_with("nct6")
            || c.starts_with("it8")
            || c.starts_with("asus")
            || c.starts_with("gigabyte")
            || c.starts_with("w83")
            || c.starts_with("f71") =>
        {
            "Motherboard".into()
        }
        "dell_smm" | "thinkpad" | "hp" | "asus" | "applesmc" => "Laptop embedded controller".into(),
        other => other.to_string(),
    };
    (chip, device)
}

/// Read every *_input of one hwmon chip.
fn read_chip(root: &Root, base: &str, chip: &str, device: &str) -> Vec<Sensor> {
    let mut out = Vec::new();
    let mut files = root.list(base);
    files.sort_by_key(|f| natural_key(f));
    for f in files.iter().filter(|f| f.ends_with("_input")) {
        let stem = f.trim_end_matches("_input"); // e.g. "temp1", "fan2", "in0"
        let (prefix, kind, scale) = match stem.trim_end_matches(|c: char| c.is_ascii_digit()) {
            "temp" => ("temp", SensorKind::Temperature, 1000.0),
            "fan" => ("fan", SensorKind::Fan, 1.0),
            "in" => ("in", SensorKind::Voltage, 1000.0),
            "power" => ("power", SensorKind::Power, 1_000_000.0),
            "curr" => ("curr", SensorKind::Current, 1000.0),
            _ => continue,
        };
        let Some(raw) = root
            .read(&format!("{base}/{f}"))
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
        else {
            continue; // unreadable inputs (e.g. EIO on unpopulated channels)
        };
        let value = raw / scale;
        if !plausible(kind, value) {
            continue;
        }
        let num = &stem[prefix.len()..];
        let custom = root.value(&format!("{base}/{stem}_label"));
        let labelled = custom.is_some();
        let label = friendly_label(chip, kind, custom.as_deref(), num);
        let limit = |suffix: &str| {
            root.read(&format!("{base}/{stem}_{suffix}"))
                .ok()
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map(|v| v / scale)
                .filter(|&v| plausible(kind, v) && v > 0.0)
        };
        out.push(Sensor {
            id: format!("{chip}:{device}/{stem}"),
            device: device.to_string(),
            label,
            kind,
            value: (value * 100.0).round() / 100.0,
            max: limit("max"),
            crit: limit("crit"),
            chip: chip.to_string(),
            labelled,
            nominal: None,
            unscaled: false,
        });
    }
    // power*_average is what amdgpu exposes instead of power*_input.
    for f in files
        .iter()
        .filter(|f| f.starts_with("power") && f.ends_with("_average"))
    {
        let stem = f.trim_end_matches("_average");
        if files.iter().any(|x| x == &format!("{stem}_input")) {
            continue;
        }
        if let Some(w) = root.u64(&format!("{base}/{f}")).map(|uw| uw as f64 / 1e6) {
            let custom = root.value(&format!("{base}/{stem}_label"));
            out.push(Sensor {
                id: format!("{chip}:{device}/{stem}"),
                device: device.to_string(),
                label: friendly_label(chip, SensorKind::Power, custom.as_deref(), &stem[5..]),
                kind: SensorKind::Power,
                value: (w * 10.0).round() / 10.0,
                max: None,
                crit: None,
                chip: chip.to_string(),
                labelled: true,
                nominal: None,
                unscaled: false,
            });
        }
    }
    out
}

/// Drop sentinel and impossible values drivers report for unused inputs.
fn plausible(kind: SensorKind, v: f64) -> bool {
    match kind {
        SensorKind::Temperature => v > -40.0 && v < 150.0 && v != 0.0,
        SensorKind::Fan => (0.0..30_000.0).contains(&v),
        SensorKind::Voltage => v > 0.0 && v < 60.0,
        SensorKind::Power => (0.0..5_000.0).contains(&v),
        SensorKind::Current => (0.0..500.0).contains(&v),
        _ => true,
    }
}

/// Make driver labels readable; number unlabelled inputs.
fn friendly_label(chip: &str, kind: SensorKind, label: Option<&str>, num: &str) -> String {
    if let Some(l) = label {
        return match (chip, l) {
            ("k10temp", "Tctl") => "CPU (Tctl)".into(),
            ("k10temp", "Tdie") => "CPU die".into(),
            ("k10temp", l) if l.starts_with("Tccd") => format!("Core complex {}", &l[4..]),
            ("coretemp", l) if l.starts_with("Package id") => "Package".into(),
            ("nvme", "Composite") => "Drive".into(),
            ("amdgpu", "edge") => "GPU edge".into(),
            ("amdgpu", "junction") => "GPU hotspot".into(),
            ("amdgpu", "mem") => "GPU memory".into(),
            ("amdgpu", "vddgfx") => "GPU core voltage".into(),
            ("amdgpu", "PPT") => "GPU power".into(),
            _ => l.to_string(),
        };
    }
    let n = num.parse::<u32>().unwrap_or(0);
    match kind {
        SensorKind::Temperature if chip == "nvme" || chip == "drivetemp" => "Drive".into(),
        SensorKind::Temperature if matches!(chip, "nouveau" | "radeon") => "GPU".into(),
        SensorKind::Temperature if chip.starts_with("spd5118") || chip == "jc42" => "Module".into(),
        SensorKind::Temperature => format!("Temperature {n}"),
        SensorKind::Fan => format!("Fan {n}"),
        SensorKind::Voltage => format!("Voltage input {n}"),
        SensorKind::Power => "Power".into(),
        SensorKind::Current => format!("Current {n}"),
        _ => format!("Input {n}"),
    }
}

/// "temp10_input" sorts after "temp2_input".
fn natural_key(s: &str) -> (String, u32) {
    let alpha: String = s.chars().take_while(|c| !c.is_ascii_digit()).collect();
    let num: String = s[alpha.len()..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    (alpha, num.parse().unwrap_or(0))
}

/// nvidia-smi CSV (no header, no units):
/// index, name, temp °C, fan %, power W, graphics MHz, memory MHz, load %
pub fn parse_nvidia_smi(csv: &str) -> Vec<Sensor> {
    let mut out = Vec::new();
    for line in csv.lines() {
        let f: Vec<&str> = line.split(',').map(str::trim).collect();
        if f.len() < 8 {
            continue;
        }
        let device = format!("GPU: {}", f[1]);
        let mut push = |key: &str, label: &str, kind: SensorKind, raw: &str| {
            // "[N/A]" and "[Not Supported]" are skipped.
            if let Ok(v) = raw.parse::<f64>() {
                out.push(Sensor {
                    id: format!("nvidia{}/{key}", f[0]),
                    device: device.clone(),
                    label: label.into(),
                    kind,
                    value: v,
                    max: None,
                    crit: None,
                    chip: "nvidia".into(),
                    labelled: true,
                    nominal: None,
                    unscaled: false,
                });
            }
        };
        push("temp", "GPU", SensorKind::Temperature, f[2]);
        push("fan", "Fan speed", SensorKind::Percent, f[3]);
        push("power", "Power", SensorKind::Power, f[4]);
        push("clock_gr", "Graphics clock", SensorKind::Clock, f[5]);
        push("clock_mem", "Memory clock", SensorKind::Clock, f[6]);
        push("load", "Load", SensorKind::Percent, f[7]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_deltas() {
        let a = parse_stat("cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 50 0 50 400 0 0 0 0\n");
        assert_eq!(a["cpu"], (200, 1000));
        assert_eq!(a["cpu0"], (100, 500));
    }

    #[test]
    fn nvidia_csv() {
        let s = parse_nvidia_smi("0, NVIDIA GeForce RTX 4070 Ti, 45, 30, 28.51, 210, 405, 3\n1, Tesla T4, 40, [N/A], 15.2, 300, 5000, 0\n");
        let g0: Vec<_> = s.iter().filter(|x| x.id.starts_with("nvidia0")).collect();
        assert_eq!(g0.len(), 6);
        assert_eq!(g0[0].device, "GPU: NVIDIA GeForce RTX 4070 Ti");
        assert_eq!(g0[0].value, 45.0);
        assert_eq!(
            s.iter().filter(|x| x.id.starts_with("nvidia1")).count(),
            5,
            "N/A fan skipped"
        );
    }

    #[test]
    fn labels() {
        assert_eq!(
            friendly_label("k10temp", SensorKind::Temperature, Some("Tccd2"), "4"),
            "Core complex 2"
        );
        assert_eq!(
            friendly_label("nct6798", SensorKind::Fan, None, "2"),
            "Fan 2"
        );
        assert_eq!(
            friendly_label("nvme", SensorKind::Temperature, None, "1"),
            "Drive"
        );
        assert!(!plausible(SensorKind::Temperature, 127.5 + 30.0));
        assert!(!plausible(SensorKind::Temperature, -128.0));
    }
}
