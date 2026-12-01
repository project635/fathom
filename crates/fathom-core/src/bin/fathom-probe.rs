//! fathom-probe — headless reader. Prints the snapshot as JSON (default) or a
//! plain-text summary. Used by the TTY fallback, CI smoke tests, and to
//! regenerate the UI's sample fixture.
//!
//!   fathom-probe [--sample] [--text] [--pretty] [--root <dir>]

use fathom_core::root::Root;

fn main() {
    let mut sample = false;
    let mut text = false;
    let mut pretty = false;
    let mut root: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--sample" => sample = true,
            "--text" => text = true,
            "--pretty" => pretty = true,
            "--root" => root = args.next(),
            // Sample benchmark history for the UI's browser fixture.
            // Sample report files (HTML, JSON, PDF) into a directory.
            "--sample-report" => {
                let dir = args.next().unwrap_or_else(|| ".".into());
                let mut snap = fathom_core::sample::snapshot();
                snap.insights = fathom_core::insights::analyze(&snap);
                let r = fathom_core::report::build(
                    snap,
                    fathom_core::sample::bench_runs().into_iter().next(),
                    Some(fathom_core::sample::stress_run()),
                    false,
                    Some("quick"),
                );
                match fathom_core::report::save(std::path::Path::new(&dir), &r) {
                    Ok(s) => println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default()),
                    Err(e) => eprintln!("fathom-probe: {e}"),
                }
                return;
            }
            "--sample-stress" => {
                println!(
                    "{}",
                    serde_json::to_string(&fathom_core::sample::stress_run()).unwrap_or_default()
                );
                return;
            }
            "--sample-bench" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&fathom_core::sample::bench_runs())
                        .unwrap_or_default()
                );
                return;
            }
            // Boot test: check the stick's offline tools on the test VM's
            // made-up Windows; results go to FATHOM-DATA (see offline::selftest).
            "--offline-selftest" => {
                let data = args.next().unwrap_or_else(|| "/var/lib/fathom/data".into());
                let r = fathom_core::offline::selftest::run(std::path::Path::new(&data));
                println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                std::process::exit(if r["ok"] == true { 0 } else { 1 });
            }
            "-h" | "--help" => {
                println!("usage: fathom-probe [--sample] [--sample-bench] [--text] [--pretty] [--root <dir>]");
                return;
            }
            other => {
                eprintln!("fathom-probe: unknown argument {other:?} (try --help)");
                std::process::exit(2);
            }
        }
    }

    let snap = if sample {
        fathom_core::sample::snapshot()
    } else {
        let r = root.map(Root::at).unwrap_or_else(Root::live);
        fathom_core::snapshot_from(&r)
    };

    if text {
        print!("{}", fathom_core::text::summary(&snap));
    } else if pretty {
        println!(
            "{}",
            serde_json::to_string_pretty(&snap).expect("serializable")
        );
    } else {
        println!("{}", serde_json::to_string(&snap).expect("serializable"));
    }
}
