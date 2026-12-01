//! Reports: one self-contained HTML page (page 1 in plain words for anyone,
//! then full detail), the same data as JSON, and a PDF made from the HTML
//! with WeasyPrint. Serial numbers, UUIDs and MAC addresses are left out
//! unless the person asks for them.

mod html;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bench::model::BenchRun;
use crate::model::{Severity, Snapshot};
use crate::stress::model::{StressOutcome, StressRun};

pub const REPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Verdict {
    Healthy,
    NeedsAttention,
    ProblemsFound,
}

impl Verdict {
    pub fn title(self) -> &'static str {
        match self {
            Verdict::Healthy => "Healthy",
            Verdict::NeedsAttention => "Needs attention",
            Verdict::ProblemsFound => "Problems found",
        }
    }
}

/// Everything in a report (also the JSON file).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u32,
    pub generated_at: String,
    pub app_version: String,
    /// "quick" / "thorough" when made by a full checkup.
    pub checkup: Option<String>,
    pub serials_included: bool,
    pub verdict: Verdict,
    pub snapshot: Snapshot,
    /// This PC's newest benchmark run, if any.
    pub benchmark: Option<BenchRun>,
    /// This PC's newest stability run, if any.
    pub stability: Option<StressRun>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum CheckupStep {
    Benchmarks,
    Stability,
    Report,
    Done,
}

/// The full checkup run by fathomd: benchmarks, then the stability test,
/// then a report.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct CheckupStatus {
    pub running: bool,
    /// "quick" or "thorough".
    pub kind: Option<String>,
    pub step: Option<CheckupStep>,
    pub started_at: Option<String>,
    /// The saved report, when finished.
    pub report: Option<ReportSummary>,
    pub cancelled: bool,
    pub error: Option<String>,
}

/// One line of the Reports page list.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct ReportSummary {
    /// File name without extension; the files are <name>.html/.pdf/.json.
    pub name: String,
    pub generated_at: String,
    pub pc_label: String,
    pub verdict: Verdict,
    pub checkup: Option<String>,
    pub serials_included: bool,
    pub has_pdf: bool,
}

/// Overall verdict: problems if any finding is a risk or the stability test
/// failed or overheated; needs attention for findings worth checking or a
/// processor that throttled; healthy otherwise.
pub fn verdict(s: &Snapshot, stability: Option<&StressRun>) -> Verdict {
    let st_bad = stability
        .is_some_and(|r| matches!(r.outcome, StressOutcome::Failed | StressOutcome::Overheated));
    if st_bad || s.insights.iter().any(|i| i.severity == Severity::Risk) {
        Verdict::ProblemsFound
    } else if s.insights.iter().any(|i| i.severity == Severity::Watch)
        || stability.is_some_and(|r| r.throttled)
    {
        Verdict::NeedsAttention
    } else {
        Verdict::Healthy
    }
}

/// Remove serial numbers, UUIDs and MAC addresses (and the PC key derived
/// from them) from everything in the report.
pub fn redact(r: &mut Report) {
    let s = &mut r.snapshot;
    s.system.serial = None;
    s.system.uuid = None;
    s.system.board_serial = None;
    s.bench_key = None;
    for m in &mut s.memory.modules {
        m.serial = None;
        if let Some(spd) = m.spd.as_mut() {
            spd.serial = None;
        }
    }
    for d in &mut s.storage {
        d.serial = None;
    }
    for d in &mut s.displays {
        d.serial = None;
    }
    for n in &mut s.network {
        n.mac = None;
    }
    s.os.hostname = None;
    if let Some(b) = r.benchmark.as_mut() {
        b.machine.key.clear();
    }
    if let Some(st) = r.stability.as_mut() {
        st.machine.key.clear();
    }
}

