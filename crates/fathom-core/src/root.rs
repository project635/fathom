//! Rooted filesystem access.
//!
//! All collectors read `/proc` and `/sys` through a `Root`, so tests can point
//! them at a fixture tree instead of the machine running the tests.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Root {
    base: PathBuf,
}

impl Root {
    /// The real machine.
    pub fn live() -> Self {
        Self {
            base: PathBuf::from("/"),
        }
    }

    /// A fixture tree laid out like `/` (e.g. `<dir>/proc/cpuinfo`).
    pub fn at(base: impl Into<PathBuf>) -> Self {
        Self { base: base.into() }
    }

    pub fn is_live(&self) -> bool {
        self.base == Path::new("/")
    }

    /// Map an absolute path like `/proc/meminfo` into this root.
    pub fn path(&self, abs: &str) -> PathBuf {
        self.base.join(abs.trim_start_matches('/'))
    }

    pub fn exists(&self, abs: &str) -> bool {
        self.path(abs).exists()
    }

    pub fn read(&self, abs: &str) -> io::Result<String> {
        fs::read_to_string(self.path(abs))
    }

    pub fn read_bytes(&self, abs: &str) -> io::Result<Vec<u8>> {
        fs::read(self.path(abs))
    }

    /// Read a sysfs-style single-value file: trimmed, `None` if missing,
    /// empty, or a known firmware placeholder.
    pub fn value(&self, abs: &str) -> Option<String> {
        let raw = self.read(abs).ok()?;
        clean_value(&raw)
    }

    pub fn u64(&self, abs: &str) -> Option<u64> {
        self.read(abs).ok()?.trim().parse().ok()
    }

    /// Names of entries in a directory, sorted; empty if unreadable.
    pub fn list(&self, abs: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(abs))
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// Strings OEMs leave in SMBIOS fields instead of real data.
const PLACEHOLDERS: &[&str] = &[
    "to be filled by o.e.m.",
    "to be filled by oem",
    "default string",
    "system product name",
    "system manufacturer",
    "system version",
    "not applicable",
    "not specified",
    "none",
    "o.e.m.",
    "oem",
    "0123456789",
    "x.x",
];

pub fn clean_value(raw: &str) -> Option<String> {
    let v = raw.trim().trim_matches('\0').trim();
    if v.is_empty() || PLACEHOLDERS.contains(&v.to_ascii_lowercase().as_str()) {
        None
    } else {
        Some(v.to_string())
    }
}

/// Parse a kernel CPU list such as `0-3,8,10-11` into sorted indices.
pub fn parse_cpu_list(list: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for part in list
        .trim()
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
                    out.extend(a..=b);
                }
            }
            None => {
                if let Ok(n) = part.parse() {
                    out.push(n);
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_list_ranges_and_singles() {
        assert_eq!(parse_cpu_list("0-3,8,10-11\n"), vec![0, 1, 2, 3, 8, 10, 11]);
        assert_eq!(parse_cpu_list(""), Vec::<u32>::new());
        assert_eq!(parse_cpu_list("5"), vec![5]);
    }

    #[test]
    fn placeholders_are_dropped() {
        assert_eq!(clean_value("To Be Filled By O.E.M.\n"), None);
        assert_eq!(clean_value("  Default string "), None);
        assert_eq!(
            clean_value("ASUSTeK COMPUTER INC.\n").as_deref(),
            Some("ASUSTeK COMPUTER INC.")
        );
    }
}
