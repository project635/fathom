//! Benchmarks: memory, cache, processor, drives and GPU compute. `run()` measures the selected tests, best of three tries,
//! with the CPU in maximum-performance mode, and reports each result through
//! a callback as it lands. Runs are saved as JSON on FATHOM-DATA.
//!
//! Scores are Fathom's own: comparable between Fathom runs and PCs, not with
//! AIDA64's numbers (different test code).

pub mod cpu;
pub mod disk;
pub mod gpu;
pub mod job;
pub mod memory;
pub mod model;
pub mod sys;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::model::{CacheInfo, CpuInfo, MemorySummary};
use crate::root::Root;
use model::*;

/// What to run, e.g. ["all"], ["memory", "cache"], ["cpu.aes"].
#[derive(Debug, Clone)]
pub struct Options {
    pub filters: Vec<String>,
    /// Short tries, one each: for CI and quick checks.
    pub quick: bool,
    /// FATHOM-DATA mount point: enables the stick's write test.
    pub data_dir: Option<PathBuf>,
}

impl Options {
    /// True if any test of `group` could be wanted.
    fn wants_group(&self, group: &str) -> bool {
        self.filters.iter().any(|f| f == "all" || f == group || f.starts_with(&format!("{group}.")))
    }

    fn wants(&self, id: &str) -> bool {
        self.filters.iter().any(|f| f == "all" || id == f || id.starts_with(&format!("{f}.")) || id.starts_with(&format!("{f}:")))
    }
}

/// A filter must be short, plain ids: "all", "memory", "cpu.aes", "drive:nvme0n1".
pub fn valid_filter(f: &str) -> bool {
    // fathomd reads at most 64 bytes per request ("bench-start " + filters).
    !f.is_empty() && f.len() <= 50 && f.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    MemBw(memory::Op),
    MemLat,
    CacheBw(u8, memory::Op),
    CacheLat(u8),
    Cpu(cpu::Kernel, bool),
    /// Index into Ctx::drives.
    DriveRead(usize, disk::Pattern),
    DriveWrite,
    /// Index into Ctx::gpus.
    Gpu(usize, gpu::Test),
}

struct Test {
    id: String,
    group: BenchGroup,
    name: String,
    unit: &'static str,
    higher_is_better: bool,
    kind: Kind,
    subject: Option<String>,
}

/// Everything the tests need to know about this machine.
struct Ctx {
    cpus: Vec<usize>,
    cores: Vec<usize>,
    cpu: CpuInfo,
    memory: MemorySummary,
    available: u64,
    drives: Vec<crate::model::DriveInfo>,
    data_dir: Option<PathBuf>,
    gpus: Vec<gpu::Gpu>,
}

impl Ctx {
    fn read(root: &Root, o: &Options) -> Ctx {
        let mut notes = Vec::new();
        let cpus = sys::online_cpus();
        let memory = crate::collect::memory::collect(root, &mut notes);
        // Drive health (SMART) needs root; only read drives when we have it.
        // SAFETY: geteuid has no preconditions.
        let root_user = unsafe { libc::geteuid() } == 0;
        let drives = if o.wants_group("drive") && root_user {
            crate::collect::storage::collect(root, true, &mut notes)
        } else {
            Vec::new()
        };
        Ctx {
            gpus: if o.wants_group("gpu") { gpu::list() } else { Vec::new() },
            drives,
            data_dir: o.data_dir.clone(),
            cores: sys::one_per_core(root, &cpus),
            cpus,
            cpu: crate::collect::cpu::collect(root, &mut notes),
            available: memory.available_bytes.unwrap_or(1 << 30),
            memory,
        }
    }

    /// Size in bytes of one instance of cache level `l` (data or unified).
    fn cache(&self, l: u8) -> Option<&CacheInfo> {
        self.cpu.caches.iter().find(|c| c.level == l && c.kind != "instruction")
    }
}

