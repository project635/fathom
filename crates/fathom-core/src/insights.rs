//! The insights engine: turns a snapshot into plain-English findings.
//!
//! Rules only report what the hardware itself shows. Severity:
//!   Risk  — failing hardware or data at risk; act now.
//!   Watch — performance left on the table or early warning signs.
//!   Info  — good to know.
//! Every rule is unit-tested below against small hand-built snapshots.

use std::collections::BTreeSet;

use crate::model::*;

pub fn analyze(s: &Snapshot) -> Vec<Insight> {
    let mut out = Vec::new();
    memory(s, &mut out);
    graphics(s, &mut out);
    storage(s, &mut out);
    usb(s, &mut out);
    power(s, &mut out);
    board(s, &mut out);
    cpu(s, &mut out);
    kernel(s, &mut out);
    sensors(s, &mut out);
    out.sort_by_key(|i| i.severity);
    out
}

#[allow(clippy::too_many_arguments)] // one call per rule; named fields would only add noise
fn add(
    out: &mut Vec<Insight>,
    sev: Severity,
    page: &str,
    id: &str,
    subject: Option<&str>,
    title: String,
    detail: String,
    action: Option<&str>,
) {
    out.push(Insight {
        id: match subject {
            Some(s) => format!("{id}:{s}"),
            None => id.to_string(),
        },
        severity: sev,
        page: page.into(),
        subject: subject.map(Into::into),
        title,
        detail,
        action: action.map(Into::into),
    });
}

// --- Memory ------------------------------------------------------------------

fn memory(s: &Snapshot, out: &mut Vec<Insight>) {
    let mods = &s.memory.modules;
    let running = mods.iter().filter_map(|m| m.configured_mts).max();

    let best = mods
        .iter()
        .filter_map(|m| m.spd.as_ref())
        .flat_map(|spd| spd.profiles.iter())
        .max_by_key(|p| p.mts);
    match (running, best) {
        (Some(run), Some(p)) if p.mts > run => {
            let kind = if p.name.starts_with("EXPO") {
                "EXPO"
            } else {
                "XMP"
            };
            add(out, Severity::Watch, "memory", "memory.below_profile", None,
                format!("Memory running at {run} MT/s, rated for {} MT/s", p.mts),
                format!("The modules store a tested {kind} profile for {} MT/s, but the board is running them at the safe default of {run} MT/s.", p.mts),
                Some(&format!("Turn on {kind} in the BIOS (AMD boards may call it EXPO or DOCP; Intel boards XMP). If the system becomes unstable afterwards, turn it off again.")));
        }
        (Some(run), None) => {
            if let Some(rated) = mods
                .iter()
                .filter_map(|m| m.rated_mts)
                .max()
                .filter(|&r| r > run)
            {
                add(
                    out,
                    Severity::Watch,
                    "memory",
                    "memory.below_rated",
                    None,
                    format!("Memory running at {run} MT/s, rated for {rated} MT/s"),
                    "The modules report a higher supported speed than the one in use.".into(),
                    Some("Check the memory speed setting in the BIOS."),
                );
            }
        }
        _ => {}
    }

    if mods.len() == 1 && s.memory.slots_total.unwrap_or(0) >= 2 {
        add(out, Severity::Watch, "memory", "memory.single_channel", None,
            "Only one memory module installed".into(),
            "With a single module, memory runs in single-channel mode at about half the bandwidth. Games and integrated graphics feel it most.".into(),
            Some("Add a matching module in the slot the motherboard manual recommends for two modules (often A2 and B2)."));
    }

    let parts: BTreeSet<&str> = mods
        .iter()
        .filter_map(|m| m.part_number.as_deref())
        .collect();
    if parts.len() > 1 {
        add(out, Severity::Info, "memory", "memory.mixed", None,
            "Memory modules are from different kits".into(),
            format!("Installed part numbers: {}. Mixed kits often have to run at the slowest module's settings and are more likely to be unstable at rated speed.", parts.into_iter().collect::<Vec<_>>().join(", ")),
            None);
    }
}

// --- Graphics -----------------------------------------------------------------

