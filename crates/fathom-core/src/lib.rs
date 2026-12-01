//! Fathom's hardware detection engine.
//!
//! `snapshot()` reads the live machine; `sample::snapshot()` returns a fixed,
//! clearly-labelled machine for UI work on computers that are not running the
//! Fathom image (e.g. Windows dev boxes).

pub mod bench;
pub mod collect;
pub mod drivers;
pub mod edid;
pub mod ids;
pub mod insights;
pub mod jep106;
pub mod library;
pub mod model;
#[cfg(fathom_live)]
pub mod offline;
pub mod report;
pub mod root;
pub mod sample;
pub mod sensors;
pub mod service;
pub mod smbios;
pub mod spd;
pub mod stress;
pub mod text;
pub mod voltage_boards;
pub mod voltages;
pub mod winlive;

use model::{DataSource, Snapshot, SCHEMA_VERSION};
use root::Root;

/// Read the machine Fathom is running on.
pub fn snapshot() -> Snapshot {
    snapshot_from(&Root::live())
}

/// Read a machine laid out under `root` (live system or a fixture tree).
/// SMART is only queried on the live system, since it runs `smartctl`.
pub fn snapshot_from(root: &Root) -> Snapshot {
    let mut notes = Vec::new();
    let pci_ids = ids::IdDb::pci(root);
    let usb_ids = ids::IdDb::usb(root);
    if root.is_live() && pci_ids.vendor(0x8086).is_none() {
        notes.push(model::Note {
            area: "names".into(),
            message: "pci.ids not found; devices shown by ID only".into(),
        });
    }

    let cpu = collect::cpu::collect(root, &mut notes);
    let memory = collect::memory::collect(root, &mut notes);
    let pci = collect::pci::collect(root, &pci_ids);
    let usb = collect::usb::collect(root, &usb_ids);
    let graphics = collect::gpu::collect(root, &pci);
    let displays = collect::display::collect(root, &ids::pnp_vendors(root));
    // The SMBIOS table is root-only, so it doubles as the privilege check.
    let privileged = root.read_bytes("/sys/firmware/dmi/tables/DMI").is_ok();
    let storage = collect::storage::collect(root, root.is_live() && privileged, &mut notes);
    let network = collect::network::collect(root, &pci, &usb);
    let kernel_events = collect::kernel::collect(root);
    let os = collect::os::collect(root);
    // Key lookup runs mokutil, which needs root; skip it on unprivileged reads.
    let key_override = (!privileged).then_some(model::KeyState::Unknown);
    let drivers = drivers::collect(root, os.secure_boot, key_override);

    // Two sensor samples a moment apart so CPU load has a value.
    let mut sampler = sensors::Sampler::new();
    sampler.sample(root);
    if root.is_live() {
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let sensor_frame = sampler.sample(root);

    let mut snap = Snapshot {
        schema_version: SCHEMA_VERSION,
        collected_at: now_rfc3339(),
        source: DataSource::Live,
        system: collect::system::collect(root),
        cpu,
        memory,
        os,
        graphics,
        displays,
        storage,
        network,
        pci,
        usb,
        power: collect::power::collect(root),
        privileged,
        kernel_events,
        sensors: Some(sensor_frame),
        drivers,
        bench_key: None,
        insights: Vec::new(),
        notes,
    };
    snap.bench_key = Some(bench::pc_key(&snap.system, &snap.cpu, &snap.memory));
    snap.insights = insights::analyze(&snap);
    snap
}

pub(crate) fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