/// Tests to run, plus tests that were wanted but cannot run (and why).
fn plan(ctx: &Ctx, o: &Options) -> (Vec<Test>, Vec<String>) {
    use memory::Op;
    let ops = [(Op::Read, "read", "Read"), (Op::Write, "write", "Write"), (Op::Copy, "copy", "Copy")];
    let mut t = Vec::new();
    let mut skipped = Vec::new();
    let mut subject: Option<String> = None;
    let mut add = |id: String, group, name: String, unit, hib, kind, subject: &Option<String>| {
        if o.wants(&id) {
            t.push(Test { id, group, name, unit, higher_is_better: hib, kind, subject: subject.clone() });
        }
    };
    for (op, key, name) in ops {
        add(format!("memory.{key}"), BenchGroup::Memory, name.into(), "GB/s", true, Kind::MemBw(op), &subject);
    }
    add("memory.latency".into(), BenchGroup::Memory, "Latency".into(), "ns", false, Kind::MemLat, &subject);
    for l in 1..=3u8 {
        if ctx.cache(l).is_none() {
            continue;
        }
        for (op, key, name) in ops {
            add(format!("cache.l{l}.{key}"), BenchGroup::Cache, format!("L{l} {}", name.to_lowercase()), "GB/s", true, Kind::CacheBw(l, op), &subject);
        }
        add(format!("cache.l{l}.latency"), BenchGroup::Cache, format!("L{l} latency"), "ns", false, Kind::CacheLat(l), &subject);
    }
    for k in cpu::Kernel::ALL {
        add(format!("cpu.{}.one", k.key()), BenchGroup::Cpu, format!("{} (one core)", k.name()), k.unit(), true, Kind::Cpu(k, false), &subject);
        add(format!("cpu.{}.all", k.key()), BenchGroup::Cpu, format!("{} (all cores)", k.name()), k.unit(), true, Kind::Cpu(k, true), &subject);
    }
    if o.wants_group("drive") && ctx.drives.is_empty() {
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } != 0 {
            skipped.push("Drives: reading drives directly needs the Fathom service (root).".into());
        }
    }
    for (i, d) in ctx.drives.iter().enumerate() {
        let label = match &d.model {
            Some(m) => format!("{m} ({})", d.name),
            None => d.name.clone(),
        };
        if let Some(why) = disk::unsafe_to_test(d) {
            if o.wants(&format!("drive.{}.seq", d.name)) {
                skipped.push(format!("{label}: not tested because {why}. Reading it hard could make it worse."));
            }
            continue;
        }
        subject = Some(label);
        for p in [disk::Pattern::Seq, disk::Pattern::Rand32, disk::Pattern::Rand1] {
            add(format!("drive.{}.{}", d.name, p.key()), BenchGroup::Drive, p.name().into(), "MB/s", true, Kind::DriveRead(i, p), &subject);
        }
        if d.boot_medium && ctx.data_dir.is_some() {
            add(format!("drive.{}.write", d.name), BenchGroup::Drive, "Write (FATHOM-DATA)".into(), "MB/s", true, Kind::DriveWrite, &subject);
        }
    }
    if o.wants_group("gpu") && ctx.gpus.is_empty() {
        skipped.push("Graphics: no Vulkan driver is available, so the GPU could not be tested.".into());
    }
    for (i, g) in ctx.gpus.iter().enumerate() {
        subject = Some(if g.software { format!("{} (software renderer, no GPU driver)", g.name) } else { g.name.clone() });
        for test in gpu::Test::ALL {
            let id = format!("gpu.{}.{}", g.slug, test.key());
            if test == gpu::Test::Fp64 && !g.fp64 {
                if o.wants(&id) {
                    skipped.push(format!("{}: double precision is not supported by its driver.", g.name));
                }
                continue;
            }
            add(id, BenchGroup::Gpu, test.name().into(), test.unit(), true, Kind::Gpu(i, test), &subject);
        }
    }
    (t, skipped)
}

