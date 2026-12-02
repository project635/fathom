//! Writes a Fathom lock with a known authenticator secret and PIN (the boot
//! test sets one up on a stick, then types a code it computes itself).
//!
//!   cargo run -p fathom-core --example make-lock -- <Fathom folder> <base32 secret> <PIN>
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [dir, secret, pin] = a.as_slice() else {
        eprintln!("usage: make-lock <Fathom folder> <base32 secret> <PIN>");
        std::process::exit(2);
    };
    let r = fathom_core::lock::LockFile::create(secret, pin, fathom_core::lock::now())
        .and_then(|(l, _)| fathom_core::lock::save(std::path::Path::new(dir), &l));
    if let Err(e) = r {
        eprintln!("make-lock: {e}");
        std::process::exit(1);
    }
}