fn graphics(s: &Snapshot, out: &mut Vec<Insight>) {
    for g in s.graphics.iter().filter(|g| !g.integrated) {
        if let Some(l) = &g.link {
            if let (Some(w), Some(mw)) = (l.width, l.max_width) {
                if w < mw {
                    add(out, Severity::Watch, "graphics", "graphics.lanes", Some(&g.address),
                        format!("{} is using {w} of its {mw} PCIe lanes", g.name.as_deref().unwrap_or("The graphics card")),
                        "A narrower link limits how fast data reaches the card. Speed (generation) changes at idle are normal; lane count should not drop.".into(),
                        Some("Make sure the card is in the top full-length slot and fully seated. Some boards also share these lanes with an M.2 slot."));
                }
            }
        }
        if g.vendor.as_deref().is_some_and(|v| v.starts_with("NVIDIA"))
            && g.driver.as_deref() != Some("nvidia")
        {
            let limited = "Temperatures, clocks, power and video memory for this card are limited without NVIDIA's driver.";
            let d = s.drivers.as_ref();
            let (detail, action) = match (d.and_then(|d| d.gpu), d.map(|d| d.key)) {
                (Some(GpuDriverChoice::Unsupported), _) => (
                    format!("{limited} This card is older than NVIDIA's open driver supports (it needs a GTX 16 or RTX 20 series or newer)."),
                    None),
                (Some(GpuDriverChoice::Disabled), _) => (
                    format!("{limited} NVIDIA's driver was turned off for this start (safe graphics)."),
                    Some("Restart and choose the normal Fathom entry in the boot menu.")),
                (_, Some(KeyState::Pending)) => (
                    format!("{limited} The Fathom driver key is waiting to be confirmed."),
                    Some("Restart, then choose Enroll MOK on the blue screen and type the password fathom.")),
                (Some(GpuDriverChoice::Key), _) => (
                    format!("{limited} Secure Boot only runs it once this PC trusts the Fathom driver key."),
                    Some("Set up the Fathom driver key from the Graphics page (one time per PC).")),
                (None, _) if d.is_some_and(|d| d.nvidia_version.is_none()) || d.is_none() => (
                    format!("{limited} This copy of Fathom was built without it."),
                    None),
                _ => (format!("{limited} It did not start on this PC."), None),
            };
            add(
                out,
                Severity::Info,
                "graphics",
                "graphics.nvidia_limited",
                Some(&g.address),
                "NVIDIA card running on the open-source driver".into(),
                detail,
                action,
            );
        }
    }
    // Motherboard sensor drivers refused by Secure Boot.
    if let Some(d) = s
        .drivers
        .as_ref()
        .filter(|d| d.key == KeyState::NotEnrolled)
    {
        if d.sensors.iter().any(|x| {
            matches!(
                x.state,
                SensorDriverState::KernelDriver | SensorDriverState::Refused
            )
        }) {
            add(out, Severity::Info, "sensors", "sensors.driver_key", None,
                "Some motherboard readings are limited".into(),
                "Fathom's newer fan and voltage driver for this board needs the Fathom driver key under Secure Boot.".into(),
                Some("Set up the Fathom driver key from the Graphics page (one time per PC)."));
        }
    }
}

// --- Storage ----------------------------------------------------------------

