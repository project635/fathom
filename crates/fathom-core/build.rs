//! Sets `fathom_live` on Linux: the hardware readers, benchmark and stability
//! runners and the fathomd client only exist there. `FATHOM_PORTABLE=1`
//! leaves it unset on Linux too, so the Windows subset can be checked here.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(fathom_live)");
    println!("cargo::rerun-if-env-changed=FATHOM_PORTABLE");
    let linux = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux");
    if linux && std::env::var("FATHOM_PORTABLE").as_deref() != Ok("1") {
        println!("cargo::rustc-cfg=fathom_live");
    }
}
