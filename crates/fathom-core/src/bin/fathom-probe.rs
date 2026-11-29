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
            "--sample-stress" => {
                println!("{}", serde_json::to_string(&fathom_core::sample::stress_run()).unwrap_or_default());
                return;
            }
            "--sample-bench" => {
                println!("{}", serde_json::to_string_pretty(&fathom_core::sample::bench_runs()).unwrap_or_default());
                return;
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
        println!("{}", serde_json::to_string_pretty(&snap).expect("serializable"));
    } else {
        println!("{}", serde_json::to_string(&snap).expect("serializable"));
    }
}
