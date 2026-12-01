//! The benchmark runner (Linux only): plans the tests, measures them and
//! describes this PC. Results and history live in the parent module.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::model::*;
use super::{cpu, disk, gpu, memory, memory_theoretical, pc_key, sys};
use crate::model::{CacheInfo, CpuInfo, MemorySummary};
use crate::root::Root;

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
    pub(super) fn wants_group(&self, group: &str) -> bool {
        self.filters
            .iter()
            .any(|f| f == "all" || f == group || f.starts_with(&format!("{group}.")))
    }

    pub(super) fn wants(&self, id: &str) -> bool {
        self.filters.iter().any(|f| {
            f == "all"
                || id == f
                || id.starts_with(&format!("{f}."))
                || id.starts_with(&format!("{f}:"))
        })
    }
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
            gpus: if o.wants_group("gpu") {
                gpu::list()
            } else {
                Vec::new()
            },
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
        self.cpu
            .caches
            .iter()
            .find(|c| c.level == l && c.kind != "instruction")
    }
}

/// Tests to run, plus tests that were wanted but cannot run (and why).
fn plan(ctx: &Ctx, o: &Options) -> (Vec<Test>, Vec<String>) {
    use memory::Op;
    let ops = [
        (Op::Read, "read", "Read"),
        (Op::Write, "write", "Write"),
        (Op::Copy, "copy", "Copy"),
    ];
    let mut t = Vec::new();
    let mut skipped = Vec::new();
    let mut subject: Option<String> = None;
    let mut add = |id: String, group, name: String, unit, hib, kind, subject: &Option<String>| {
        if o.wants(&id) {
            t.push(Test {
                id,
                group,
                name,
                unit,
                higher_is_better: hib,
                kind,
                subject: subject.clone(),
            });
        }
    };
    for (op, key, name) in ops {
        add(
            format!("memory.{key}"),
            BenchGroup::Memory,
            name.into(),
            "GB/s",
            true,
            Kind::MemBw(op),
            &subject,
        );
    }
    add(
        "memory.latency".into(),
        BenchGroup::Memory,
        "Latency".into(),
        "ns",
        false,
        Kind::MemLat,
        &subject,
    );
    for l in 1..=3u8 {
        if ctx.cache(l).is_none() {
            continue;
        }
        for (op, key, name) in ops {
            add(
                format!("cache.l{l}.{key}"),
                BenchGroup::Cache,
                format!("L{l} {}", name.to_lowercase()),
                "GB/s",
                true,
                Kind::CacheBw(l, op),
                &subject,
            );
        }
        add(
            format!("cache.l{l}.latency"),
            BenchGroup::Cache,
            format!("L{l} latency"),
            "ns",
            false,
            Kind::CacheLat(l),
            &subject,
        );
    }
    for k in cpu::Kernel::ALL {
        add(
            format!("cpu.{}.one", k.key()),
            BenchGroup::Cpu,
            format!("{} (one core)", k.name()),
            k.unit(),
            true,
            Kind::Cpu(k, false),
            &subject,
        );
        add(
            format!("cpu.{}.all", k.key()),
            BenchGroup::Cpu,
            format!("{} (all cores)", k.name()),
            k.unit(),
            true,
            Kind::Cpu(k, true),
            &subject,
        );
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
                skipped.push(format!(
                    "{label}: not tested because {why}. Reading it hard could make it worse."
                ));
            }
            continue;
        }
        subject = Some(label);
        for p in [
            disk::Pattern::Seq,
            disk::Pattern::Rand32,
            disk::Pattern::Rand1,
        ] {
            add(
                format!("drive.{}.{}", d.name, p.key()),
                BenchGroup::Drive,
                p.name().into(),
                "MB/s",
                true,
                Kind::DriveRead(i, p),
                &subject,
            );
        }
        if d.boot_medium && ctx.data_dir.is_some() {
            add(
                format!("drive.{}.write", d.name),
                BenchGroup::Drive,
                "Write (FATHOM-DATA)".into(),
                "MB/s",
                true,
                Kind::DriveWrite,
                &subject,
            );
        }
    }
    if o.wants_group("gpu") && ctx.gpus.is_empty() {
        skipped.push(
            "Graphics: no Vulkan driver is available, so the GPU could not be tested.".into(),
        );
    }
    for (i, g) in ctx.gpus.iter().enumerate() {
        subject = Some(if g.software {
            format!("{} (software renderer, no GPU driver)", g.name)
        } else {
            g.name.clone()
        });
        for test in gpu::Test::ALL {
            let id = format!("gpu.{}.{}", g.slug, test.key());
            if test == gpu::Test::Fp64 && !g.fp64 {
                if o.wants(&id) {
                    skipped.push(format!(
                        "{}: double precision is not supported by its driver.",
                        g.name
                    ));
                }
                continue;
            }
            add(
                id,
                BenchGroup::Gpu,
                test.name().into(),
                test.unit(),
                true,
                Kind::Gpu(i, test),
                &subject,
            );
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
    let l3_total = ctx.cache(3).map_or(8 << 20, |c| {
        c.size_kib as usize * 1024 * c.instances.max(1) as usize
    });
    Ok(match kind {
        Kind::MemBw(op) => {
            // Far bigger than every cache together, at most a quarter of free memory.
            let target = if quick { 64 << 20 } else { 1 << 30 };
            let total = (target as u64)
                .min(ctx.available / 4)
                .max(8 * l3_total as u64) as usize;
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
            let per_core = if l == 3 {
                size * c.instances.max(1) as usize / ctx.cores.len().max(1)
            } else {
                size
            };
            memory::bandwidth(op, &ctx.cores, (per_core / 2).max(4096), bw_time)
        }
        Kind::CacheLat(l) => {
            // Between the level below and this one: most loads hit this level.
            let this = ctx.cache(l).map_or(0, |c| c.size_kib as usize * 1024);
            let below = if l > 1 {
                ctx.cache(l - 1).map_or(0, |c| c.size_kib as usize * 1024)
            } else {
                0
            };
            memory::latency(ctx.cores[0], ((below + this) / 2).max(4096), lat_time)
        }
        Kind::DriveRead(i, p) => {
            let d = &ctx.drives[i];
            let dur = Duration::from_millis(match (quick, p) {
                (true, _) => 300,
                (false, disk::Pattern::Rand1) => 2000,
                _ => 3000,
            });
            return disk::read(&Path::new("/dev").join(&d.name), d.size_bytes, p, dur)
                .map_err(|e| e.to_string());
        }
        Kind::DriveWrite => {
            let dir = ctx
                .data_dir
                .as_deref()
                .expect("planned only with a data dir");
            let (max, dur) = if quick {
                (16 << 20, 500)
            } else {
                (256 << 20, 4000)
            };
            return disk::write(dir, max, Duration::from_millis(dur)).map_err(|e| e.to_string());
        }
        Kind::Gpu(i, test) => {
            let dur = Duration::from_millis(if quick { 200 } else { 1500 });
            return gpu::run(ctx.gpus[i].index, test, dur);
        }
        Kind::Cpu(k, all) => {
            let one = [ctx.cores[0]];
            cpu::run(
                k,
                if all { &ctx.cpus } else { &one },
                Duration::from_millis(if quick { 200 } else { 900 }),
            )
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
    on_event(BenchEvent::Start {
        total: tests.len() as u32,
    });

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
        on_event(BenchEvent::Test {
            name: format!("{}: {}", group_name(t.group), t.name),
            done: i as u32,
        });
        // Drive tests run once, for longer: the drive's own cache makes
        // repeats unrepresentative, and three tries would triple the time.
        // GPU tests calibrate their own length; one long try is steadier.
        let n = if matches!(
            t.kind,
            Kind::DriveRead(..) | Kind::DriveWrite | Kind::Gpu(..)
        ) {
            1
        } else {
            tries
        };
        let vals = match (0..n)
            .map(|_| measure(&ctx, t.kind, o.quick))
            .collect::<Result<Vec<f64>, String>>()
        {
            Ok(v) => v,
            Err(e) => {
                let what = t.subject.as_deref().unwrap_or(group_name(t.group));
                skipped.push(format!("{what}: {} could not be measured ({e}).", t.name));
                continue;
            }
        };
        let (best, worst) = if t.higher_is_better {
            (
                vals.iter().cloned().fold(f64::MIN, f64::max),
                vals.iter().cloned().fold(f64::MAX, f64::min),
            )
        } else {
            (
                vals.iter().cloned().fold(f64::MAX, f64::min),
                vals.iter().cloned().fold(f64::MIN, f64::max),
            )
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
            spread_pct: (n > 1)
                .then(|| round3((best - worst).abs() / best.abs().max(1e-9) * 100.0)),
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

fn machine(root: &Root, ctx: &Ctx) -> BenchMachine {
    let sys = crate::collect::system::collect(root);
    let cpu = ctx.cpu.brand.clone();
    let label = match (&sys.manufacturer, &sys.product) {
        (Some(m), Some(p)) if !generic(p) => format!("{m} {p}"),
        _ => [sys.board_vendor.as_deref(), sys.board_name.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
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
        label: if label.is_empty() {
            "This PC".into()
        } else {
            label
        },
        cpu,
        memory: memory_label(&ctx.memory),
        gpu,
    }
}

fn generic(product: &str) -> bool {
    let p = product.to_ascii_lowercase();
    [
        "system product name",
        "to be filled",
        "default string",
        "o.e.m.",
    ]
    .iter()
    .any(|g| p.contains(g))
}

/// "2 × 16 GB DDR5-6000, dual-channel"
fn memory_label(m: &MemorySummary) -> Option<String> {
    let mods: Vec<_> = m
        .modules
        .iter()
        .filter(|x| x.size_bytes.unwrap_or(0) > 0)
        .collect();
    let first = mods.first()?;
    let gb = first.size_bytes? as f64 / (1u64 << 30) as f64;
    let same = mods.iter().all(|x| x.size_bytes == first.size_bytes);
    let size = if same {
        format!("{} × {gb:.0} GB", mods.len())
    } else {
        format!("{} modules", mods.len())
    };
    let speed = match (
        &first.kind,
        mods.iter().filter_map(|x| x.configured_mts).min(),
    ) {
        (Some(k), Some(s)) => format!(" {k}-{s}"),
        (Some(k), None) => format!(" {k}"),
        _ => String::new(),
    };
    let chans = memory_theoretical(m)
        .map(|(_, n)| format!(", {}", n.split(" memory").next().unwrap_or_default()))
        .unwrap_or_default();
    Some(format!("{size}{speed}{chans}"))
}