/// Measure one test once. Only drive tests can fail (no access, I/O error).
fn measure(ctx: &Ctx, kind: Kind, quick: bool) -> Result<f64, String> {
    // Tries are short and repeated three times; together with the warm-up
    // this keeps "Run all" around two minutes.
    let bw_time = Duration::from_millis(match (quick, kind) {
        (true, _) => 150,
        (false, Kind::MemBw(_)) => 700,
        _ => 400,
    });
    let lat_time = Duration::from_millis(if quick { 150 } else { 400 });
    let l3_total = ctx.cache(3).map_or(8 << 20, |c| c.size_kib as usize * 1024 * c.instances.max(1) as usize);
    Ok(match kind {
        Kind::MemBw(op) => {
            // Far bigger than every cache together, at most a quarter of free memory.
            let target = if quick { 64 << 20 } else { 1 << 30 };
            let total = (target as u64).min(ctx.available / 4).max(8 * l3_total as u64) as usize;
            memory::bandwidth(op, &ctx.cpus, total / ctx.cpus.len().max(1), bw_time)
        }
        Kind::MemLat => {
            let bytes = if quick { 64 << 20 } else { 256 << 20 };
            memory::latency(ctx.cores[0], bytes.max(8 * l3_total), lat_time)
        }
        Kind::CacheBw(l, op) => {
            let c = ctx.cache(l).expect("planned only when present");
            let size = c.size_kib as usize * 1024;
            // Half of what each core has of this level keeps the data inside it.
            let per_core = if l == 3 { size * c.instances.max(1) as usize / ctx.cores.len().max(1) } else { size };
            memory::bandwidth(op, &ctx.cores, (per_core / 2).max(4096), bw_time)
        }
        Kind::CacheLat(l) => {
            // Between the level below and this one: most loads hit this level.
            let this = ctx.cache(l).map_or(0, |c| c.size_kib as usize * 1024);
            let below = if l > 1 { ctx.cache(l - 1).map_or(0, |c| c.size_kib as usize * 1024) } else { 0 };
            memory::latency(ctx.cores[0], ((below + this) / 2).max(4096), lat_time)
        }
        Kind::DriveRead(i, p) => {
            let d = &ctx.drives[i];
            let dur = Duration::from_millis(match (quick, p) {
                (true, _) => 300,
                (false, disk::Pattern::Rand1) => 2000,
                _ => 3000,
            });
            return disk::read(&Path::new("/dev").join(&d.name), d.size_bytes, p, dur).map_err(|e| e.to_string());
        }
        Kind::DriveWrite => {
            let dir = ctx.data_dir.as_deref().expect("planned only with a data dir");
            let (max, dur) = if quick { (16 << 20, 500) } else { (256 << 20, 4000) };
            return disk::write(dir, max, Duration::from_millis(dur)).map_err(|e| e.to_string());
        }
        Kind::Gpu(i, test) => {
            let dur = Duration::from_millis(if quick { 200 } else { 1500 });
            return gpu::run(ctx.gpus[i].index, test, dur);
        }
        Kind::Cpu(k, all) => {
            let one = [ctx.cores[0]];
            cpu::run(k, if all { &ctx.cpus } else { &one }, Duration::from_millis(if quick { 200 } else { 900 }))
        }
    })
}

