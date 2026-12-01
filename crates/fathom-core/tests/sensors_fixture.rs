//! hwmon + /proc/stat fixture for the live sampler.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use fathom_core::model::SensorKind;
use fathom_core::root::Root;
use fathom_core::sensors::Sampler;

fn put(base: &Path, rel: &str, body: &str) {
    let p = base.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

fn build(r: &Path) {
    // CPU: k10temp with Tctl + one CCD.
    put(r, "sys/class/hwmon/hwmon0/name", "k10temp\n");
    put(r, "sys/class/hwmon/hwmon0/temp1_input", "45250\n");
    put(r, "sys/class/hwmon/hwmon0/temp1_label", "Tctl\n");
    put(r, "sys/class/hwmon/hwmon0/temp3_input", "41000\n");
    put(r, "sys/class/hwmon/hwmon0/temp3_label", "Tccd1\n");

    // NVMe: hwmon device -> controller with model.
    put(
        r,
        "sys/devices/nvme/nvme0/model",
        "Samsung SSD 990 PRO 2TB\n",
    );
    put(r, "sys/devices/nvme/nvme0/hwmon1/name", "nvme\n");
    put(r, "sys/devices/nvme/nvme0/hwmon1/temp1_input", "38850\n");
    put(
        r,
        "sys/devices/nvme/nvme0/hwmon1/temp1_label",
        "Composite\n",
    );
    put(r, "sys/devices/nvme/nvme0/hwmon1/temp1_crit", "84850\n");
    symlink(
        "../../nvme0",
        r.join("sys/devices/nvme/nvme0/hwmon1/device"),
    )
    .unwrap();
    fs::create_dir_all(r.join("sys/class/hwmon")).unwrap();
    symlink(
        "../../devices/nvme/nvme0/hwmon1",
        r.join("sys/class/hwmon/hwmon1"),
    )
    .unwrap();

    // Motherboard Super I/O: two fans (one header empty), unlabeled voltage,
    // and a bogus temperature the driver reports for an unused input.
    put(r, "sys/class/hwmon/hwmon2/name", "nct6798\n");
    put(r, "sys/class/hwmon/hwmon2/fan1_input", "1180\n");
    put(r, "sys/class/hwmon/hwmon2/fan2_input", "0\n");
    put(r, "sys/class/hwmon/hwmon2/in1_input", "1016\n");
    put(r, "sys/class/hwmon/hwmon2/temp1_input", "33000\n");
    put(r, "sys/class/hwmon/hwmon2/temp1_label", "SYSTIN\n");
    put(r, "sys/class/hwmon/hwmon2/temp7_input", "-128000\n");
    put(r, "sys/class/hwmon/hwmon2/temp10_input", "29000\n");

    // AMD GPU: power via power1_average.
    put(r, "sys/class/hwmon/hwmon3/name", "amdgpu\n");
    put(r, "sys/class/hwmon/hwmon3/temp1_input", "52000\n");
    put(r, "sys/class/hwmon/hwmon3/temp1_label", "edge\n");
    put(r, "sys/class/hwmon/hwmon3/power1_average", "61000000\n");
    put(r, "sys/class/hwmon/hwmon3/power1_label", "PPT\n");

    // Battery hwmon must be skipped.
    put(r, "sys/class/hwmon/hwmon4/name", "BAT0\n");
    put(r, "sys/class/hwmon/hwmon4/in0_input", "12300\n");

    put(r, "sys/devices/system/cpu/online", "0-1\n");
    put(
        r,
        "sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
        "4500000\n",
    );
    put(
        r,
        "sys/devices/system/cpu/cpu1/cpufreq/scaling_cur_freq",
        "3500000\n",
    );
    put(
        r,
        "proc/meminfo",
        "MemTotal: 16000000 kB\nMemAvailable: 12000000 kB\n",
    );
    put(
        r,
        "proc/stat",
        "cpu  100 0 100 800 0 0 0 0\ncpu0 50 0 50 400 0 0 0 0\ncpu1 50 0 50 400 0 0 0 0\n",
    );
}

#[test]
fn live_sampling() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    build(r);
    let root = Root::at(r);
    let mut s = Sampler::new();

    let first = s.sample(&root);
    assert_eq!(first.cpu_usage, None, "no delta yet");
    assert_eq!(first.cpu_mhz, Some(4000));
    assert_eq!(first.memory_used_bytes, Some(4_000_000 * 1024));

    // cpu0 busy 100 of 100 jiffies, cpu1 idle → whole CPU 50%.
    put(
        r,
        "proc/stat",
        "cpu  200 0 100 900 0 0 0 0\ncpu0 150 0 50 400 0 0 0 0\ncpu1 50 0 50 500 0 0 0 0\n",
    );
    let f = s.sample(&root);
    assert_eq!(f.cpu_usage, Some(50.0));
    assert_eq!(f.cores[0].usage, Some(100.0));
    assert_eq!(f.cores[1].usage, Some(0.0));

    let find = |dev: &str, label: &str| {
        f.sensors
            .iter()
            .find(|x| x.device == dev && x.label == label)
    };
    let tctl = find("CPU", "CPU (Tctl)").expect("Tctl");
    assert_eq!(tctl.value, 45.25);
    assert!(find("CPU", "Core complex 1").is_some());

    let nvme = find("NVMe: Samsung SSD 990 PRO 2TB", "Drive").expect("nvme named via controller");
    assert_eq!((nvme.value, nvme.crit), (38.85, Some(84.85)));

    let board: Vec<_> = f
        .sensors
        .iter()
        .filter(|x| x.device == "Motherboard")
        .collect();
    let labels: Vec<_> = board.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "Fan 1",
            "Fan 2",
            "Voltage input 1",
            "SYSTIN",
            "Temperature 10"
        ],
        "natural order, -128 dropped"
    );
    assert!(
        board
            .iter()
            .any(|x| x.kind == SensorKind::Fan && x.value == 0.0),
        "empty header kept for the UI to judge"
    );
    assert!(
        !board
            .iter()
            .find(|x| x.label == "Voltage input 1")
            .unwrap()
            .labelled
    );

    let gpu_power = f
        .sensors
        .iter()
        .find(|x| x.chip == "amdgpu" && x.kind == SensorKind::Power)
        .unwrap();
    assert_eq!(
        (gpu_power.label.as_str(), gpu_power.value),
        ("GPU power", 61.0)
    );

    assert!(
        !f.sensors.iter().any(|x| x.chip == "BAT0"),
        "battery skipped"
    );
}