pub fn build(
    snapshot: Snapshot,
    benchmark: Option<BenchRun>,
    stability: Option<StressRun>,
    serials: bool,
    checkup: Option<&str>,
) -> Report {
    let mut r = Report {
        schema_version: REPORT_SCHEMA_VERSION,
        generated_at: crate::now_rfc3339(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        checkup: checkup.map(str::to_string),
        serials_included: serials,
        verdict: verdict(&snapshot, stability.as_ref()),
        snapshot,
        benchmark,
        stability,
    };
    if !serials {
        redact(&mut r);
    }
    r
}

pub fn to_html(r: &Report) -> String {
    html::render(r)
}

pub fn reports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("Fathom").join("reports")
}

/// A label usable in a file name: "asus-rog-strix-x670e".
fn slug(s: &str) -> String {
    let mut out: String = s
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    out.trim_matches('-')
        .chars()
        .take(40)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

/// "2026-11-29_14-58_asus-rog-strix" from a timestamp and a PC label.
pub fn file_name(at: &str, label: &str) -> String {
    let stamp: String = at
        .chars()
        .take(16)
        .map(|c| {
            if c == 'T' {
                '_'
            } else if c == ':' {
                '-'
            } else {
                c
            }
        })
        .collect();
    format!(
        "{stamp}_{}",
        if label.is_empty() {
            "pc".into()
        } else {
            slug(label)
        }
    )
}

pub fn pc_label(s: &Snapshot) -> String {
    let sys = &s.system;
    let generic = |p: &str| {
        let p = p.to_ascii_lowercase();
        [
            "system product name",
            "to be filled",
            "default string",
            "o.e.m.",
        ]
        .iter()
        .any(|g| p.contains(g))
    };
    match (&sys.manufacturer, &sys.product) {
        (Some(m), Some(p)) if !generic(p) => format!("{m} {p}"),
        _ => [sys.board_vendor.as_deref(), sys.board_name.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Write <dir>/<name>.json, .html and (if WeasyPrint works) .pdf. Returns the summary.
pub fn save(dir: &Path, r: &Report) -> std::io::Result<ReportSummary> {
    std::fs::create_dir_all(dir)?;
    let label = pc_label(&r.snapshot);
    let name = file_name(&r.generated_at, &label);
    let html = to_html(r);
    let write = |ext: &str, bytes: &[u8]| -> std::io::Result<()> {
        let p = dir.join(format!("{name}.{ext}"));
        let tmp = p.with_extension(format!("{ext}.tmp"));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, p)
    };
    write("json", &serde_json::to_vec_pretty(r).unwrap_or_default())?;
    write("html", html.as_bytes())?;
    let has_pdf = pdf(
        &dir.join(format!("{name}.html")),
        &dir.join(format!("{name}.pdf")),
    )
    .is_ok();
    Ok(ReportSummary {
        name,
        generated_at: r.generated_at.clone(),
        pc_label: label,
        verdict: r.verdict,
        checkup: r.checkup.clone(),
        serials_included: r.serials_included,
        has_pdf,
    })
}

/// HTML → PDF with WeasyPrint (same layout as the HTML's print styles).
pub fn pdf(html: &Path, out: &Path) -> Result<(), String> {
    let o = Command::new("weasyprint")
        .arg("--quiet")
        .arg(html)
        .arg(out)
        .output()
        .map_err(|e| format!("WeasyPrint is not available ({e})"))?;
    if o.status.success() && out.exists() {
        Ok(())
    } else {
        Err(format!(
            "WeasyPrint failed: {}",
            String::from_utf8_lossy(&o.stderr)
                .lines()
                .last()
                .unwrap_or("")
        ))
    }
}

/// Every saved report, newest first.
pub fn list(dir: &Path) -> Vec<ReportSummary> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<ReportSummary> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "json" {
                return None;
            }
            let r: Report = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
            let name = p.file_stem()?.to_string_lossy().into_owned();
            Some(ReportSummary {
                has_pdf: dir.join(format!("{name}.pdf")).exists(),
                name,
                generated_at: r.generated_at,
                pc_label: pc_label(&r.snapshot),
                verdict: r.verdict,
                checkup: r.checkup,
                serials_included: r.serials_included,
            })
        })
        .collect();
    out.sort_by(|a, b| b.generated_at.cmp(&a.generated_at));
    out
}

