//! Builds a fake /proc + /sys tree for an Intel hybrid desktop (8P/16T + 8E,
//! 24 threads, like a Core i7-13700K) and checks the collectors against it.

use std::fs;
use std::path::Path;

use fathom_core::model::{BootMode, DataSource};
use fathom_core::root::Root;

fn put(base: &Path, rel: &str, body: &str) {
    let p = base.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

#[allow(clippy::too_many_arguments)] // mirrors the sysfs fields one-to-one
fn cache(
    base: &Path,
    cpu: u32,
    idx: u32,
    level: u32,
    kind: &str,
    size: &str,
    ways: u32,
    shared: &str,
) {
    let d = format!("sys/devices/system/cpu/cpu{cpu}/cache/index{idx}");
    put(base, &format!("{d}/level"), &format!("{level}\n"));
    put(base, &format!("{d}/type"), &format!("{kind}\n"));
    put(base, &format!("{d}/size"), &format!("{size}\n"));
    put(
        base,
        &format!("{d}/ways_of_associativity"),
        &format!("{ways}\n"),
    );
    put(base, &format!("{d}/coherency_line_size"), "64\n");
    put(
        base,
        &format!("{d}/shared_cpu_list"),
        &format!("{shared}\n"),
    );
}

fn build(base: &Path) {
    let flags = "fpu cx8 cmov mmx fxsr sse sse2 lm nx lahf_lm cx16 popcnt pni ssse3 sse4_1 \
                 sse4_2 avx avx2 fma f16c bmi1 bmi2 abm movbe xsave aes vaes vmx ept avx_vnni hwp";
    let mut cpuinfo = String::new();
    for cpu in 0..24u32 {
        cpuinfo.push_str(&format!(
            "processor\t: {cpu}\nvendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 183\n\
             model name\t: 13th Gen Intel(R) Core(TM) i7-13700K\nstepping\t: 1\n\
             microcode\t: 0x12b\nphysical id\t: 0\ncpu cores\t: 16\nflags\t\t: {flags}\n\n"
        ));

        // P-cores: cpu 0..16 as 8 SMT pairs. E-cores: cpu 16..24, no SMT.
        let (siblings, l1d, l2, l2_shared) = if cpu < 16 {
            let first = cpu & !1;
            let s = format!("{}-{}", first, first + 1);
            (s.clone(), "48K", "2048K", s)
        } else {
            let cluster = 16 + ((cpu - 16) / 4) * 4;
            (
                cpu.to_string(),
                "32K",
                "4096K",
                format!("{}-{}", cluster, cluster + 3),
            )
        };
        let topo = format!("sys/devices/system/cpu/cpu{cpu}/topology");
        put(base, &format!("{topo}/physical_package_id"), "0\n");
        put(
            base,
            &format!("{topo}/core_cpus_list"),
            &format!("{siblings}\n"),
        );
        put(
            base,
            &format!("sys/devices/system/cpu/cpu{cpu}/cpufreq/cpuinfo_max_freq"),
            if cpu < 16 { "5400000\n" } else { "4200000\n" },
        );
        put(
            base,
            &format!("sys/devices/system/cpu/cpu{cpu}/cpufreq/cpuinfo_min_freq"),
            "800000\n",
        );

        cache(base, cpu, 0, 1, "Data", l1d, 12, &siblings);
        cache(base, cpu, 2, 2, "Unified", l2, 16, &l2_shared);
        cache(base, cpu, 3, 3, "Unified", "30720K", 12, "0-23");
    }
    put(base, "proc/cpuinfo", &cpuinfo);
    put(base, "sys/devices/system/cpu/online", "0-23\n");
    put(
        base,
        "sys/devices/system/cpu/cpu0/cpufreq/base_frequency",
        "3400000\n",
    );
    put(base, "sys/devices/cpu_core/cpus", "0-15\n");
    put(base, "sys/devices/cpu_atom/cpus", "16-23\n");

    put(
        base,
        "proc/meminfo",
        "MemTotal:       32768000 kB\nMemAvailable:   30000000 kB\nSwapTotal:             0 kB\n",
    );
    put(
        base,
        "sys/class/dmi/id/sys_vendor",
        "Micro-Star International Co., Ltd.\n",
    );
    put(
        base,
        "sys/class/dmi/id/product_name",
        "To Be Filled By O.E.M.\n",
    );
    put(
        base,
        "sys/class/dmi/id/board_name",
        "MAG Z790 TOMAHAWK WIFI (MS-7D91)\n",
    );
    put(base, "sys/class/dmi/id/chassis_type", "3\n");
    put(
        base,
        "sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c",
        "\x06\0\0\0\x01",
    );
    put(base, "proc/sys/kernel/osrelease", "6.17.8+deb13-amd64\n");
    put(
        base,
        "etc/os-release",
        "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\n",
    );
    put(base, "proc/uptime", "123.45 456.78\n");
}

#[test]
fn intel_hybrid_desktop() {
    let dir = tempfile::tempdir().unwrap();
    build(dir.path());
    let s = fathom_core::snapshot_from(&Root::at(dir.path()));

    assert_eq!(s.source, DataSource::Live);
    let c = &s.cpu;
    assert_eq!(c.vendor.as_deref(), Some("Intel"));
    assert_eq!(
        c.brand.as_deref(),
        Some("13th Gen Intel(R) Core(TM) i7-13700K")
    );
    assert_eq!(
        (c.family, c.model, c.stepping),
        (Some(6), Some(183), Some(1))
    );
    assert_eq!(c.logical_cpus, 24);
    assert_eq!(c.physical_cores, 16);
    assert_eq!(c.packages, 1);
    let h = c.hybrid.as_ref().expect("hybrid detected");
    assert_eq!((h.performance_cores, h.efficiency_cores), (8, 8));
    assert_eq!((h.performance_threads, h.efficiency_threads), (16, 8));
    assert_eq!(
        (c.base_mhz, c.min_mhz, c.max_mhz),
        (Some(3400), Some(800), Some(5400))
    );
    assert_eq!(c.x86_64_level, Some(3));
    assert!(c.features.iter().any(|f| f.flag == "vmx" && f.present));
    assert!(
        !c.features.iter().any(|f| f.flag == "svm"),
        "AMD-only flag hidden on Intel"
    );

    // (level, kind, size, instances, shared_by)
    let got: Vec<_> = c
        .caches
        .iter()
        .map(|k| {
            (
                k.level,
                k.kind.as_str(),
                k.size_kib,
                k.instances,
                k.shared_by,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (1, "data", 48, 8, 2),
            (1, "data", 32, 8, 1),
            (2, "unified", 4096, 2, 4),
            (2, "unified", 2048, 8, 2),
            (3, "unified", 30720, 1, 24),
        ]
    );

    assert_eq!(s.memory.total_bytes, Some(32768000 * 1024));
    assert_eq!(
        s.system.manufacturer.as_deref(),
        Some("Micro-Star International Co., Ltd.")
    );
    assert_eq!(s.system.product, None, "OEM placeholder dropped");
    assert_eq!(s.system.chassis.as_deref(), Some("Desktop"));
    assert_eq!(s.os.boot_mode, Some(BootMode::Uefi));
    assert_eq!(s.os.secure_boot, Some(true));
    assert_eq!(s.os.distro.as_deref(), Some("Debian GNU/Linux 13 (trixie)"));
    assert_eq!(s.os.uptime_secs, Some(123));
}

#[test]
fn empty_root_degrades_gracefully() {
    let dir = tempfile::tempdir().unwrap();
    let s = fathom_core::snapshot_from(&Root::at(dir.path()));
    assert_eq!(s.cpu.brand, None);
    assert_eq!(s.os.boot_mode, Some(BootMode::Legacy));
    assert_eq!(s.os.secure_boot, None);
    assert!(
        !s.notes.is_empty(),
        "missing sources are reported, not hidden"
    );
}

#[test]
fn sample_is_labelled() {
    let s = fathom_core::sample::snapshot();
    assert_eq!(s.source, DataSource::Sample);
    assert_eq!(s.cpu.x86_64_level, Some(4));
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"source\":\"sample\""));
}
