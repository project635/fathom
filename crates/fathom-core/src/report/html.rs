//! The report as one self-contained HTML document (no scripts, no external
//! files): screen and print styles, page 1 in plain words, then detail.
//! WeasyPrint turns the same document into the PDF.

use std::fmt::Write as _;

use super::{pc_label, Report, Verdict};
use crate::bench::model::{BenchGroup, BenchRun};
use crate::model::{Severity, Snapshot};
use crate::stress::model::{StressOutcome, StressRun};

/// HTML-escape text.
fn e(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn gb(bytes: u64) -> String {
    let g = bytes as f64 / 1e9;
    if g >= 1000.0 {
        format!("{:.2} TB", g / 1000.0)
    } else if g >= 10.0 {
        format!("{g:.0} GB")
    } else {
        format!("{g:.1} GB")
    }
}

fn gib(bytes: u64) -> String {
    format!("{:.0} GB", bytes as f64 / (1u64 << 30) as f64)
}

fn num(v: f64) -> String {
    let a = v.abs();
    let s = if a >= 100.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    };
    // Thousands separators on the integer part.
    let (int, frac) = s
        .split_once('.')
        .map_or((s.as_str(), None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) && c != '-' {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{out}.{f}"),
        None => out,
    }
}

fn duration(s: f64) -> String {
    let (h, m) = ((s / 3600.0) as u64, ((s % 3600.0) / 60.0) as u64);
    if h > 0 {
        format!("{h} h {m} min")
    } else if m > 0 {
        format!("{m} min")
    } else {
        format!("{s:.0} s")
    }
}

fn date(iso: &str) -> String {
    // "2026-11-29T15:30:12Z" -> "2026-11-29 15:30 UTC"
    let d = iso.replace('T', " ");
    format!("{} UTC", d.get(..16).unwrap_or(&d))
}

/// Label/value rows, skipping values that are not known.
fn rows(out: &mut String, items: &[(&str, Option<String>)]) {
    out.push_str("<table class=kv><tbody>");
    for (k, v) in items {
        if let Some(v) = v {
            let _ = write!(out, "<tr><th scope=row>{}</th><td>{}</td></tr>", e(k), e(v));
        }
    }
    out.push_str("</tbody></table>");
}

pub(super) fn render(r: &Report) -> String {
    let s = &r.snapshot;
    let mut o = String::with_capacity(64 << 10);
    let label = pc_label(s);
    let _ = write!(
        o,
        "<!DOCTYPE html><html lang=en><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">\
         <title>Fathom report: {}</title><style>{CSS}</style></head><body><main>",
        e(&label)
    );

    // --- Page 1: for anyone ----------------------------------------------------------
    let (vclass, vtext) = match r.verdict {
        Verdict::Healthy => ("good", "Nothing found that needs action."),
        Verdict::NeedsAttention => (
            "watch",
            "Some things are worth checking; nothing is failing.",
        ),
        Verdict::ProblemsFound => ("bad", "Something needs attention soon. Details below."),
    };
    let _ = write!(
        o,
        "<header><p class=brand>Fathom report</p><h1>{}</h1><p class=meta>{}{} · Fathom {}{}</p></header>\
         <section class=\"verdict {vclass}\"><p class=label>Overall</p><p class=big>{}</p><p>{vtext}</p></section>",
        e(if label.is_empty() { "This PC" } else { &label }),
        date(&r.generated_at),
        r.checkup.as_deref().map(|c| format!(" · {c} checkup")).unwrap_or_default(),
        e(&r.app_version),
        if r.serials_included { " · includes serial numbers" } else { "" },
        r.verdict.title()
    );

    o.push_str("<h2>This PC</h2>");
    let mods = s
        .memory
        .modules
        .iter()
        .filter(|m| m.size_bytes.unwrap_or(0) > 0)
        .count();
    // Installed size from the modules (64 GB), not what the system can use (63).
    let installed: u64 = s.memory.modules.iter().filter_map(|m| m.size_bytes).sum();
    let mem_total = if installed > 0 {
        Some(gib(installed))
    } else {
        s.memory.total_bytes.map(gib)
    };
    let gpu = s
        .graphics
        .iter()
        .find(|g| !g.integrated)
        .or(s.graphics.first());
    let drives: Vec<String> = s
        .storage
        .iter()
        .filter(|d| !d.boot_medium)
        .map(|d| {
            format!(
                "{} {}",
                gb(d.size_bytes),
                d.model.as_deref().unwrap_or(&d.name)
            )
        })
        .collect();
    rows(
        &mut o,
        &[
            ("Processor", s.cpu.brand.clone()),
            (
                "Memory",
                mem_total.map(|t| {
                    if mods > 0 {
                        format!("{t} ({mods} module{})", if mods == 1 { "" } else { "s" })
                    } else {
                        t
                    }
                }),
            ),
            (
                "Graphics",
                gpu.and_then(|g| g.board.clone().or(g.name.clone())),
            ),
            ("Drives", (!drives.is_empty()).then(|| drives.join("; "))),
            (
                "Board",
                Some(
                    [
                        s.system.board_vendor.as_deref(),
                        s.system.board_name.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
                )
                .filter(|x| !x.is_empty()),
            ),
            (
                "Firmware",
                s.system.bios_version.clone().map(|v| {
                    format!(
                        "{v}{}",
                        s.system
                            .bios_date
                            .as_deref()
                            .map(|d| format!(" ({d})"))
                            .unwrap_or_default()
                    )
                }),
            ),
        ],
    );

    o.push_str("<h2>What we found</h2>");
    let findings: Vec<_> = s
        .insights
        .iter()
        .filter(|i| i.severity != Severity::Info)
        .collect();
    if findings.is_empty() {
        o.push_str(
            "<p>No problems were found in the hardware details, drive health or kernel log.</p>",
        );
    } else {
        o.push_str("<ul class=findings>");
        for i in findings {
            let (cls, tag) = match i.severity {
                Severity::Risk => ("bad", "Act now"),
                _ => ("watch", "Worth checking"),
            };
            let _ = write!(
                o,
                "<li class={cls}><p><span class=tag>{tag}</span> <strong>{}</strong></p><p>{}</p>{}</li>",
                e(&i.title),
                e(&i.detail),
                i.action.as_deref().map(|a| format!("<p class=action>What to do: {}</p>", e(a))).unwrap_or_default()
            );
        }
        o.push_str("</ul>");
    }
    let notes: Vec<_> = s
        .insights
        .iter()
        .filter(|i| i.severity == Severity::Info)
        .collect();
    if !notes.is_empty() {
        o.push_str("<p class=dim>Also good to know: ");
        o.push_str(
            &notes
                .iter()
                .map(|i| e(&i.title))
                .collect::<Vec<_>>()
                .join("; "),
        );
        o.push_str(".</p>");
    }

    o.push_str("<h2>Tests</h2>");
    match &r.stability {
        Some(st) => {
            let (cls, what) = match st.outcome {
                StressOutcome::Passed => (
                    "good",
                    format!(
                        "Passed: no errors in {} under full load.",
                        duration(st.elapsed_s)
                    ),
                ),
                StressOutcome::Failed => (
                    "bad",
                    format!(
                        "Failed after {}: {}",
                        duration(st.elapsed_s),
                        st.errors
                            .first()
                            .map(|x| x.message.as_str())
                            .unwrap_or("an error was found")
                    ),
                ),
                StressOutcome::Overheated => (
                    "bad",
                    format!(
                        "Stopped after {}: a part reached its temperature limit.",
                        duration(st.elapsed_s)
                    ),
                ),
                StressOutcome::Stopped => (
                    "neutral",
                    format!(
                        "Stopped by hand after {}; no errors up to then.",
                        duration(st.elapsed_s)
                    ),
                ),
                StressOutcome::Running => {
                    ("neutral", "Still running when the report was made.".into())
                }
            };
            let temps = [
                st.max_cpu_temp_c.map(|t| format!("processor {t:.0} °C")),
                st.max_gpu_temp_c
                    .map(|t| format!("graphics card {t:.0} °C")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let _ = write!(
                o,
                "<p class=\"test {cls}\"><strong>Stability test.</strong> {}{}</p>",
                e(&what),
                if temps.is_empty() {
                    String::new()
                } else {
                    format!(" Highest temperatures: {}.", e(&temps))
                }
            );
        }
        None => o.push_str("<p class=dim><strong>Stability test.</strong> Not run on this PC.</p>"),
    }
    match &r.benchmark {
        Some(b) => {
            let pick = |id: &str| b.results.iter().find(|x| x.id == id);
            let mut parts = Vec::new();
            if let Some(m) = pick("memory.read") {
                parts.push(format!(
                    "memory read {} {}{}",
                    num(m.value),
                    m.unit,
                    m.theoretical
                        .map(|t| format!(" ({:.0}% of what it allows)", m.value / t * 100.0))
                        .unwrap_or_default()
                ));
            }
            if let Some(m) = pick("cpu.fp64.all") {
                parts.push(format!(
                    "processor {} {} (all cores, double precision)",
                    num(m.value),
                    m.unit
                ));
            }
            if let Some(d) = b
                .results
                .iter()
                .filter(|x| x.id.ends_with(".seq"))
                .max_by(|a, b| a.value.total_cmp(&b.value))
            {
                parts.push(format!("fastest drive {} MB/s", num(d.value)));
            }
            if let Some(g) = b
                .results
                .iter()
                .find(|x| x.id.starts_with("gpu.") && x.id.ends_with(".fp32"))
            {
                parts.push(format!("graphics {} GFLOPS", num(g.value)));
            }
            let _ = write!(
                o,
                "<p class=test><strong>Benchmarks</strong> ({}): {}. Full results below.</p>",
                date(&b.started_at),
                e(&parts.join("; "))
            );
        }
        None => o.push_str("<p class=dim><strong>Benchmarks.</strong> Not run on this PC.</p>"),
    }

    // --- Detail pages -----------------------------------------------------------------
    o.push_str("<div class=details>");
    detail_system(&mut o, s, r.serials_included);
    detail_memory(&mut o, s, r.serials_included);
    detail_graphics(&mut o, s);
    detail_storage(&mut o, s, r.serials_included);
    detail_other(&mut o, s, r.serials_included);
    if let Some(b) = &r.benchmark {
        detail_bench(&mut o, b);
    }
    if let Some(st) = &r.stability {
        detail_stability(&mut o, st);
    }
    detail_devices(&mut o, s);
    let _ = write!(
        o,
        "</div><footer><p>Made by Fathom {} from {}. Scores compare between Fathom runs, not with other programs.</p></footer></main></body></html>",
        e(&r.app_version),
        if s.privileged { "a full hardware read" } else { "a limited hardware read (some values need the Fathom service)" }
    );
    o
}

fn detail_system(o: &mut String, s: &Snapshot, serials: bool) {
    // No forced page break here: page 1 may run a few lines over, and a
    // break would leave a nearly empty page 2.
    o.push_str("<h2 class=first-detail>System</h2>");
    let sys = &s.system;
    rows(
        o,
        &[
            ("Manufacturer", sys.manufacturer.clone()),
            ("Product", sys.product.clone()),
            ("Family", sys.family.clone()),
            ("Chassis", sys.chassis.clone()),
            (
                "Board",
                Some(
                    [
                        sys.board_vendor.as_deref(),
                        sys.board_name.as_deref(),
                        sys.board_version.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
                )
                .filter(|x| !x.is_empty()),
            ),
            (
                "Firmware",
                Some(
                    [
                        sys.bios_vendor.as_deref(),
                        sys.bios_version.as_deref(),
                        sys.bios_date.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", "),
                )
                .filter(|x| !x.is_empty()),
            ),
            ("Serial number", sys.serial.clone().filter(|_| serials)),
            (
                "Board serial number",
                sys.board_serial.clone().filter(|_| serials),
            ),
            ("UUID", sys.uuid.clone().filter(|_| serials)),
            (
                "Boot",
                s.os.boot_mode.map(|m| {
                    format!(
                        "{}{}",
                        match m {
                            crate::model::BootMode::Uefi => "UEFI",
                            crate::model::BootMode::Legacy => "Legacy BIOS",
                        },
                        match s.os.secure_boot {
                            Some(true) => ", Secure Boot on",
                            Some(false) => ", Secure Boot off",
                            None => "",
                        }
                    )
                }),
            ),
            (
                "Fathom system",
                s.os.kernel_release.clone().map(|k| format!("Linux {k}")),
            ),
        ],
    );
    o.push_str("<h3>Processor</h3>");
    let c = &s.cpu;
    let caches = c
        .caches
        .iter()
        .map(|x| {
            format!(
                "L{} {} {} KB{}",
                x.level,
                x.kind,
                x.size_kib,
                if x.instances > 1 {
                    format!(" ×{}", x.instances)
                } else {
                    String::new()
                }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    rows(
        o,
        &[
            ("Model", c.brand.clone()),
            (
                "Cores and threads",
                Some(format!(
                    "{} cores, {} threads",
                    c.physical_cores, c.logical_cpus
                )),
            ),
            (
                "Performance / efficiency cores",
                c.hybrid.as_ref().map(|h| {
                    format!(
                        "{} P-cores, {} E-cores",
                        h.performance_cores, h.efficiency_cores
                    )
                }),
            ),
            (
                "Clock",
                c.max_mhz.map(|m| {
                    format!(
                        "up to {:.2} GHz{}",
                        m as f64 / 1000.0,
                        c.base_mhz
                            .map(|b| format!(", base {:.2} GHz", b as f64 / 1000.0))
                            .unwrap_or_default()
                    )
                }),
            ),
            ("Caches", (!caches.is_empty()).then_some(caches)),
            ("Microcode", c.microcode.clone()),
            (
                "Instruction level",
                c.x86_64_level.map(|l| format!("x86-64-v{l}")),
            ),
        ],
    );
}

fn detail_memory(o: &mut String, s: &Snapshot, serials: bool) {
    o.push_str("<h2>Memory modules</h2>");
    let m = &s.memory;
    rows(
        o,
        &[
            (
                "Installed",
                Some(m.modules.iter().filter_map(|x| x.size_bytes).sum::<u64>())
                    .filter(|t| *t > 0)
                    .map(gib)
                    .or(m.total_bytes.map(gib)),
            ),
            ("Usable by the system", m.total_bytes.map(gib)),
            (
                "Slots",
                m.slots_total.map(|n| {
                    format!(
                        "{} used of {n}",
                        m.modules
                            .iter()
                            .filter(|x| x.size_bytes.unwrap_or(0) > 0)
                            .count()
                    )
                }),
            ),
            ("Maximum supported", m.max_capacity_bytes.map(gib)),
        ],
    );
    let mods: Vec<_> = m
        .modules
        .iter()
        .filter(|x| x.size_bytes.unwrap_or(0) > 0)
        .collect();
    if mods.is_empty() {
        return;
    }
    o.push_str("<table class=grid><thead><tr><th>Slot</th><th>Size</th><th>Type and speed</th><th>Maker and part</th><th>Best profile</th>");
    if serials {
        o.push_str("<th>Serial</th>");
    }
    o.push_str("</tr></thead><tbody>");
    for x in mods {
        let best = x
            .spd
            .as_ref()
            .and_then(|p| p.profiles.iter().max_by_key(|p| p.mts))
            .map(|p| format!("{} {} MT/s CL{}", p.name, p.mts, p.cl));
        let speed = match (x.configured_mts, x.rated_mts) {
            (Some(c), Some(r)) if c != r => format!(
                "{} at {c} MT/s (rated {r})",
                x.kind.as_deref().unwrap_or("")
            ),
            (Some(c), _) => format!("{} {c} MT/s", x.kind.as_deref().unwrap_or("")),
            _ => x.kind.clone().unwrap_or_default(),
        };
        let _ = write!(
            o,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>",
            e(x.locator.as_deref().unwrap_or("")),
            x.size_bytes.map(gib).unwrap_or_default(),
            e(speed.trim()),
            e(&[x.manufacturer.as_deref(), x.part_number.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ")),
            e(best.as_deref().unwrap_or("—"))
        );
        if serials {
            let _ = write!(o, "<td>{}</td>", e(x.serial.as_deref().unwrap_or("")));
        }
        o.push_str("</tr>");
    }
    o.push_str("</tbody></table>");
}

fn link(l: &crate::model::PciLink) -> Option<String> {
    let now = format!("PCIe {}.0 ×{}", l.gen?, l.width?);
    match (l.max_gen, l.max_width) {
        (Some(g), Some(w)) if (g, w) != (l.gen?, l.width?) => {
            Some(format!("{now} (supports {g}.0 ×{w})"))
        }
        _ => Some(now),
    }
}

fn detail_graphics(o: &mut String, s: &Snapshot) {
    o.push_str("<h2>Graphics and displays</h2>");
    if !s.graphics.is_empty() {
        o.push_str("<table class=grid><thead><tr><th>Graphics</th><th>Video memory</th><th>Driver</th><th>Connection</th></tr></thead><tbody>");
        for g in &s.graphics {
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                e(g.board
                    .as_deref()
                    .or(g.name.as_deref())
                    .unwrap_or(&g.address)),
                g.vram_bytes.map(gib).unwrap_or_else(|| "—".into()),
                e(g.driver.as_deref().unwrap_or("none")),
                e(&g.link
                    .as_ref()
                    .and_then(link)
                    .unwrap_or_else(|| if g.integrated {
                        "Built in".into()
                    } else {
                        "—".into()
                    }))
            );
        }
        o.push_str("</tbody></table>");
    }
    if !s.displays.is_empty() {
        o.push_str("<table class=grid><thead><tr><th>Display</th><th>Size</th><th>Resolution</th><th>Connected by</th></tr></thead><tbody>");
        for d in &s.displays {
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                e(d.name
                    .as_deref()
                    .or(d.manufacturer.as_deref())
                    .unwrap_or(&d.connector)),
                d.diagonal_in
                    .map(|x| format!("{x:.1}\""))
                    .unwrap_or_default(),
                match (d.native_width, d.native_height) {
                    (Some(w), Some(h)) => format!(
                        "{w} × {h}{}",
                        d.native_refresh_hz
                            .map(|r| format!(" at {r:.0} Hz"))
                            .unwrap_or_default()
                    ),
                    _ => String::new(),
                },
                e(&d.connection)
            );
        }
        o.push_str("</tbody></table>");
    }
}

fn detail_storage(o: &mut String, s: &Snapshot, serials: bool) {
    o.push_str("<h2>Drives</h2>");
    for d in &s.storage {
        let _ = write!(
            o,
            "<h3>{} {}{}</h3>",
            e(&gb(d.size_bytes)),
            e(d.model.as_deref().unwrap_or(&d.name)),
            if d.boot_medium {
                " (the Fathom stick)"
            } else {
                ""
            }
        );
        let sm = d.smart.as_ref();
        let health = sm.and_then(|x| x.passed).map(|p| {
            if p {
                "Passed its own health check".to_string()
            } else {
                "FAILED its own health check".into()
            }
        });
        rows(
            o,
            &[
                ("Type", Some(format!("{} {}", d.interface, d.media))),
                (
                    "Connection",
                    d.link
                        .as_ref()
                        .and_then(link)
                        .or_else(|| sm.and_then(|x| x.link_current.clone())),
                ),
                ("Health", health),
                (
                    "Wear",
                    sm.and_then(|x| x.percent_used)
                        .map(|p| format!("{p}% of rated life used")),
                ),
                (
                    "Temperature",
                    sm.and_then(|x| x.temperature_c).map(|t| format!("{t} °C")),
                ),
                (
                    "Powered on",
                    sm.and_then(|x| x.power_on_hours).map(|h| {
                        format!("{} hours ({:.1} years)", num(h as f64), h as f64 / 8766.0)
                    }),
                ),
                (
                    "Data written",
                    sm.and_then(|x| x.data_written_bytes).map(gb),
                ),
                (
                    "Reallocated sectors",
                    sm.and_then(|x| x.reallocated_sectors)
                        .filter(|n| *n > 0)
                        .map(|n| n.to_string()),
                ),
                (
                    "Pending sectors",
                    sm.and_then(|x| x.pending_sectors)
                        .filter(|n| *n > 0)
                        .map(|n| n.to_string()),
                ),
                (
                    "Media errors",
                    sm.and_then(|x| x.media_errors)
                        .filter(|n| *n > 0)
                        .map(|n| n.to_string()),
                ),
                ("Firmware", d.firmware.clone()),
                ("Serial number", d.serial.clone().filter(|_| serials)),
            ],
        );
    }
}

fn detail_other(o: &mut String, s: &Snapshot, serials: bool) {
    if !s.network.is_empty() {
        o.push_str("<h2>Network</h2><table class=grid><thead><tr><th>Adapter</th><th>Kind</th><th>Link</th>");
        if serials {
            o.push_str("<th>MAC address</th>");
        }
        o.push_str("</tr></thead><tbody>");
        for n in &s.network {
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{}</td><td>{}</td>",
                e(n.name.as_deref().unwrap_or(&n.interface)),
                e(&n.kind),
                e(&match (n.state.as_deref(), n.speed_mbps) {
                    (Some("up"), Some(sp)) => format!("Connected, {sp} Mb/s"),
                    (Some("up"), None) => "Connected".into(),
                    _ => "Not connected".into(),
                })
            );
            if serials {
                let _ = write!(o, "<td>{}</td>", e(n.mac.as_deref().unwrap_or("")));
            }
            o.push_str("</tr>");
        }
        o.push_str("</tbody></table>");
    }
    for b in &s.power.batteries {
        o.push_str("<h2>Battery</h2>");
        rows(
            o,
            &[
                (
                    "Model",
                    Some(
                        [b.manufacturer.as_deref(), b.model.as_deref()]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                    .filter(|x| !x.is_empty()),
                ),
                (
                    "Health",
                    b.health_percent
                        .map(|h| format!("{h:.0}% of its original capacity")),
                ),
                (
                    "Capacity",
                    match (b.full_wh, b.design_wh) {
                        (Some(f), Some(d)) => Some(format!("{f:.1} Wh now, {d:.1} Wh when new")),
                        _ => None,
                    },
                ),
                ("Charge cycles", b.cycle_count.map(|c| c.to_string())),
            ],
        );
    }
    detail_voltages(o, s);
    if let Some(ev) = s.kernel_events.as_ref().filter(|v| !v.is_empty()) {
        o.push_str("<h2>Hardware messages in the kernel log</h2><table class=grid><thead><tr><th>Kind</th><th>Count</th><th>Example</th></tr></thead><tbody>");
        for k in ev {
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{}</td><td class=mono>{}</td></tr>",
                e(&k.kind.replace('_', " ")),
                k.count,
                e(&k.example)
            );
        }
        o.push_str("</tbody></table>");
    }
}

/// Motherboard rails at the moment the hardware was read: named and checked
/// against nominal when the board is known, raw and marked otherwise.
fn detail_voltages(o: &mut String, s: &Snapshot) {
    use crate::model::SensorKind;
    use crate::voltages::{deviation_pct, ATX_TOLERANCE_PCT, CMOS_BATTERY, CMOS_BATTERY_LOW_V};
    let Some(f) = &s.sensors else { return };
    let rails: Vec<_> = f
        .sensors
        .iter()
        .filter(|x| x.kind == SensorKind::Voltage && x.device == "Motherboard")
        .collect();
    if rails.is_empty() {
        return;
    }
    o.push_str("<h2>Motherboard voltages</h2>");
    if rails.iter().any(|r| r.unscaled) {
        o.push_str("<p class=dim>Fathom does not know how this board wires its voltage inputs, so inputs marked <em>unscaled</em> are the sensor chip's raw readings, not rail voltages.</p>");
    }
    o.push_str("<table class=grid><thead><tr><th>Rail</th><th class=num>Reading</th><th class=num>Expected</th><th>Within spec</th></tr></thead><tbody>");
    for r in rails {
        let (expected, verdict) = if r.label == CMOS_BATTERY {
            (
                "3.0 V".to_string(),
                if r.value < CMOS_BATTERY_LOW_V {
                    "Low, replace the coin cell".to_string()
                } else {
                    format!("Yes, above {CMOS_BATTERY_LOW_V} V")
                },
            )
        } else if let (Some(n), Some(d)) = (r.nominal, deviation_pct(r)) {
            (
                format!("{n} V"),
                format!(
                    "{}, {d:+.1}%",
                    if d.abs() > ATX_TOLERANCE_PCT {
                        "No"
                    } else {
                        "Yes"
                    }
                ),
            )
        } else if r.unscaled {
            ("—".into(), "Unknown (unscaled)".into())
        } else {
            ("—".into(), "Varies by setting".into())
        };
        let _ = write!(o, "<tr><td>{}</td><td class=num>{:.3} V</td><td class=num>{expected}</td><td>{}</td></tr>", e(&r.label), r.value, e(&verdict));
    }
    let _ = write!(o, "</tbody></table><p class=dim>ATX power supplies keep the +12V, +5V and +3.3V rails within ±{ATX_TOLERANCE_PCT:.0}% of their rated value.</p>");
}

fn detail_bench(o: &mut String, b: &BenchRun) {
    let _ = write!(o, "<h2 class=newpage>Benchmarks</h2><p class=dim>Run {}. Higher is better, except latency.{}{}</p>", date(&b.started_at),
        if b.conditions.throttled { " The processor throttled from heat during this run." } else { "" },
        if b.conditions.on_battery { " Measured on battery." } else { "" });
    let groups = [
        (BenchGroup::Memory, "Memory"),
        (BenchGroup::Cache, "Cache"),
        (BenchGroup::Cpu, "Processor"),
        (BenchGroup::Drive, "Drives"),
        (BenchGroup::Gpu, "Graphics"),
    ];
    o.push_str("<table class=grid><thead><tr><th>Test</th><th class=num>Result</th><th>Compared with what the hardware allows</th></tr></thead><tbody>");
    for (g, title) in groups {
        let list: Vec<_> = b.results.iter().filter(|r| r.group == g).collect();
        if list.is_empty() {
            continue;
        }
        let _ = write!(o, "<tr class=group><td colspan=3>{title}</td></tr>");
        for r in list {
            let name = match &r.subject {
                Some(sub) => format!("{sub}: {}", r.name),
                None => r.name.clone(),
            };
            let _ = write!(
                o,
                "<tr><td>{}</td><td class=num>{} {}</td><td>{}</td></tr>",
                e(&name),
                num(r.value),
                e(&r.unit),
                r.theoretical
                    .map(|t| format!("{:.0}% of {} {}", r.value / t * 100.0, num(t), e(&r.unit)))
                    .unwrap_or_default()
            );
        }
    }
    o.push_str("</tbody></table>");
    if !b.skipped.is_empty() {
        let _ = write!(
            o,
            "<p class=dim>Not tested: {}</p>",
            b.skipped.iter().map(|x| e(x)).collect::<Vec<_>>().join(" ")
        );
    }
}

fn detail_stability(o: &mut String, st: &StressRun) {
    let _ = write!(
        o,
        "<h2>Stability test</h2><p class=dim>Run {} for {}{}.</p>",
        date(&st.started_at),
        duration(st.elapsed_s),
        st.planned_s
            .map(|p| format!(" of {} planned", duration(p as f64)))
            .unwrap_or_default()
    );
    o.push_str(&chart(st));
    o.push_str("<table class=grid><thead><tr><th>Part</th><th>Result</th><th>Work checked</th></tr></thead><tbody>");
    for p in &st.parts {
        let failed = st.errors.iter().any(|x| x.part == p.part);
        let _ = write!(
            o,
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            p.part.name(),
            if !p.active {
                e(p.note.as_deref().unwrap_or("Not tested"))
            } else if failed {
                "<strong class=bad-text>Error found</strong>".into()
            } else {
                "No errors".into()
            },
            e(&p.detail)
        );
    }
    o.push_str("</tbody></table>");
    for x in &st.errors {
        let _ = write!(
            o,
            "<p class=bad-text>Error after {}: {}</p>",
            duration(x.at_s),
            e(&x.message)
        );
    }
    for w in &st.warnings {
        let _ = write!(o, "<p class=dim>{}</p>", e(w));
    }
}

/// Inline SVG of processor and graphics temperatures over the test.
fn chart(st: &StressRun) -> String {
    let (w, h, l, rgt, t, b) = (700.0, 200.0, 40.0, 10.0, 10.0, 24.0);
    let span = st.elapsed_s.max(60.0);
    let x = |s: f64| l + s / span * (w - l - rgt);
    let y = |c: f32| t + (1.0 - (c.clamp(20.0, 105.0) as f64 - 20.0) / 85.0) * (h - t - b);
    let path = |pick: &dyn Fn(&crate::stress::model::StressSample) -> Option<f32>| {
        let mut d = String::new();
        let mut pen = false;
        for s in &st.samples {
            match pick(s) {
                Some(v) => {
                    let _ = write!(
                        d,
                        "{}{:.1},{:.1}",
                        if pen { "L" } else { "M" },
                        x(s.t_s),
                        y(v)
                    );
                    pen = true;
                }
                None => pen = false,
            }
        }
        d
    };
    let cpu = path(&|s| s.cpu_temp_c);
    let gpu = path(&|s| s.gpu_temp_c);
    if cpu.is_empty() && gpu.is_empty() {
        return "<p class=dim>This PC reported no processor or graphics temperature during the test.</p>".into();
    }
    let mut svg = format!("<svg class=chart viewBox=\"0 0 {w} {h}\" role=img aria-label=\"Temperatures during the stability test\">");
    for c in [40.0f32, 60.0, 80.0, 100.0] {
        let _ = write!(svg, "<line x1={l} x2={} y1={:.1} y2={:.1} stroke=\"#d0d9df\"/><text x={} y={:.1} font-size=11 text-anchor=end fill=\"#3c5566\">{c}°</text>", w - rgt, y(c), y(c), l - 6.0, y(c) + 4.0);
    }
    let _ = write!(
        svg,
        "<line x1={l} x2={} y1={:.1} y2={:.1} stroke=\"#a8215f\" stroke-dasharray=\"6 5\"/>",
        w - rgt,
        y(st.cpu_limit_c),
        y(st.cpu_limit_c)
    );
    let _ = write!(
        svg,
        "<path d=\"{cpu}\" fill=none stroke=\"#a8215f\" stroke-width=2/>"
    );
    if !gpu.is_empty() {
        let _ = write!(
            svg,
            "<line x1={l} x2={} y1={:.1} y2={:.1} stroke=\"#1565a8\" stroke-dasharray=\"6 5\"/>",
            w - rgt,
            y(st.gpu_limit_c),
            y(st.gpu_limit_c)
        );
        let _ = write!(
            svg,
            "<path d=\"{gpu}\" fill=none stroke=\"#1565a8\" stroke-width=2/>"
        );
    }
    let _ = write!(svg, "<text x={l} y={} font-size=11 fill=\"#3c5566\">0</text><text x={} y={} font-size=11 text-anchor=end fill=\"#3c5566\">{}</text></svg>", h - 6.0, w - rgt, h - 6.0, duration(span));
    format!(
        "{svg}<p class=legend><span class=k1>Processor</span>{} <span class=dim>Dashed: the temperature that stops the test.</span></p>",
        if gpu.is_empty() { "" } else { " <span class=k2>Graphics card</span>" }
    )
}

fn detail_devices(o: &mut String, s: &Snapshot) {
    o.push_str("<h2 class=newpage>All devices</h2><table class=grid small><thead><tr><th>Address</th><th>Device</th><th>Kind</th><th>Driver</th></tr></thead><tbody>");
    for d in &s.pci {
        let _ = write!(
            o,
            "<tr><td class=\"mono addr\">{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            e(&d.address),
            e(&[d.vendor.as_deref(), d.name.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ")),
            e(d.class.as_deref().unwrap_or("")),
            e(d.driver.as_deref().unwrap_or(""))
        );
    }
    for d in &s.usb {
        let _ = write!(
            o,
            "<tr><td class=\"mono addr\">USB {}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            e(&d.port),
            e(&[d.vendor.as_deref(), d.name.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ")),
            e(d.class.as_deref().unwrap_or("")),
            e(d.driver.as_deref().unwrap_or(""))
        );
    }
    o.push_str("</tbody></table>");
}

/// Light, print-first styles (reports are printed and shared); dark text on
/// white for contrast. DejaVu Sans ships on the image.
const CSS: &str = r#"
@page { size: Letter; margin: 15mm 14mm; @bottom-right { content: "Page " counter(page) " of " counter(pages); font: 9pt "DejaVu Sans", sans-serif; color: #3c5566; } }
* { box-sizing: border-box; }
body { margin: 0; background: #f4f7f8; color: #111; font: 10.5pt/1.45 "DejaVu Sans", "Segoe UI", Arial, sans-serif; }
main { max-width: 860px; margin: 0 auto; padding: 24px; background: #fff; }
@media print { body { background: #fff; } main { max-width: none; padding: 0; } }
header .brand { margin: 0; font-weight: 700; color: #a8215f; letter-spacing: .02em; }
h1 { margin: 2px 0 2px; font-size: 22pt; line-height: 1.15; color: #0f2a3a; }
.meta, .dim { color: #3c5566; }
h2 { margin: 16px 0 6px; font-size: 14pt; color: #0f2a3a; border-bottom: 1.5px solid #b9cad3; padding-bottom: 3px; }
h3 { margin: 14px 0 4px; font-size: 11pt; color: #0f2a3a; }
@media print { h2.newpage { break-before: page; } h2, h3 { break-after: avoid; } tr, li { break-inside: avoid; } }
.verdict { margin: 10px 0; padding: 8px 14px; border-left: 6px solid #b9cad3; background: #e9eff2; }
.verdict p { margin: 2px 0; }
.verdict .label { font-size: 9pt; color: #3c5566; }
.verdict .big { font-size: 16pt; font-weight: 700; }
h2.first-detail { margin-top: 28px; }
.verdict.good { border-color: #137a5f; } .verdict.watch { border-color: #8a5a00; } .verdict.bad { border-color: #b3261e; }
table { width: 100%; border-collapse: collapse; margin: 4px 0 8px; }
th, td { text-align: left; vertical-align: top; padding: 4px 8px 4px 0; }
table.kv th { width: 30%; font-weight: 600; color: #3c5566; }
table.grid th { font-weight: 600; color: #fff; background: #1b3a52; padding: 5px 8px; }
table.grid td { border-bottom: 1px solid #d7e2e8; padding: 4px 8px; }
table.small td { font-size: 9pt; }
tr.group td { font-weight: 700; background: #e9eff2; }
.num { text-align: right; white-space: nowrap; }
.mono { font-family: "DejaVu Sans Mono", monospace; font-size: 8.5pt; word-break: break-all; }
td.addr { white-space: nowrap; word-break: normal; }
ul.findings { list-style: none; margin: 0; padding: 0; }
ul.findings li { margin: 5px 0; padding: 6px 12px; border-left: 4px solid #8a5a00; background: #fbf6ec; }
ul.findings li.bad { border-color: #b3261e; background: #fbeeed; }
ul.findings p { margin: 2px 0; }
.tag { font-size: 8.5pt; font-weight: 700; text-transform: none; color: #3c5566; }
.action { font-weight: 600; }
.test { margin: 6px 0; }
.bad-text { color: #b3261e; }
.chart { width: 100%; height: auto; margin: 6px 0; }
.legend .k1::before, .legend .k2::before { content: ""; display: inline-block; width: 14px; height: 3px; margin: 0 6px 3px 0; vertical-align: middle; }
.legend .k1::before { background: #a8215f; } .legend .k2::before { background: #1565a8; }
.legend span { margin-right: 14px; }
footer { margin-top: 24px; font-size: 9pt; color: #3c5566; }
"#;