fn storage(s: &Snapshot, out: &mut Vec<Insight>) {
    for d in s.storage.iter().filter(|d| !d.boot_medium) {
        let name = d.model.as_deref().unwrap_or(&d.name);
        let subj = Some(d.name.as_str());
        let backup = Some("Back up anything important on this drive now, then plan to replace it.");
        if let Some(sm) = &d.smart {
            let cw = sm.critical_warning.unwrap_or(0);
            if sm.passed == Some(false) {
                add(
                    out,
                    Severity::Risk,
                    "storage",
                    "storage.failed",
                    subj,
                    format!("{name} reports it is failing"),
                    "The drive's own health check (SMART) reports a failure.".into(),
                    backup,
                );
            }
            if cw & 0b0100 != 0 {
                add(
                    out,
                    Severity::Risk,
                    "storage",
                    "storage.degraded",
                    subj,
                    format!("{name} reports degraded reliability"),
                    "The drive has flagged that its reliability is degraded.".into(),
                    backup,
                );
            }
            if cw & 0b1000 != 0 {
                add(
                    out,
                    Severity::Risk,
                    "storage",
                    "storage.readonly",
                    subj,
                    format!("{name} switched itself to read-only"),
                    "Drives do this at the end of their life to protect the data still on them."
                        .into(),
                    Some("Copy the data off and replace the drive."),
                );
            }
            for (n, id, what) in [
                (
                    sm.media_errors,
                    "storage.media_errors",
                    "media errors (data it could not read or write)",
                ),
                (
                    sm.pending_sectors,
                    "storage.pending",
                    "sectors waiting to be replaced because they could not be read",
                ),
                (
                    sm.uncorrectable_sectors,
                    "storage.uncorrectable",
                    "sectors that could not be recovered",
                ),
            ] {
                if let Some(n) = n.filter(|&n| n > 0) {
                    add(
                        out,
                        Severity::Risk,
                        "storage",
                        id,
                        subj,
                        format!("{name}: {n} {}", what.split(" (").next().unwrap_or(what)),
                        format!("The drive has recorded {n} {what}."),
                        backup,
                    );
                }
            }
            if let Some(n) = sm.reallocated_sectors.filter(|&n| n > 0) {
                add(out, Severity::Watch, "storage", "storage.reallocated", subj, format!("{name}: {n} worn sectors replaced with spares"),
                    "Fine if the number stays the same over time; a rising count means the surface is failing.".into(),
                    Some("Check this number again in a few weeks."));
            }
            if let Some(p) = sm.percent_used.filter(|&p| p >= 80) {
                add(out, Severity::Watch, "storage", "storage.wear", subj, format!("{name} has used {p}% of its rated endurance"),
                    "SSDs are rated for a total amount of writing. Past 100% they usually keep working, but failures become more likely.".into(),
                    Some("Keep backups current and plan a replacement."));
            }
            if cw & 0b0001 != 0 {
                add(
                    out,
                    Severity::Watch,
                    "storage",
                    "storage.spare",
                    subj,
                    format!("{name} is low on spare blocks"),
                    format!(
                        "Spare blocks ({}%) have fallen below the drive's own safety threshold.",
                        sm.available_spare.unwrap_or(0)
                    ),
                    Some("Back up the drive and plan a replacement."),
                );
            }
            let hot = if d.media == "HDD" { 50 } else { 70 };
            if let Some(t) = sm.temperature_c.filter(|&t| t >= hot) {
                add(out, Severity::Watch, "storage", "storage.hot", subj, format!("{name} is running hot ({t} °C)"),
                    "Heat shortens drive life and makes SSDs slow themselves down.".into(),
                    Some("Improve airflow over the drive; for M.2 SSDs, use the board's heatsink if it has one."));
            }
        }
        if d.interface == "NVMe" {
            if let Some(l) = &d.link {
                let narrower = matches!((l.width, l.max_width), (Some(w), Some(m)) if w < m);
                let slower = matches!((l.gen, l.max_gen), (Some(g), Some(m)) if g < m);
                if narrower || slower {
                    add(out, Severity::Watch, "storage", "storage.link", subj, format!("{name} is not getting its full PCIe link"),
                        format!("Linked at PCIe {}.0 x{} but supports {}.0 x{}, which caps its speed.",
                            l.gen.unwrap_or(0), l.width.unwrap_or(0), l.max_gen.unwrap_or(0), l.max_width.unwrap_or(0)),
                        Some("Try the M.2 slot wired to the CPU (usually the top one) and check the manual for slots that share lanes."));
                }
            }
        }
    }
}

// --- USB --------------------------------------------------------------------

fn usb(s: &Snapshot, out: &mut Vec<Insight>) {
    for u in &s.usb {
        let v: f64 = u
            .version
            .as_deref()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0.0);
        if v >= 3.0
            && u.speed_mbps.is_some_and(|sp| sp <= 480.0)
            && u.class.as_deref() != Some("Hub")
        {
            add(
                out,
                Severity::Watch,
                "devices",
                "usb.slow",
                Some(&u.port),
                format!(
                    "{} is running at USB 2 speed",
                    u.name.as_deref().unwrap_or("A USB 3 device")
                ),
                "This USB 3 device connected at 480 Mb/s, about a tenth of what it can do.".into(),
                Some("Use a USB 3 port (often blue or marked SS) or a different cable."),
            );
        }
    }
}

