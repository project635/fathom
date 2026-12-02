<!-- Benchmarks. Easy: this PC's scores with context (what the hardware allows,
     and the previous run). Pro adds a second view that ranks every PC saved
     on the stick for one test. Runs happen in fathomd's child process. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../lib/state.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";
  import BenchCompare from "../components/BenchCompare.svelte";
  import {
    bench, loadBench, startBench, stopBench, latestFor, verdict, fmtScore, shortDate, runTarget,
    type Latest,
  } from "../lib/bench.svelte";
  import type { BenchGroup } from "../types/generated/BenchGroup";

  onMount(loadBench);

  let view = $state<"pc" | "compare">("pc");
  // Fathom for Windows shows the PC opened from Saved results (or the open record's).
  const key = $derived(app.focusKey ?? app.snapshot?.bench_key ?? null);
  const canRun = $derived(!app.viewer);
  const status = $derived(bench.status);
  const running = $derived(status?.running ?? false);
  const latest = $derived(latestFor(key, status?.run ?? null));
  // The run that just finished in this session, for its conditions.
  const lastRun = $derived(status?.run && !running && status.run.conditions ? status.run : null);
  const onBattery = $derived(app.snapshot?.power?.ac_online === false);

  // Display order and the tests each group has (results may be missing).
  const GROUPS: { group: BenchGroup; title: string; meta: string; target: string }[] = [
    { group: "memory", title: "Memory", meta: "How fast the processor reads and writes main memory, and how long one access takes.", target: "memory" },
    { group: "cache", title: "Cache", meta: "The processor's own fast memory, level by level (all cores together).", target: "cache" },
    { group: "cpu", title: "Processor", meta: "Typical kinds of work, on one core and on all of them at once.", target: "cpu" },
  ];
  const MEMORY = ["memory.read", "memory.write", "memory.copy", "memory.latency"];
  const CACHE = [1, 2, 3].flatMap((l) => ["read", "write", "copy", "latency"].map((k) => `cache.l${l}.${k}`));
  const CPU = ["queens", "fp32", "fp64", "aes", "sha256", "deflate"];
  const CPU_NAMES: Record<string, string> = {
    queens: "Integer (Queens)",
    fp32: "Floating point, single precision",
    fp64: "Floating point, double precision",
    aes: "AES-256 encryption",
    sha256: "SHA-256 hashing",
    deflate: "Compression",
  };
  const NAMES: Record<string, string> = { "memory.read": "Read", "memory.write": "Write", "memory.copy": "Copy", "memory.latency": "Latency" };
  const cacheName = (id: string) => {
    const [, l, k] = id.split(".");
    return `${l.toUpperCase()} ${k}`;
  };
  const UNITS: Record<string, string> = { latency: "ns" };

  // Drives: the snapshot's list (so untested drives show), plus any drive
  // that has results. Keyed by kernel name.
  const drives = $derived.by(() => {
    const out = new Map<string, string>();
    for (const d of app.snapshot?.storage ?? []) out.set(d.name, d.model ? `${d.model} (${d.name})` : d.name);
    for (const [id, l] of latest) {
      if (id.startsWith("drive.")) {
        const dev = id.split(".")[1];
        if (!out.has(dev)) out.set(dev, l.result.subject ?? dev);
      }
    }
    return [...out.entries()];
  });
  const DRIVE_TESTS = [
    ["seq", "Sequential read"],
    ["rand32", "Random 4K read, 32 at once"],
    ["rand1", "Random 4K read, one at a time"],
    ["write", "Write (FATHOM-DATA)"],
  ];
  // GPUs that have results, keyed by the id slug (from the Vulkan name).
  const gpus = $derived.by(() => {
    const out = new Map<string, string>();
    for (const [id, l] of latest) if (id.startsWith("gpu.")) out.set(id.split(".")[1], l.result.subject ?? id.split(".")[1]);
    return [...out.entries()];
  });
  const GPU_TESTS = [
    ["fp32", "Compute, single precision", "GFLOPS"],
    ["fp64", "Compute, double precision", "GFLOPS"],
    ["mem", "Video memory copy", "GB/s"],
  ];
  const skipped = $derived(status?.run?.skipped ?? []);

  const pct = $derived(status && status.total ? Math.round((status.done / status.total) * 100) : 0);
  const hasCache = $derived(CACHE.some((id) => latest.has(id)) || !bench.history.length);

  // PC label of the results shown (viewer mode).
  const latestPc = $derived(bench.history.find((r) => r.machine.key === key)?.machine.label ?? null);

  function run(tests: string[]) {
    if (!running) startBench(tests);
  }
