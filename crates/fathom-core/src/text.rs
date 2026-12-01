//! Plain-text summary for the TTY fallback (`fathom-probe --text`), used when
//! the graphical session cannot start.

use std::fmt::Write;

use crate::model::{BootMode, DataSource, Snapshot};

pub fn summary(s: &Snapshot) -> String {
    let mut o = String::new();
    let na = || "unknown".to_string();
    let _ = writeln!(o, "FATHOM — system summary");
    if s.source == DataSource::Sample {
        let _ = writeln!(o, "*** SAMPLE DATA — not this computer ***");
    }
    let _ = writeln!(o);

    let sys = &s.system;
    let _ = writeln!(
        o,
        "System    {} {}",
        sys.manufacturer.clone().unwrap_or_else(na),
        sys.product.clone().unwrap_or_default()
    );
    let _ = writeln!(
        o,
        "Board     {} {}",
        sys.board_vendor.clone().unwrap_or_else(na),
        sys.board_name.clone().unwrap_or_default()
    );
    let _ = writeln!(
        o,
        "BIOS      {} ({})",
        sys.bios_version.clone().unwrap_or_else(na),
        sys.bios_date.clone().unwrap_or_else(na)
    );

    let c = &s.cpu;
    let _ = writeln!(o, "CPU       {}", c.brand.clone().unwrap_or_else(na));
    let _ = writeln!(
        o,
        "          {} cores / {} threads{}",
        c.physical_cores,
        c.logical_cpus,
        c.hybrid
            .as_ref()
            .map(|h| format!(" ({}P + {}E)", h.performance_cores, h.efficiency_cores))
            .unwrap_or_default()
    );
    if let Some(max) = c.max_mhz {
        let _ = writeln!(o, "          up to {:.2} GHz", max as f64 / 1000.0);
    }

    if let Some(t) = s.memory.total_bytes {
        let _ = writeln!(o, "Memory    {:.1} GiB", t as f64 / 1024f64.powi(3));
    }
    let boot = match s.os.boot_mode {
        Some(BootMode::Uefi) => "UEFI",
        Some(BootMode::Legacy) => "Legacy BIOS",
        None => "unknown",
    };
    let sb = match s.os.secure_boot {
        Some(true) => "on",
        Some(false) => "off",
        None => "n/a",
    };
    let _ = writeln!(o, "Boot      {boot}, Secure Boot {sb}");
    let _ = writeln!(
        o,
        "Kernel    {}",
        s.os.kernel_release.clone().unwrap_or_else(na)
    );
    o
}