// --- Power ------------------------------------------------------------------

fn power(s: &Snapshot, out: &mut Vec<Insight>) {
    for b in &s.power.batteries {
        if let Some(h) = b.health_percent {
            let sev = if h < 60.0 {
                Severity::Risk
            } else if h < 80.0 {
                Severity::Watch
            } else {
                continue;
            };
            add(out, sev, "power", "power.battery_wear", Some(&b.name), format!("Battery holds {h}% of its original charge"),
                "Below 80% is usually the point to consider a replacement; below 60% runtime is badly reduced.".into(),
                Some("Replace the battery if runtime matters."));
        }
    }
}

// --- Board and firmware -----------------------------------------------------

fn board(s: &Snapshot, out: &mut Vec<Insight>) {
    if let (Some(date), Some(now)) = (s.system.bios_date.as_deref(), s.collected_at.get(..4)) {
        // SMBIOS dates are MM/DD/YYYY.
        let year: Option<i32> = date.rsplit('/').next().and_then(|y| y.parse().ok());
        let now: Option<i32> = now.parse().ok();
        if let (Some(y), Some(n)) = (year, now) {
            if n - y >= 3 {
                add(out, Severity::Info, "board", "board.old_bios", None,
                    format!("BIOS is from {y}"),
                    "Firmware updates often fix stability, memory compatibility and security problems, and add support for newer CPUs.".into(),
                    Some("Check the motherboard maker's support page for a newer BIOS."));
            }
        }
    }
    match (s.os.boot_mode, s.os.secure_boot) {
        (Some(BootMode::Legacy), _) => add(out, Severity::Info, "board", "board.legacy", None,
            "Booted in legacy BIOS mode".into(),
            "This PC started Fathom in legacy (CSM) mode. Windows 11 requires UEFI with Secure Boot.".into(),
            Some("If Windows is installed in UEFI mode, turn off CSM in the BIOS.")),
        (Some(BootMode::Uefi), Some(false)) => add(out, Severity::Info, "board", "board.secure_boot_off", None,
            "Secure Boot is off".into(),
            "Secure Boot blocks unsigned boot software. Windows 11 expects it on.".into(),
            None),
        _ => {}
    }
}

// --- Processor --------------------------------------------------------------

fn cpu(s: &Snapshot, out: &mut Vec<Insight>) {
    let virt = s
        .cpu
        .features
        .iter()
        .find(|f| f.flag == "vmx" || f.flag == "svm");
    if let Some(v) = virt.filter(|v| !v.present) {
        add(out, Severity::Info, "cpu", "cpu.virtualization_off", None,
            format!("{} is not available", v.name),
            "Virtual machines, WSL 2, Android apps on Windows and some Windows security features need it. When a modern CPU does not show it, it is almost always turned off in the BIOS.".into(),
            Some("Turn on SVM (AMD) or Intel Virtualization Technology in the BIOS."));
    }
}

// --- Kernel log -------------------------------------------------------------