/// A report's HTML by name (names are checked so no path can escape `dir`).
pub fn read_html(dir: &Path, name: &str) -> Option<String> {
    let ok = !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    ok.then(|| std::fs::read_to_string(dir.join(format!("{name}.html"))).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(serials: bool) -> Report {
        let runs = crate::sample::bench_runs();
        build(
            crate::sample::snapshot(),
            runs.into_iter().next(),
            Some(crate::sample::stress_run()),
            serials,
            Some("quick"),
        )
    }

    #[test]
    fn serials_are_left_out_unless_asked() {
        let r = report(false);
        let json = serde_json::to_string(&r).unwrap();
        let html = to_html(&r);
        let s = crate::sample::snapshot();
        let mut secrets: Vec<String> = [
            s.system.serial.clone(),
            s.system.uuid.clone(),
            s.system.board_serial.clone(),
        ]
        .into_iter()
        .flatten()
        .collect();
        secrets.extend(s.storage.iter().filter_map(|d| d.serial.clone()));
        secrets.extend(s.memory.modules.iter().filter_map(|m| m.serial.clone()));
        secrets.extend(s.network.iter().filter_map(|n| n.mac.clone()));
        assert!(!secrets.is_empty(), "the sample has serials to test with");
        for secret in &secrets {
            assert!(!json.contains(secret.as_str()), "JSON leaks {secret}");
            assert!(!html.contains(secret.as_str()), "HTML leaks {secret}");
        }
        let with = report(true);
        assert!(
            to_html(&with).contains(secrets[0].as_str()),
            "serials appear when asked for"
        );
    }

    #[test]
    fn verdict_follows_findings_and_stability() {
        let mut s = crate::sample::snapshot();
        s.insights = crate::insights::analyze(&s);
        // The sample's findings are all "worth checking" (slow RAM, reallocated sectors).
        assert_eq!(verdict(&s, None), Verdict::NeedsAttention);
        let mut risky = s.clone();
        risky.insights[0].severity = Severity::Risk;
        assert_eq!(verdict(&risky, None), Verdict::ProblemsFound);
        s.insights.retain(|i| i.severity == Severity::Info);
        assert_eq!(verdict(&s, None), Verdict::Healthy);
        let mut st = crate::sample::stress_run();
        st.outcome = StressOutcome::Overheated;
        assert_eq!(verdict(&s, Some(&st)), Verdict::ProblemsFound);
    }

    #[test]
    fn html_has_plain_first_page_and_details() {
        let html = to_html(&report(false));
        for want in [
            "Fathom report",
            "Healthy",
            "What we found",
            "Stability test",
            "Benchmarks",
            "Memory modules",
            "<svg",
        ] {
            let ok = html.contains(want)
                || (want == "Healthy"
                    && (html.contains("Needs attention") || html.contains("Problems found")));
            assert!(ok, "missing {want}");
        }
        assert!(!html.contains("<script"), "reports are static");
    }

    #[test]
    fn saves_three_files_and_lists_them() {
        let dir = tempfile::tempdir().unwrap();
        let s = save(dir.path(), &report(false)).unwrap();
        assert!(dir.path().join(format!("{}.json", s.name)).exists());
        assert!(dir.path().join(format!("{}.html", s.name)).exists());
        // PDF only where WeasyPrint is installed (the image and CI have it).
        if s.has_pdf {
            let pdf = std::fs::read(dir.path().join(format!("{}.pdf", s.name))).unwrap();
            assert!(pdf.starts_with(b"%PDF"));
        }
        let l = list(dir.path());
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, s.name);
        assert!(read_html(dir.path(), &s.name).is_some());
        assert!(read_html(dir.path(), "../../etc/passwd").is_none());
    }
}