/// Run the selected benchmarks. `on_event` sees progress and each result.
pub fn run(o: &Options, mut on_event: impl FnMut(BenchEvent)) -> BenchRun {
    let root = Root::live();
    let started = Instant::now();
    let started_at = crate::now_rfc3339();
    let ctx = Ctx::read(&root, o);
    let (tests, mut skipped) = plan(&ctx, o);
    on_event(BenchEvent::Start { total: tests.len() as u32 });

    let perf = sys::PerformanceMode::enable(&ctx.cpus);
    let watch = sys::Watch::start();
    if !o.quick {
        // Let boost clocks and the governor settle before the first number.
        cpu::run(cpu::Kernel::Fp64, &ctx.cpus, Duration::from_secs(2));
    }
    let tries = if o.quick { 1 } else { 3 };
    let link_limits: Vec<_> = ctx.drives.iter().map(disk::link_limit).collect();
    let (bw_theory, bw_note) = memory_theoretical(&ctx.memory).unzip();
    let mut results = Vec::new();
    for (i, t) in tests.iter().enumerate() {
        on_event(BenchEvent::Test { name: format!("{}: {}", group_name(t.group), t.name), done: i as u32 });
        // Drive tests run once, for longer: the drive's own cache makes
        // repeats unrepresentative, and three tries would triple the time.
        // GPU tests calibrate their own length; one long try is steadier.
        let n = if matches!(t.kind, Kind::DriveRead(..) | Kind::DriveWrite | Kind::Gpu(..)) { 1 } else { tries };
        let vals = match (0..n).map(|_| measure(&ctx, t.kind, o.quick)).collect::<Result<Vec<f64>, String>>() {
            Ok(v) => v,
            Err(e) => {
                let what = t.subject.as_deref().unwrap_or(group_name(t.group));
                skipped.push(format!("{what}: {} could not be measured ({e}).", t.name));
                continue;
            }
        };
        let (best, worst) = if t.higher_is_better {
            (vals.iter().cloned().fold(f64::MIN, f64::max), vals.iter().cloned().fold(f64::MAX, f64::min))
        } else {
            (vals.iter().cloned().fold(f64::MAX, f64::min), vals.iter().cloned().fold(f64::MIN, f64::max))
        };
        let (theoretical, note) = match t.kind {
            Kind::MemBw(_) => (bw_theory, bw_note.clone()),
            Kind::DriveRead(i, disk::Pattern::Seq) => link_limits[i].clone().unzip(),
            _ => (None, None),
        };
        let r = BenchResult {
            id: t.id.clone(),
            group: t.group,
            name: t.name.clone(),
            unit: t.unit.into(),
            value: round3(best),
            higher_is_better: t.higher_is_better,
            theoretical: theoretical.map(round3),
            theoretical_note: note,
            subject: t.subject.clone(),
            spread_pct: (n > 1).then(|| round3((best - worst).abs() / best.abs().max(1e-9) * 100.0)),
        };
        on_event(BenchEvent::Result(r.clone()));
        results.push(r);
    }
    let (throttled, max_temp) = watch.finish();
    let performance_mode = perf.active;
    drop(perf); // restore the CPU's normal power settings

    let run = BenchRun {
        schema_version: BENCH_SCHEMA_VERSION,
        started_at,
        duration_ms: started.elapsed().as_millis() as u64,
        app_version: env!("CARGO_PKG_VERSION").into(),
        machine: machine(&root, &ctx),
        conditions: BenchConditions {
            performance_mode,
            on_battery: sys::on_battery(&root),
            throttled,
            max_cpu_temp_c: max_temp.map(|t| (t * 10.0).round() / 10.0),
            quick: o.quick,
        },
        results,
        skipped,
    };
    on_event(BenchEvent::Finished(run.clone()));
    run
}

fn group_name(g: BenchGroup) -> &'static str {
    match g {
        BenchGroup::Memory => "Memory",
        BenchGroup::Cache => "Cache",
        BenchGroup::Cpu => "Processor",
        BenchGroup::Drive => "Drives",
        BenchGroup::Gpu => "Graphics",
    }
}

fn round3(v: f64) -> f64 {
    // Three significant-ish decimals are plenty for display and comparison.
    (v * 1000.0).round() / 1000.0
}

// --- Theoretical memory bandwidth -------------------------------------------

