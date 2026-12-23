//! Offline Windows tools for the Fathom stick: the drives of the PC it booted,
//! and Hivewright (scan, clean, tweaks, registry editor, undo) working on an
//! installed Windows' registry files while Windows is not running.
//!
//! Everything here edits files on a mounted Windows partition. Each change is
//! preceded by a backup of the hive file and a journal entry on FATHOM-DATA,
//! so it can be undone from the Undo Center, on the stick or later.

pub mod adminacct;
pub mod cheatsheet;
pub mod drives;
pub mod editor;
#[doc(hidden)]
pub mod fake;
pub mod hivex;
pub mod windows;
pub mod journal;
pub mod scan;
pub mod selftest;
pub mod tweaks;

/// Undo session ids are folder names Fathom made: digits and dashes only.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// Tests that need libhivex: skipped where it is missing, except in CI
/// (FATHOM_REQUIRE_HIVEX=1), where a missing library fails them.
#[cfg(test)]
pub(crate) fn hivex_for_tests() -> bool {
    let ok = hivex::available();
    if !ok && std::env::var("FATHOM_REQUIRE_HIVEX").as_deref() == Ok("1") {
        panic!("libhivex is required for these tests (FATHOM_REQUIRE_HIVEX=1)");
    }
    ok
}
