//! fathom-bench — runs Fathom's benchmarks.
//!
//!   fathom-bench [--only all|memory|cache|cpu|<test id>,...] [--quick]
//!                [--save DATA_DIR] [--json]
//!
//! Normally started by fathomd (as root, so it can set maximum-performance
//! mode and read drives; drives are opened read-only). --save also enables
//! the write test on FATHOM-DATA (a temporary file). With --json it prints one JSON event per line
//! (progress, each result, the finished run) for fathomd to relay; otherwise
//! it prints a readable table. --save writes the run to
//! DATA_DIR/Fathom/benchmarks/.

use fathom_core::bench::{self, model::BenchEvent, Options};

fn main() {
    let mut filters = vec!["all".to_string()];
    let (mut quick, mut json, mut save) = (false, false, None::<String>);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--only" => filters = args.next().unwrap_or_default().split(',').map(str::to_string).collect(),
            "--quick" => quick = true,
            "--json" => json = true,
            "--save" => save = args.next(),
            _ => {
                eprintln!("usage: fathom-bench [--only all|memory|cache|cpu|<id>,...] [--quick] [--save DIR] [--json]");
                std::process::exit(2);
            }
        }
    }
    if let Some(bad) = filters.iter().find(|f| !bench::valid_filter(f)) {
        eprintln!("fathom-bench: invalid test name {bad:?}");
        std::process::exit(2);
    }

    let data_dir = save.as_ref().map(std::path::PathBuf::from);
    let run = bench::run(&Options { filters, quick, data_dir }, |e| {
        if json {
            println!("{}", serde_json::to_string(&e).unwrap_or_default());
        } else {
            if let BenchEvent::Result(r) = e {
                let name = format!("{}{}", r.subject.as_deref().map(|s| format!("{s}: ")).unwrap_or_default(), r.name);
                let share = r.theoretical.map(|t| format!("({:.0}% of {t:.1})", r.value / t * 100.0)).unwrap_or_default();
                eprintln!("{name:<58}{:>12.2} {:<14}{share}", r.value, r.unit);
            }
        }
    });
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