/// Channel a module sits in, from its SMBIOS bank or slot name:
/// "P0 CHANNEL A", "ChannelB-DIMM0", "CHA_DIMM1", "DIMM_A2", "A1", "Controller1-ChannelA".
pub fn channel_of(bank: Option<&str>, locator: Option<&str>) -> Option<String> {
    let prefix = |s: &str| {
        // Socket / controller part, so two sockets' channel A differ.
        ["CONTROLLER", "NODE", "P"].iter().find_map(|p| {
            let i = s.find(p)?;
            let rest = &s[i + p.len()..];
            let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            (!d.is_empty() && (i == 0 || !s.as_bytes()[i - 1].is_ascii_alphabetic())).then(|| format!("{p}{d}-"))
        })
    };
    for raw in [bank, locator].into_iter().flatten() {
        let s = raw.to_ascii_uppercase();
        let letter_after = |at: usize| s[at..].trim_start_matches([' ', '-', '_']).chars().next().filter(|c| c.is_ascii_uppercase());
        if let Some(i) = s.find("CHANNEL") {
            if let Some(c) = letter_after(i + 7) {
                return Some(format!("{}{c}", prefix(&s).unwrap_or_default()));
            }
        }
        if let Some(i) = s.find("CH") {
            let after = &s[i + 2..];
            if let Some(c) = after.chars().next().filter(|c| c.is_ascii_uppercase()) {
                if after.chars().nth(1).is_none_or(|n| !n.is_ascii_alphabetic()) {
                    return Some(format!("{}{c}", prefix(&s).unwrap_or_default()));
                }
            }
        }
    }
    // Slot names like "DIMM_A2", "DIMMB1", "A1": letter = channel.
    let loc = locator?.to_ascii_uppercase();
    let tail = loc.rsplit(['_', ' ', '-']).next().unwrap_or(&loc);
    let tail = tail.strip_prefix("DIMM").unwrap_or(tail);
    let mut ch = tail.chars();
    match (ch.next(), ch.next(), ch.next()) {
        (Some(l @ 'A'..='H'), Some(d), None) if d.is_ascii_digit() => Some(l.to_string()),
        _ => None,
    }
}

/// Peak bandwidth (GB/s) = channels × transfers/s × 8 bytes per transfer,
/// when every module's channel and the running speed are known.
pub fn memory_theoretical(m: &MemorySummary) -> Option<(f64, String)> {
    let mods: Vec<_> = m.modules.iter().filter(|x| x.size_bytes.unwrap_or(0) > 0).collect();
    if mods.is_empty() {
        return None;
    }
    let mut chans = std::collections::BTreeSet::new();
    for x in &mods {
        chans.insert(channel_of(x.bank.as_deref(), x.locator.as_deref())?);
    }
    let mts = mods.iter().filter_map(|x| x.configured_mts).min()?;
    let n = chans.len();
    let gbs = n as f64 * mts as f64 * 8.0 / 1000.0;
    let words = ["", "single", "dual", "triple", "quad", "", "six", "", "eight"];
    let chan = words.get(n).filter(|w| !w.is_empty()).map_or(format!("{n}-channel"), |w| format!("{w}-channel"));
    Some((gbs, format!("{chan} memory at {mts} MT/s × 8 bytes = {gbs:.1} GB/s")))
}

// --- Machine identity ---------------------------------------------------------