</script>

<PageHead
  title="Benchmarks"
  sub="How fast this PC's memory, processor, drives and graphics card are. Scores compare between Fathom runs and PCs, not with other benchmark programs."
/>

{#if !canRun}
  <div class="notice viewer-howto" role="note">
    <p><strong>Benchmarks run from the Fathom stick.</strong> Inside Windows, background work would skew the scores, so this page shows saved results{latestPc ? ` (below: ${latestPc})` : ""}.</p>
    <ol>
      <li>Restart this PC from the Fathom stick.</li>
      <li>Open <strong>Benchmarks</strong> and choose <strong>Run all benchmarks</strong> (or one group).</li>
      <li>Back in Windows, the new results appear here. <strong>Compare PCs</strong> (Pro view) lines up every PC.</li>
    </ol>
  </div>
{:else}
<div class="runbar" class:active={running}>
  {#if running && status}
    <div class="progress">
      <p class="now">
        <strong>Measuring {status.current ?? "…"}</strong>
        <span class="dim">{status.done} of {status.total} done</span>
      </p>
      <div class="track" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct} aria-label="Benchmark progress">
        <span style:width={`${pct}%`}></span>
      </div>
      <p class="dim small">Leave the PC alone until it finishes, so other work does not lower the scores.</p>
    </div>
    <button class="secondary" onclick={stopBench}>Stop</button>
  {:else}
    <div>
      <button class="primary" onclick={() => run(["all"])} disabled={!bench.loaded}>Run all benchmarks</button>
      <p class="dim small">
        Takes about two minutes. Fathom sets the processor to full speed for the run and back afterwards.
      </p>
    </div>
  {/if}
</div>
{/if}

{#if onBattery && canRun}
  <p class="note watch" role="status">This PC is running on battery. Plug it in first: on battery, most PCs slow down and the scores come out lower.</p>
{/if}
{#if lastRun?.conditions.throttled}
  <p class="note watch" role="status">
    The processor slowed itself down from heat during this run{lastRun.conditions.max_cpu_temp_c != null
      ? ` (it reached ${lastRun.conditions.max_cpu_temp_c.toFixed(0)} °C)`
      : ""}. Processor scores are lower than this PC can do; check its cooling (Stability test, Sensors).
  </p>
{/if}
{#if status?.error}<p class="note risk" role="alert">{status.error}</p>{/if}
{#if !running && skipped.length}
  <div class="note" role="status">
    <p><strong>Not tested in this run:</strong></p>
    <ul>{#each skipped as s, i (i)}<li>{s}</li>{/each}</ul>
  </div>
{/if}
{#if bench.error}<p class="note risk" role="alert">{bench.error}</p>{/if}

{#if app.mode === "pro"}
  <div class="seg" role="radiogroup" aria-label="Benchmark view">
    <button role="radio" aria-checked={view === "pc"} onclick={() => (view = "pc")}>This PC</button>
    <button role="radio" aria-checked={view === "compare"} onclick={() => (view = "compare")}>Compare PCs</button>
  </div>
{/if}

{#if app.mode === "pro" && view === "compare"}
  <BenchCompare thisKey={key} />
{:else}
  {#snippet context(l: Latest | undefined)}
    {#if l}
      {@const v = verdict(l)}
      {@const r = l.result}
      {#if r.theoretical}
        {@const share = Math.min(1, r.value / r.theoretical)}
        <div class="bar" title={r.theoretical_note ?? ""}><span style:width={`${share * 100}%`}></span></div>
        <p class="small">
          {(share * 100).toFixed(0)}% of {fmtScore(r.theoretical)} {r.unit}, {r.group === "drive" ? "what its connection allows" : "the most this memory can move"}.
        </p>
      {/if}
      <p class="small verdict {v.tone}">{v.text}</p>
      {#if app.mode === "pro"}
        <p class="small dim">
          Measured {shortDate(l.at)}{r.spread_pct != null ? `; tries within ${r.spread_pct.toFixed(1)}%` : ""}{l.previous
            ? `; before: ${fmtScore(l.previous.value)} ${r.unit}`
            : ""}
        </p>
      {/if}
    {:else}
      <p class="small dim">Not measured yet.</p>
    {/if}
  {/snippet}

  {#snippet score(l: Latest | undefined, unit: string)}
    {#if l}<span class="val">{fmtScore(l.result.value)}</span> <span class="unit">{l.result.unit}</span>
    {:else}<span class="dim">—</span> <span class="unit">{unit}</span>{/if}
  {/snippet}

  {#each GROUPS as g (g.group)}
    {#if g.group !== "cache" || hasCache}
      <Section title={g.title} meta={g.meta}>
        <div class="group-run">
          {#if canRun}<button class="link" onclick={() => run([g.target])} disabled={running}>Run {g.title.toLowerCase()} tests</button>{/if}
        </div>
        {#if g.group === "cpu"}
          <table class="data-table bench">
            <thead>
              <tr><th scope="col">Test</th><th scope="col" class="num">One core</th><th scope="col" class="num">All cores</th><th scope="col">Compared with</th><th scope="col"><span class="visually-hidden">Run</span></th></tr>
            </thead>
            <tbody>
              {#each CPU as k (k)}
                {@const one = latest.get(`cpu.${k}.one`)}
                {@const all = latest.get(`cpu.${k}.all`)}
                <tr>
                  <th scope="row">{CPU_NAMES[k]}</th>
                  <td class="num">{@render score(one, "")}</td>
                  <td class="num">{@render score(all, "")}</td>
                  <td class="ctx">{@render context(all ?? one)}</td>
                  <td>{#if canRun}<button class="link" onclick={() => run([`cpu.${k}`])} disabled={running} aria-label={`Run ${CPU_NAMES[k]}`}>Run</button>{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <table class="data-table bench">
            <thead>
              <tr><th scope="col">Test</th><th scope="col" class="num">Result</th><th scope="col">Compared with</th><th scope="col"><span class="visually-hidden">Run</span></th></tr>
            </thead>
            <tbody>
              {#each g.group === "memory" ? MEMORY : CACHE.filter((id) => latest.has(id) || !bench.history.length) as id (id)}
                {@const l = latest.get(id)}
                {@const name = g.group === "memory" ? NAMES[id] : cacheName(id)}
                <tr>
                  <th scope="row">{name}</th>
                  <td class="num">{@render score(l, UNITS[id.split(".").pop() ?? ""] ?? "GB/s")}</td>
                  <td class="ctx">{@render context(l)}</td>
                  <td>{#if canRun}<button class="link" onclick={() => run([runTarget(id)])} disabled={running} aria-label={`Run ${g.title} ${name}`}>Run</button>{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </Section>
    {/if}
  {/each}
  <Section title="Drives" meta="Read speed of every drive; nothing on them is written or changed. Write speed is tested only on the Fathom stick.">
    <div class="group-run">
      {#if canRun}<button class="link" onclick={() => run(["drive"])} disabled={running}>Run drive tests</button>{/if}
    </div>
    {#each drives as [dev, label] (dev)}
      {@const tests = DRIVE_TESTS.filter(([k]) => k !== "write" || latest.has(`drive.${dev}.write`) || app.snapshot?.storage.find((d) => d.name === dev)?.boot_medium)}
      <h3 class="drive">
        {label}
        {#if canRun}<button class="link" onclick={() => run([`drive.${dev}`])} disabled={running} aria-label={`Run tests for ${label}`}>Run</button>{/if}
      </h3>
      <table class="data-table bench">
        <thead>
          <tr><th scope="col">Test</th><th scope="col" class="num">Result</th><th scope="col">Compared with</th><th scope="col"><span class="visually-hidden">Run</span></th></tr>
        </thead>
        <tbody>
          {#each tests as [k, name] (k)}
            {@const l = latest.get(`drive.${dev}.${k}`)}
            <tr>
              <th scope="row">{name}</th>
              <td class="num">{@render score(l, "MB/s")}</td>
              <td class="ctx">{@render context(l)}</td>
              <td>{#if canRun}<button class="link" onclick={() => run([`drive.${dev}.${k}`])} disabled={running} aria-label={`Run ${name} on ${label}`}>Run</button>{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="dim">No drives found.</p>
    {/each}
  </Section>

  <Section title="Graphics" meta="The graphics card's compute speed and video memory, measured through Vulkan.">
    <div class="group-run">
      {#if canRun}<button class="link" onclick={() => run(["gpu"])} disabled={running}>Run graphics tests</button>{/if}
    </div>
    {#each gpus as [slug, label] (slug)}
      <h3 class="drive">
        {label}
        {#if canRun}<button class="link" onclick={() => run([`gpu.${slug}`])} disabled={running} aria-label={`Run tests for ${label}`}>Run</button>{/if}
      </h3>
      <table class="data-table bench">
        <thead>
          <tr><th scope="col">Test</th><th scope="col" class="num">Result</th><th scope="col">Compared with</th><th scope="col"><span class="visually-hidden">Run</span></th></tr>
        </thead>
        <tbody>
          {#each GPU_TESTS as [k, name, unit] (k)}
            {@const l = latest.get(`gpu.${slug}.${k}`)}
            <tr>
              <th scope="row">{name}</th>
              <td class="num">{@render score(l, unit)}</td>
              <td class="ctx">{@render context(l)}</td>
              <td>{#if canRun}<button class="link" onclick={() => run([`gpu.${slug}.${k}`])} disabled={running} aria-label={`Run ${name} on ${label}`}>Run</button>{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="dim">Not measured yet. Run the graphics tests to measure this PC's graphics card.</p>
    {/each}
  </Section>

  <p class="dim small foot">
    Higher is better, except latency (lower is better). Memory, cache and processor scores are the best of three tries;
    drive and graphics tests run once, for longer. Every run is saved on the
    stick's FATHOM-DATA drive{app.mode === "easy" ? "; switch to Pro to rank it against other PCs" : ""}.
  </p>
{/if}

<style>
  .viewer-howto {
    margin-bottom: var(--space-5);
  }
  .viewer-howto p,
  .viewer-howto ol {
    margin: 0 0 var(--space-2);
  }
  .runbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-5);
    margin: var(--space-4) 0 var(--space-3);
    padding: var(--space-4) var(--space-5);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    max-width: 1100px;
  }
  .runbar p {
    margin: var(--space-2) 0 0;
  }
  .progress {
    flex: 1;
  }
  .now {
    display: flex;
    justify-content: space-between;
    gap: var(--space-4);
    margin-top: 0 !important;
  }
  .track {
    margin-top: var(--space-2);
    height: 8px;
    background: var(--surface-2);
    border-radius: 999px;
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.4s ease;
  }
  .primary,
  .secondary {
    padding: 9px 18px;
    border-radius: var(--radius-md);
    font-weight: 600;
    cursor: pointer;
    border: 1px solid var(--accent);
  }
  .primary {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .primary:disabled {
    opacity: 0.6;
  }
  .secondary {
    background: transparent;
    color: var(--text);
    border-color: var(--line);
  }
  .note {
    max-width: 1100px;
    margin: var(--space-2) 0;
    padding: var(--space-2) var(--space-4);
    border-left: 3px solid var(--line);
  }
  .note.watch {
    border-color: var(--warn);
  }
  .note.risk {
    border-color: var(--bad);
    font-weight: 600;
  }
  .seg {
    display: inline-flex;
    margin-top: var(--space-4);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .seg button {
    padding: 6px 16px;
    background: transparent;
    color: var(--text-2);
    border: 0;
    cursor: pointer;
    font-weight: 500;
  }
  .seg button[aria-checked="true"] {
    background: var(--surface-2);
    color: var(--text);
    font-weight: 600;
  }
  .group-run {
    margin: 0 0 var(--space-2);
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font-weight: 600;
    cursor: pointer;
  }
  .link:disabled {
    color: var(--text-2);
    cursor: default;
  }
  .bench th[scope="row"] {
    font-weight: 500;
    color: var(--text);
    font-size: inherit;
    width: 28%;
  }
  .val {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    font-size: var(--t-lg);
  }
  .unit {
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .ctx {
    width: 44%;
  }
  .ctx p {
    margin: 0 0 2px;
  }
  .bar {
    height: 6px;
    background: var(--surface-2);
    border-radius: 999px;
    overflow: hidden;
    margin: 6px 0 4px;
    max-width: 320px;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  /* Text stays in the body color for contrast; the marker carries the tone. */
  .verdict::before {
    content: "";
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--line);
    vertical-align: 1px;
  }
  .verdict.good::before {
    background: var(--good);
  }
  .verdict.watch {
    font-weight: 600;
  }
  .verdict.watch::before {
    background: var(--warn);
  }
  .small {
    font-size: var(--t-sm);
  }
  .dim {
    color: var(--text-2);
  }
  .bench td.num {
    white-space: nowrap;
  }
  h3.drive .link {
    font-size: var(--t-sm);
  }
  h3.drive {
    display: flex;
    gap: var(--space-4);
    align-items: baseline;
    margin: var(--space-5) 0 0;
    font-size: var(--t-lg);
    font-weight: 600;
  }
  .note ul {
    margin: var(--space-1) 0 0;
    padding-left: 1.2em;
  }
  .note p {
    margin: 0;
  }
  .foot {
    margin-top: var(--space-5);
    max-width: 80ch;
  }
</style>
