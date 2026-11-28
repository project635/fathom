//! Fathom's hardware detection engine.
//!
//! `snapshot()` reads the live machine; `sample::snapshot()` returns a fixed,
//! clearly-labelled machine for UI work on computers that are not running the
//! Fathom image (e.g. Windows dev boxes).

pub mod collect;
pub mod model;
pub mod root;
pub mod sample;
pub mod text;

use model::{DataSource, Snapshot, SCHEMA_VERSION};
use root::Root;

/// Read the machine Fathom is running on.
pub fn snapshot() -> Snapshot {
    snapshot_from(&Root::live())
}

/// Read a machine laid out under `root` (live system or a fixture tree).
pub fn snapshot_from(root: &Root) -> Snapshot {
    let mut notes = Vec::new();
    let cpu = collect::cpu::collect(root, &mut notes);
    Snapshot {
        schema_version: SCHEMA_VERSION,
        collected_at: now_rfc3339(),
        source: DataSource::Live,
        system: collect::system::collect(root),
        cpu,
        memory: collect::memory::collect(root),
        os: collect::os::collect(root),
        notes,
    }
}

pub(crate) fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