fn fnv1a(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Stable per-PC key: a hash, so serial numbers never land in the file.
pub fn machine_key(ident: &str, cpu: &str) -> String {
    fnv1a(&format!("{ident}|{cpu}"))
}

/// The key for this PC from its SMBIOS identity (UUID, else a serial, else
/// the product, board and memory modules). The snapshot carries the same key so the UI
/// can find this PC's earlier runs.
pub fn pc_key(sys: &crate::model::SystemInfo, cpu: &CpuInfo, memory: &MemorySummary) -> String {
    let ident = [sys.uuid.as_deref(), sys.board_serial.as_deref(), sys.serial.as_deref()]
        .into_iter()
        .flatten()
        .next()
        .map(str::to_string)
        .unwrap_or_else(|| {
            // No serials (virtual machines, some white-box boards): use what
            // stays the same between boots. Not MemTotal, which the kernel
            // can report a little differently from one boot to the next.
            let modules: Vec<String> = memory
                .modules
                .iter()
                .map(|m| format!("{}:{}", m.size_bytes.unwrap_or(0), m.serial.as_deref().unwrap_or("")))
                .collect();
            format!("{:?}|{:?}|{:?}|{:?}|{}", sys.manufacturer, sys.product, sys.board_vendor, sys.board_name, modules.join(","))
        });
    machine_key(&ident, cpu.brand.as_deref().unwrap_or(""))
}

fn machine(root: &Root, ctx: &Ctx) -> BenchMachine {
    let sys = crate::collect::system::collect(root);
    let cpu = ctx.cpu.brand.clone();
    let label = match (&sys.manufacturer, &sys.product) {
        (Some(m), Some(p)) if !generic(p) => format!("{m} {p}"),
        _ => [sys.board_vendor.as_deref(), sys.board_name.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" "),
    };
    let ids = crate::ids::IdDb::pci(root);
    let pci = crate::collect::pci::collect(root, &ids);
    let gpu = crate::collect::gpu::collect(root, &pci)
        .into_iter()
        .find(|g| !g.integrated)
        .or_else(|| crate::collect::gpu::collect(root, &pci).into_iter().next())
        .and_then(|g| g.board.or(g.name));
    BenchMachine {
        key: pc_key(&sys, &ctx.cpu, &ctx.memory),
        label: if label.is_empty() { "This PC".into() } else { label },
        cpu,
        memory: memory_label(&ctx.memory),
        gpu,
    }
}

fn generic(product: &str) -> bool {
    let p = product.to_ascii_lowercase();
    ["system product name", "to be filled", "default string", "o.e.m."].iter().any(|g| p.contains(g))
}

/// "2 × 16 GB DDR5-6000, dual-channel"
fn memory_label(m: &MemorySummary) -> Option<String> {
    let mods: Vec<_> = m.modules.iter().filter(|x| x.size_bytes.unwrap_or(0) > 0).collect();
    let first = mods.first()?;
    let gb = first.size_bytes? as f64 / (1u64 << 30) as f64;
    let same = mods.iter().all(|x| x.size_bytes == first.size_bytes);
    let size = if same { format!("{} × {gb:.0} GB", mods.len()) } else { format!("{} modules", mods.len()) };
    let speed = match (&first.kind, mods.iter().filter_map(|x| x.configured_mts).min()) {
        (Some(k), Some(s)) => format!(" {k}-{s}"),
        (Some(k), None) => format!(" {k}"),
        _ => String::new(),
    };
    let chans = memory_theoretical(m).map(|(_, n)| format!(", {}", n.split(" memory").next().unwrap_or_default())).unwrap_or_default();
    Some(format!("{size}{speed}{chans}"))
}

// --- History --------------------------------------------------------------------

/// Where runs are saved on the FATHOM-DATA drive.
pub fn history_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("Fathom").join("benchmarks")
}

/// Save a run as <time>-<pc>.json; returns the file path.
pub fn save(data_dir: &Path, run: &BenchRun) -> std::io::Result<PathBuf> {
    let dir = history_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let stamp: String = run.started_at.chars().filter(|c| c.is_ascii_alphanumeric()).take(15).collect();
    let path = dir.join(format!("{stamp}-{}.json", &run.machine.key[..8.min(run.machine.key.len())]));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(run).unwrap_or_default())?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Every saved run, newest first (unreadable files are skipped).