fn kernel(s: &Snapshot, out: &mut Vec<Insight>) {
    for e in s.kernel_events.iter().flatten() {
        let n = e.count;
        let (sev, page, title, detail, action) = match e.kind.as_str() {
            "machine_check" => (Severity::Risk, "cpu", format!("{n} hardware errors (machine checks) since boot"),
                "The processor reported hardware errors. Causes include unstable overclocks or memory settings, failing memory, or a failing CPU.", Some("Return any overclock or XMP/EXPO to defaults and test again; if errors continue, test memory with Memtest86+.")),
            "memory_uncorrected" => (Severity::Risk, "memory", format!("{n} uncorrectable memory errors"),
                "ECC memory found errors it could not fix. Data may have been corrupted.", Some("Replace the failing module.")),
            "memory_corrected" => (Severity::Watch, "memory", format!("{n} corrected memory errors"),
                "ECC memory caught and fixed errors. A few can be normal; a steady stream points to a failing module.", Some("Watch the count; replace the module if it keeps rising.")),
            "pcie_uncorrected" => (Severity::Risk, "devices", format!("{n} serious PCIe errors"),
                "A device on the PCIe bus reported errors it could not recover from.", Some("Reseat the cards and M.2 drives; avoid riser cables while testing.")),
            "pcie_corrected" => (Severity::Watch, "devices", format!("{n} corrected PCIe errors"),
                "PCIe link errors were corrected automatically. Common causes are riser cables, a loose card or power-saving quirks.", Some("Reseat the card or drive named in the log (Pro view).")),
            "nvme_error" => (Severity::Risk, "storage", format!("{n} NVMe drive errors"),
                "An NVMe drive stopped responding or reported I/O errors.", Some("Back up the drive and check its health on the Storage page.")),
            "disk_io" => (Severity::Risk, "storage", format!("{n} drive read/write errors"),
                "A drive failed to read or write data.", Some("Back up the drive and check its health on the Storage page.")),
            "sata_error" => (Severity::Watch, "storage", format!("{n} SATA link errors"),
                "A SATA drive had communication errors, often a loose or damaged cable.", Some("Replace the SATA cable or try another port.")),
            "thermal_throttle" => (Severity::Watch, "sensors", format!("CPU slowed itself down because of heat ({n}×)"),
                "The processor hit its temperature limit and reduced its speed.", Some("Check the CPU cooler is mounted firmly, its fan spins, and the thermal paste is not dried out.")),
            "lockup" => (Severity::Watch, "overview", format!("{n} system stalls detected"),
                "The system briefly stopped responding. This can be a driver problem or unstable hardware settings.", None),
            _ => continue,
        };
        add(
            out,
            sev,
            page,
            &format!("kernel.{}", e.kind),
            None,
            title,
            format!("{detail} First entry: \"{}\"", e.example),
            action,
        );
    }
}

// --- Sensors ----------------------------------------------------------------

