//! Writes the made-up Windows of `offline::fake` into a folder (the boot
//! test runs this on an NTFS partition of the VM's disk).
//!
//!   cargo run -p fathom-core --example fake-windows -- <dir> [--hibernated]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::Path::new(args.first().expect("usage: fake-windows <dir> [--hibernated]"));
    let r = fathom_core::offline::fake::base(dir)
        .and_then(|_| fathom_core::offline::fake::plant(dir))
        .and_then(|_| fathom_core::offline::fake::user_files(dir));
    let r = if args.iter().any(|a| a == "--hibernated") { r.and_then(|_| fathom_core::offline::fake::hibernate(dir)) } else { r };
    if let Err(e) = r {
        eprintln!("fake-windows: {e}");
        std::process::exit(1);
    }
    println!("made-up Windows written to {}", dir.display());
}