pub fn history(data_dir: &Path) -> Vec<BenchRun> {
    let Ok(rd) = std::fs::read_dir(history_dir(data_dir)) else { return Vec::new() };
    let mut runs: Vec<BenchRun> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    runs.truncate(500);
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MemoryModule;

    #[test]
    fn channels_from_common_slot_names() {
        let c = |b: Option<&str>, l: &str| channel_of(b, Some(l));
        assert_eq!(c(Some("P0 CHANNEL A"), "DIMM 0").as_deref(), Some("P0-A"));
        assert_eq!(c(Some("P0 CHANNEL B"), "DIMM 1").as_deref(), Some("P0-B"));
        assert_eq!(c(Some("BANK 0"), "ChannelA-DIMM0").as_deref(), Some("A"));
        assert_eq!(c(Some("BANK 1"), "ChannelB-DIMM1").as_deref(), Some("B"));
        assert_eq!(c(None, "Controller1-ChannelA-DIMM0").as_deref(), Some("CONTROLLER1-A"));
        assert_eq!(c(None, "CHA_DIMM1").as_deref(), Some("A"));
        assert_eq!(c(None, "DIMM_B2").as_deref(), Some("B"));
        assert_eq!(c(None, "A1").as_deref(), Some("A"));
        assert_eq!(c(Some("BANK 0"), "DIMM 0"), None);
    }

    #[test]
    fn dual_channel_ddr5_6000_is_96_gbs() {
        let module = |bank: &str| MemoryModule {
            bank: Some(bank.into()),
            locator: Some("DIMM 1".into()),
            size_bytes: Some(16 << 30),
            configured_mts: Some(6000),
            ..Default::default()
        };
        let m = MemorySummary { modules: vec![module("P0 CHANNEL A"), module("P0 CHANNEL B")], ..Default::default() };
        let (gbs, note) = memory_theoretical(&m).unwrap();
        assert_eq!(gbs, 96.0);
        assert!(note.starts_with("dual-channel"), "{note}");
    }

    #[test]
    fn unknown_slot_names_give_no_theoretical() {
        let m = MemorySummary {
            modules: vec![MemoryModule { locator: Some("DIMM 0".into()), size_bytes: Some(8 << 30), configured_mts: Some(3200), ..Default::default() }],
            ..Default::default()
        };
        assert!(memory_theoretical(&m).is_none());
    }

    #[test]
    fn pc_key_is_stable_without_serials() {
        use crate::model::{MemoryModule, SystemInfo};
        let sys = SystemInfo { manufacturer: Some("QEMU".into()), product: Some("Standard PC".into()), ..Default::default() };
        let cpu = CpuInfo { brand: Some("Xeon".into()), ..Default::default() };
        let mem = |total| MemorySummary {
            total_bytes: Some(total),
            modules: vec![MemoryModule { size_bytes: Some(4 << 30), ..Default::default() }],
            ..Default::default()
        };
        // MemTotal moves a little between boots; the key must not.
        assert_eq!(pc_key(&sys, &cpu, &mem(4_065_603_584)), pc_key(&sys, &cpu, &mem(4_065_607_680)));
        let other = SystemInfo { uuid: Some("abc".into()), ..sys.clone() };
        assert_ne!(pc_key(&sys, &cpu, &mem(1)), pc_key(&other, &cpu, &mem(1)));
    }

    #[test]
    fn filters() {
        let o = Options { filters: vec!["cpu.aes".into(), "memory".into()], quick: true, data_dir: None };
        assert!(o.wants("cpu.aes.one") && o.wants("memory.read") && !o.wants("cpu.sha256.one") && !o.wants("cache.l1.read"));
        assert!(valid_filter("drive:nvme0n1") && !valid_filter("all; rm") && !valid_filter(""));
    }

    #[test]
    fn quick_run_of_two_tests() {
        let o = Options { filters: vec!["cpu.queens".into()], quick: true, data_dir: None };
        let mut events = 0;
        let run = run(&o, |_| events += 1);
        assert_eq!(run.results.len(), 2);
        assert!(run.results.iter().all(|r| r.value > 0.0));
        assert_eq!(events, 1 + 2 * 2 + 1); // start, (test + result) × 2, finished
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &run).unwrap();
        assert_eq!(history(dir.path()).len(), 1);
    }
}