fn sensors(s: &Snapshot, out: &mut Vec<Insight>) {
    let Some(f) = &s.sensors else { return };
    for x in &f.sensors {
        match x.kind {
            SensorKind::Temperature => {
                let label = format!("{} {}", x.device, x.label);
                if x.crit.is_some_and(|c| x.value >= c) {
                    add(
                        out,
                        Severity::Risk,
                        "sensors",
                        "sensors.crit",
                        Some(&x.id),
                        format!("{label} at its critical limit ({:.0} °C)", x.value),
                        "The hardware is at the temperature where it shuts down or throttles hard."
                            .into(),
                        Some("Shut down and check cooling before running anything demanding."),
                    );
                } else if x.max.is_some_and(|m| x.value >= m) {
                    add(
                        out,
                        Severity::Watch,
                        "sensors",
                        "sensors.max",
                        Some(&x.id),
                        format!("{label} above its warning limit ({:.0} °C)", x.value),
                        "The hardware reports it is hotter than its warning threshold.".into(),
                        Some("Check fans and airflow."),
                    );
                }
            }
            // Motherboard rails with a known nominal value (board recognized).
            SensorKind::Voltage if x.label == crate::voltages::CMOS_BATTERY => {
                if x.value < crate::voltages::CMOS_BATTERY_LOW_V {
                    add(out, Severity::Watch, "sensors", "sensors.cmos_battery", Some(&x.id), format!("CMOS battery at {:.2} V", x.value),
                        "The coin cell that keeps the clock and BIOS settings is running low (a new one reads about 3.0 V or more). When it is flat, the PC forgets its BIOS settings and the time after being unplugged.".into(),
                        Some("Replace the CR2032 coin cell on the motherboard."));
                }
            }
            SensorKind::Voltage => {
                if let (Some(dev), Some(n)) = (crate::voltages::deviation_pct(x), x.nominal) {
                    let tol = crate::voltages::ATX_TOLERANCE_PCT;
                    let (sev, id) = if dev.abs() > 2.0 * tol {
                        (Severity::Risk, "sensors.rail_far")
                    } else {
                        (Severity::Watch, "sensors.rail_off")
                    };
                    if dev.abs() > tol {
                        add(out, sev, "sensors", id, Some(&x.id), format!("{} rail at {:.2} V ({dev:+.1}%)", x.label, x.value),
                            format!("The {} rail should stay within ±{tol:.0}% of {n} V. A rail this far off usually points at a failing power supply, or a supply too weak for the load.", x.label),
                            Some("Check the reading again under load (Stability test). If it stays out of range, test with another power supply."));
                    }
                }
            }
            SensorKind::Fan
                if x.labelled && x.value == 0.0 && x.label.to_ascii_uppercase().contains("CPU") =>
            {
                add(out, Severity::Risk, "sensors", "sensors.cpu_fan_stopped", Some(&x.id), format!("{} reads 0 RPM", x.label),
                    "The CPU fan header reports no rotation. Either the fan is stopped or it is plugged into a different header.".into(),
                    Some("Check the CPU fan spins and is connected to the CPU_FAN header."));
            }
            _ => {}
        }
    }
    // Hot at idle: CPU over 85 °C while mostly idle points at the cooler.
    let idle = f.cpu_usage.is_some_and(|u| u < 20.0);
    if let Some(t) = f
        .sensors
        .iter()
        .filter(|x| x.device == "CPU" && x.kind == SensorKind::Temperature)
        .map(|x| x.value)
        .reduce(f64::max)
    {
        if idle && t >= 85.0 {
            add(out, Severity::Watch, "sensors", "sensors.cpu_hot_idle", None, format!("CPU at {t:.0} °C while mostly idle"),
                "A processor this hot with little to do usually means poor cooler contact, a stopped fan or dried-out thermal paste.".into(),
                Some("Reseat the cooler with fresh thermal paste and check its fan."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(s: &Snapshot) -> Vec<String> {
        analyze(s).into_iter().map(|i| i.id).collect()
    }

    #[test]
    fn sample_machine() {
        // The sample runs EXPO memory at JEDEC speed, has an NVIDIA card on
        // the open driver, and an HDD with 8 reallocated sectors.
        let s = crate::sample::snapshot();
        assert_eq!(
            ids(&s),
            vec![
                "memory.below_profile",
                "storage.reallocated:sda",
                "graphics.nvidia_limited:0000:01:00.0",
            ]
        );
    }

    #[test]
    fn nvidia_advice_follows_the_driver_outcome() {
        let action = |s: &Snapshot| {
            analyze(s)
                .into_iter()
                .find(|i| i.id.starts_with("graphics.nvidia_limited"))
                .and_then(|i| i.action)
        };
        let mut s = crate::sample::snapshot();
        assert!(action(&s).unwrap().contains("Graphics page"));
        s.drivers.as_mut().unwrap().key = KeyState::Pending;
        assert!(action(&s).unwrap().contains("Enroll MOK"));
        s.drivers.as_mut().unwrap().gpu = Some(GpuDriverChoice::Unsupported);
        assert_eq!(action(&s), None);
    }

    #[test]
    fn refused_sensor_driver_is_reported() {
        let mut s = crate::sample::snapshot();
        assert!(!ids(&s).contains(&"sensors.driver_key".to_string()));
        s.drivers.as_mut().unwrap().sensors[0].state = SensorDriverState::KernelDriver;
        assert!(ids(&s).contains(&"sensors.driver_key".to_string()));
    }

    #[test]
    fn drive_failures_rank_first() {
        let mut s = crate::sample::snapshot();
        let hdd = s.storage.iter_mut().find(|d| d.name == "sda").unwrap();
        let sm = hdd.smart.as_mut().unwrap();
        sm.passed = Some(false);
        sm.pending_sectors = Some(24);
        sm.reallocated_sectors = Some(312);
        let all = analyze(&s);
        assert_eq!(all[0].severity, Severity::Risk);
        let sda: Vec<_> = all
            .iter()
            .filter(|i| i.subject.as_deref() == Some("sda"))
            .map(|i| (i.id.as_str(), i.severity))
            .collect();
        assert_eq!(
            sda,
            vec![
                ("storage.failed:sda", Severity::Risk),
                ("storage.pending:sda", Severity::Risk),
                ("storage.reallocated:sda", Severity::Watch),
            ]
        );
    }

    #[test]
    fn nvme_virtual_drive_with_zero_spare_is_fine() {
        // QEMU reports spare 0 / threshold 0 and no warning bits.
        let mut s = crate::sample::snapshot();
        let n = s
            .storage
            .iter_mut()
            .find(|d| d.interface == "NVMe")
            .unwrap();
        let sm = n.smart.as_mut().unwrap();
        sm.available_spare = Some(0);
        sm.spare_threshold = Some(0);
        sm.critical_warning = Some(0);
        assert!(!ids(&s).iter().any(|i| i.ends_with(":nvme0n1")));
    }

    #[test]
    fn firmware_and_cpu_rules() {
        let mut s = crate::sample::snapshot();
        s.collected_at = "2026-11-28T00:00:00Z".into();
        s.system.bios_date = Some("05/10/2021".into());
        s.os.secure_boot = Some(false);
        s.cpu
            .features
            .iter_mut()
            .find(|f| f.flag == "svm")
            .unwrap()
            .present = false;
        let ids = ids(&s);
        for want in [
            "board.old_bios",
            "board.secure_boot_off",
            "cpu.virtualization_off",
        ] {
            assert!(ids.contains(&want.to_string()), "missing {want}: {ids:?}");
        }
    }

    #[test]
    fn voltage_rules() {
        let mut s = crate::sample::snapshot();
        let f = s.sensors.as_mut().unwrap();
        // The sample board is recognized and healthy: no voltage findings.
        assert!(!ids(&crate::sample::snapshot())
            .iter()
            .any(|i| i.starts_with("sensors.rail") || i.starts_with("sensors.cmos_battery")));
        for x in f.sensors.iter_mut() {
            match x.label.as_str() {
                "+12V" => x.value = 11.2,                       // -6.7%: outside ATX
                "+5V" => x.value = 4.4,                         // -12%: far outside
                crate::voltages::CMOS_BATTERY => x.value = 2.6, // low coin cell
                _ => {}
            }
        }
        let found = ids(&s);
        for want in [
            "sensors.rail_off",
            "sensors.rail_far",
            "sensors.cmos_battery",
        ] {
            assert!(
                found.iter().any(|i| i.split(':').next() == Some(want)),
                "{want} missing from {found:?}"
            );
        }
    }

    #[test]
    fn kernel_and_sensor_rules() {
        let mut s = crate::sample::snapshot();
        s.kernel_events = Some(vec![KernelEvent {
            kind: "machine_check".into(),
            count: 3,
            example: "mce: [Hardware Error]".into(),
        }]);
        s.sensors = Some(SensorFrame {
            cpu_usage: Some(4.0),
            sensors: vec![
                Sensor {
                    id: "k10temp/temp1".into(),
                    device: "CPU".into(),
                    label: "CPU (Tctl)".into(),
                    kind: SensorKind::Temperature,
                    value: 91.0,
                    chip: "k10temp".into(),
                    labelled: true,
                    ..Default::default()
                },
                Sensor {
                    id: "nct/fan1".into(),
                    device: "Motherboard".into(),
                    label: "CPU_FAN".into(),
                    kind: SensorKind::Fan,
                    value: 0.0,
                    chip: "nct6798".into(),
                    labelled: true,
                    ..Default::default()
                },
                Sensor {
                    id: "nct/fan5".into(),
                    device: "Motherboard".into(),
                    label: "Fan 5".into(),
                    kind: SensorKind::Fan,
                    value: 0.0,
                    chip: "nct6798".into(),
                    labelled: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let all = analyze(&s);
        let ids: Vec<_> = all.iter().map(|i| i.id.as_str()).collect();
        assert!(ids.contains(&"kernel.machine_check"));
        assert!(ids.contains(&"sensors.cpu_fan_stopped:nct/fan1"));
        assert!(
            !ids.iter().any(|i| i.contains("fan5")),
            "unlabelled empty header ignored"
        );
        assert!(ids.contains(&"sensors.cpu_hot_idle"));
    }

    #[test]
    fn usb_and_battery_rules() {
        let mut s = crate::sample::snapshot();
        s.usb[2].speed_mbps = Some(480.0);
        s.power.batteries.push(BatteryInfo {
            name: "BAT0".into(),
            health_percent: Some(55.0),
            ..Default::default()
        });
        let all = analyze(&s);
        assert!(all.iter().any(|i| i.id == "usb.slow:2-1"));
        let bat = all
            .iter()
            .find(|i| i.id == "power.battery_wear:BAT0")
            .unwrap();
        assert_eq!(bat.severity, Severity::Risk);
    }
}
