//! fathom-bench — runs Fathom's benchmarks.
//!
//!   fathom-bench [--only all|memory|cache|cpu|drive|gpu|<test id>,...] [--quick]
//!                [--save DATA_DIR] [--json]
//!   fathom-bench --stress cpu,memory,gpu,drives --minutes N [--save DATA_DIR] [--json]
//!
//! --stress runs the stability test instead (N = 0: until SIGTERM). SIGTERM
//! stops it cleanly and the run is saved as "Stopped".
//!
//! Normally started by fathomd (as root, so it can set maximum-performance
//! mode and read drives; drives are opened read-only). --save also enables
//! the write test on FATHOM-DATA (a temporary file). With --json it prints one JSON event per line
//! (progress, each result, the finished run) for fathomd to relay; otherwise
//! it prints a readable table. --save writes the run to
//! DATA_DIR/Fathom/benchmarks/.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use fathom_core::bench::{self, model::BenchEvent, Options};
use fathom_core::stress::{
    self,
    model::{StressEvent, StressPart},
};

/// Set by SIGTERM (async-signal-safe: one atomic store).
static TERM: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_: libc::c_int) {
    TERM.store(true, Ordering::Relaxed);
}

fn main() {
    let mut filters = vec!["all".to_string()];
    let (mut quick, mut json, mut save) = (false, false, None::<String>);
    let (mut stress_parts, mut minutes) = (None::<String>, 15u64);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--only" => {
                filters = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .map(str::to_string)
                    .collect()
            }
            "--quick" => quick = true,
            "--json" => json = true,
            "--save" => save = args.next(),
            "--stress" => stress_parts = args.next(),
            "--minutes" => minutes = args.next().and_then(|m| m.parse().ok()).unwrap_or(15),
            _ => {
                eprintln!("usage: fathom-bench [--only all|memory|cache|cpu|<id>,...] [--quick] [--save DIR] [--json]");
                std::process::exit(2);
            }
        }
    }
    if let Some(parts) = stress_parts {
        run_stress(&parts, minutes, json, save);
        return;
    }
    if let Some(bad) = filters.iter().find(|f| !bench::valid_filter(f)) {
        eprintln!("fathom-bench: invalid test name {bad:?}");
        std::process::exit(2);
    }

    let data_dir = save.as_ref().map(std::path::PathBuf::from);
    let run = bench::run(
        &Options {
            filters,
            quick,
            data_dir,
        },
        |e| {
            if json {
                println!("{}", serde_json::to_string(&e).unwrap_or_default());
            } else {
                if let BenchEvent::Result(r) = e {
                    let name = format!(
                        "{}{}",
                        r.subject
                            .as_deref()
                            .map(|s| format!("{s}: "))
                            .unwrap_or_default(),
                        r.name
                    );
                    let share = r
                        .theoretical
                        .map(|t| format!("({:.0}% of {t:.1})", r.value / t * 100.0))
                        .unwrap_or_default();
                    eprintln!("{name:<58}{:>12.2} {:<14}{share}", r.value, r.unit);
                }
            }
        },
    );
    if let Some(dir) = save {
        match bench::save(std::path::Path::new(&dir), &run) {
            Ok(p) => eprintln!("saved {}", p.display()),
            Err(e) => eprintln!("fathom-bench: could not save the run: {e}"),
        }
    }
    if !json {
        for s in &run.skipped {
            eprintln!("skipped: {s}");
        }
        let c = &run.conditions;
        eprintln!(
            "\n{} | {} | performance mode {} | throttled {} | max CPU {:?} °C | {:.1} s",
            run.machine.label,
            run.machine.cpu.as_deref().unwrap_or("?"),
            c.performance_mode,
            c.throttled,
            c.max_cpu_temp_c,
            run.duration_ms as f64 / 1000.0
        );
    }
}

fn run_stress(parts: &str, minutes: u64, json: bool, save: Option<String>) {
    let parts: Vec<StressPart> = parts.split(',').filter_map(StressPart::from_key).collect();
    if parts.is_empty() {
        eprintln!("fathom-bench: --stress needs cpu, memory, gpu and/or drives");
        std::process::exit(2);
    }
    // SAFETY: installing a handler that only stores to an atomic.
    unsafe {
        libc::signal(
            libc::SIGTERM,
            on_term as extern "C" fn(libc::c_int) as libc::sighandler_t,
        )
    };
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    std::thread::spawn(move || loop {
        if TERM.load(Ordering::Relaxed) {
            s2.store(true, Ordering::Relaxed);
        }
        std::thread::sleep(Duration::from_millis(100));
    });
    let o = stress::Options {
        parts,
        duration: (minutes > 0).then(|| Duration::from_secs(minutes * 60)),
        stop,
    };
    let run = stress::run(&o, |r| {
        if json {
            println!(
                "{}",
                serde_json::to_string(&StressEvent::Update(r.clone())).unwrap_or_default()
            );
        } else {
            let last = r.samples.last();
            eprintln!(
                "{:>6.0} s  CPU {:>5} °C  GPU {:>5} °C  {}",
                r.elapsed_s,
                last.and_then(|s| s.cpu_temp_c)
                    .map(|t| format!("{t:.0}"))
                    .unwrap_or("-".into()),
                last.and_then(|s| s.gpu_temp_c)
                    .map(|t| format!("{t:.0}"))
                    .unwrap_or("-".into()),
                r.parts
                    .iter()
                    .filter(|p| p.active)
                    .map(|p| format!("{}: {}", p.part.name(), p.detail))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }
    });
    if let Some(dir) = save {
        if let Err(e) = stress::save(std::path::Path::new(&dir), &run) {
            eprintln!("fathom-bench: could not save the result: {e}");
        }
    }
    if json {
        println!(
            "{}",
            serde_json::to_string(&StressEvent::Finished(run)).unwrap_or_default()
        );
    } else {
        eprintln!("\nResult: {:?} after {:.0} s", run.outcome, run.elapsed_s);
        for e in &run.errors {
            eprintln!(
                "error at {:.0} s ({}): {}",
                e.at_s,
                e.part.name(),
                e.message
            );
        }
        for w in &run.warnings {
            eprintln!("note: {w}");
        }
    }
}
