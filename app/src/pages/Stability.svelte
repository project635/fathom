<!-- Stability test: choose parts and length, start, watch temperatures, and
     get a verdict. fathomd runs it (fathom-bench --stress); the page polls. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { app } from "../lib/state.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";
  import StressChart from "../components/StressChart.svelte";
  import { libraryStability, stressLast, stressStart, stressStatus, stressStop } from "../lib/api";
  import type { StressPart } from "../types/generated/StressPart";
  import type { StressRun } from "../types/generated/StressRun";
  import type { StressStatus } from "../types/generated/StressStatus";

  const PARTS: { part: StressPart; name: string; blurb: string }[] = [
    { part: "cpu", name: "Processor", blurb: "Math on every core, each answer checked." },
    { part: "memory", name: "Memory and cache", blurb: "Writes and verifies patterns across most free memory." },
    { part: "gpu", name: "Graphics card", blurb: "Compute load whose results must match every round." },
    { part: "drives", name: "Drives", blurb: "Reads every drive end to end. Nothing is written." },
  ];
  const LENGTHS: { minutes: number; label: string }[] = [
    { minutes: 15, label: "15 minutes" },
    { minutes: 60, label: "1 hour" },
    { minutes: 240, label: "4 hours" },
    { minutes: 0, label: "Until I stop it" },
  ];

  let chosen = $state<Record<StressPart, boolean>>({ cpu: true, memory: true, gpu: true, drives: true });
  let minutes = $state(15);
  let status = $state<StressStatus | null>(null);
  let last = $state<StressRun | null>(null);
  let error = $state<string | null>(null);
  let armedStop = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;

  const running = $derived(status?.running ?? false);
  // Live run while running; afterwards the run just finished, else the last saved one.
  const run = $derived(status?.run ?? last);
  const onBattery = $derived(app.snapshot?.power?.ac_online === false);

  async function refresh() {
    try {
      status = await stressStatus();
      error = null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    if (status?.running) timer = setTimeout(refresh, 1000);
    else if (timer) {
      timer = null;
      last = await stressLast().catch(() => last);
    }
  }

  onMount(async () => {
    if (app.viewer) {
      // Fathom for Windows: show the run opened from Saved results, or the newest.
      try {
        last = app.stabilityId ? await libraryStability(app.stabilityId) : await stressLast();
      } catch (e) {
        error = e instanceof Error ? e.message : String(e);
      }
      return;
    }
    last = await stressLast().catch(() => null);
    await refresh();
  });
  onDestroy(() => timer && clearTimeout(timer));

  async function start() {
    const parts = PARTS.map((p) => p.part).filter((p) => chosen[p]);
    error = null;
    try {
      await stressStart(parts, minutes);
      timer = setTimeout(refresh, 300);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  function stop() {
    if (!armedStop) {
      armedStop = true;
      setTimeout(() => (armedStop = false), 4000);
      return;
    }
    armedStop = false;
    stressStop().catch((e) => (error = String(e)));
  }

  function fmtTime(s: number): string {
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = Math.floor(s % 60);
    if (h) return m ? `${h} h ${m} min` : `${h} h`;
    if (m) return sec ? `${m} min ${sec} s` : `${m} min`;
    return `${sec} s`;
  }
  const last1 = $derived(run?.samples.at(-1) ?? null);
  const pct = $derived(run?.planned_s ? Math.min(100, (run.elapsed_s / run.planned_s) * 100) : null);

  const VERDICT = {
    passed: { title: "Passed", tone: "good" },
    failed: { title: "Failed", tone: "bad" },
    overheated: { title: "Stopped: overheating", tone: "bad" },
    stopped: { title: "Stopped", tone: "neutral" },
    running: { title: "Running", tone: "neutral" },
  } as const;

  function summary(r: StressRun): string {
    const time = fmtTime(r.elapsed_s);
    switch (r.outcome) {
      case "passed":
        return `No errors in ${time}, and no part reached its temperature limit. This PC is stable under full load.`;
      case "failed":
        return `An error was found after ${time}. A PC that fails this test can crash, freeze or corrupt files under heavy work.`;
      case "overheated":
        return `A part reached its temperature limit after ${time}, so the test stopped to protect it. Check the cooling: fans spinning, heatsinks and filters free of dust, and the cooler seated firmly.`;
      case "stopped":
        return `You stopped the test after ${time}. No errors were found up to then.`;
      default:
        return "";
    }
  }
  const ADVICE: Record<StressPart, string> = {
    cpu: "If the processor or memory is overclocked (including XMP/EXPO), go back to standard settings and test again. If it still fails at standard settings, the processor, its power delivery or cooling is at fault.",
    memory: "Turn off XMP/EXPO and test again. If it still fails, run Memtest86+ from the boot menu to find the faulty module.",
    gpu: "Remove any graphics card overclock and test again. If it still fails, check its cooling and power cables.",
    drives: "Check the drive's health on the Storage page, and its cable or slot.",
  };
  const partName = (p: StressPart) => PARTS.find((x) => x.part === p)?.name ?? p;
</script>

<PageHead
  title="Stability test"
  sub="Loads the processor, memory, graphics card and drives together and checks every result. It stops at the first error, or if a part gets too hot."
/>

{#if onBattery && !running && !app.viewer}
  <p class="note watch" role="status">This PC is running on battery. Plug it in first: the test needs full power, and it drains a battery quickly.</p>
{/if}
{#if error}<p class="note bad" role="alert">{error}</p>{/if}
{#if status?.error}<p class="note bad" role="alert">{status.error}</p>{/if}

{#if app.viewer}
  <div class="notice viewer-howto" role="note">
    <p>
      <strong>The stability test runs from the Fathom stick.</strong> It needs full control of the processor, memory and
      graphics card, which Windows does not give.
      {run ? `Below: the saved test of ${run.machine.label}.` : "No stability test is saved yet."}
    </p>
    <ol>
      <li>Restart this PC from the Fathom stick.</li>
      <li>Open <strong>Stability test</strong>, choose the parts and length, and start it.</li>
      <li>Back in Windows, the result appears here.</li>
    </ol>
  </div>
{:else if !running}
  <section class="card setup" aria-labelledby="setup-title">
    <h2 id="setup-title" class="visually-hidden">Set up the test</h2>
    <fieldset>
      <legend>What to test</legend>
      <div class="parts">
        {#each PARTS as p (p.part)}
          <label class="part">
            <input type="checkbox" bind:checked={chosen[p.part]} />
            <span><strong>{p.name}</strong><br /><span class="dim small">{p.blurb}</span></span>
          </label>
        {/each}
      </div>
    </fieldset>
    <fieldset>
      <legend>How long</legend>
      <div class="seg" role="radiogroup" aria-label="Test length">
        {#each LENGTHS as l (l.minutes)}
          <button role="radio" aria-checked={minutes === l.minutes} onclick={() => (minutes = l.minutes)}>{l.label}</button>
        {/each}
      </div>
    </fieldset>
    <div class="go">
      <button class="primary" onclick={start} disabled={!Object.values(chosen).some(Boolean)}>Start stability test</button>
      <p class="dim small">The fans get loud and the PC gets warm; that is expected. Leave it alone while it runs.</p>
    </div>
  </section>
{/if}

{#if run}
  {#if running}
    <section class="card live" aria-live="polite">
      <div class="clock">
        <div>
          <p class="big">{fmtTime(run.elapsed_s)}</p>
          <p class="dim">
            {run.planned_s ? `of ${fmtTime(run.planned_s)}` : "Runs until you stop it"}{run.elapsed_s < 1 ? " · getting ready (reserving memory)" : ""}
          </p>
        </div>
        <button class="stop" class:armed={armedStop} onclick={stop}>{armedStop ? "Click again to stop" : "Stop"}</button>
      </div>
      {#if pct != null}
        <div class="track" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(pct)} aria-label="Test progress">
          <span style:width={`${pct}%`}></span>
        </div>
      {/if}
      <div class="tiles">
        <div><span class="dim small">Processor</span><strong>{last1?.cpu_temp_c != null ? `${last1.cpu_temp_c.toFixed(0)} °C` : "—"}</strong></div>
        <div><span class="dim small">Graphics card</span><strong>{last1?.gpu_temp_c != null ? `${last1.gpu_temp_c.toFixed(0)} °C` : "—"}</strong></div>
        <div><span class="dim small">Processor clock</span><strong>{last1?.cpu_mhz ? `${(last1.cpu_mhz / 1000).toFixed(2)} GHz` : "—"}</strong></div>
        <div><span class="dim small">Processor power</span><strong>{last1?.cpu_power_w != null ? `${last1.cpu_power_w.toFixed(0)} W` : "—"}</strong></div>
      </div>
    </section>
  {:else}
    {@const v = VERDICT[run.outcome]}
    <section class="card verdict {v.tone}" aria-labelledby="verdict-title">
      <p class="dim small">{status?.run ? "Result" : `Last result · ${new Date(run.started_at).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" })}`}</p>
      <h2 id="verdict-title">{v.title}</h2>
      <p>{summary(run)}</p>
      {#each run.errors as e, i (i)}
        <div class="err">
          <p><strong>{partName(e.part)}, after {fmtTime(e.at_s)}:</strong> {e.message}</p>
          <p class="small">{ADVICE[e.part]}</p>
        </div>
      {/each}
      {#each run.warnings as w, i (i)}<p class="small dim">{w}</p>{/each}
    </section>
  {/if}

  <Section title="Temperatures" meta={running ? "Live, updated every second." : "During the test."}>
    {#if !run.samples.some((x) => x.cpu_temp_c != null || x.gpu_temp_c != null)}
      <p class="dim">This PC reported no processor or graphics temperature, so there is nothing to draw and no heat limit could apply.</p>
    {/if}
    <StressChart samples={run.samples} span={running ? (run.planned_s ?? Math.max(run.elapsed_s, 300)) : Math.max(run.elapsed_s, 60)} cpuLimit={run.cpu_limit_c} gpuLimit={run.gpu_limit_c} />
    <p class="small">
      Highest: processor {run.max_cpu_temp_c != null ? `${run.max_cpu_temp_c.toFixed(0)} °C` : "not reported"}, graphics card
      {run.max_gpu_temp_c != null ? `${run.max_gpu_temp_c.toFixed(0)} °C` : "not reported"}.{run.throttled ? " The processor slowed itself down from heat at times." : ""}
    </p>
  </Section>

  <Section title="Parts" meta="What each part did.">
    <table class="data-table">
      <thead>
        <tr><th scope="col">Part</th><th scope="col">Status</th><th scope="col">Work checked</th>{#if app.mode === "pro"}<th scope="col">Load</th>{/if}</tr>
      </thead>
      <tbody>
        {#each run.parts as p (p.part)}
          {@const failed = run.errors.some((e) => e.part === p.part)}
          <tr>
            <th scope="row">{partName(p.part)}</th>
            <td>
              {#if !p.active}<span class="dim">{p.note}</span>
              {:else if failed}<strong class="bad-text">Error found</strong>
              {:else if running}Running
              {:else}No errors{/if}
            </td>
            <td>{p.active ? p.detail : ""}</td>
            {#if app.mode === "pro"}<td class="dim small">{p.active ? p.note : ""}</td>{/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </Section>
{:else if !running}
  <p class="dim">No stability test has been run from this stick yet.</p>
{/if}

<style>
  .viewer-howto {
    margin-bottom: var(--space-5);
  }
  .viewer-howto p,
  .viewer-howto ol {
    margin: 0 0 var(--space-2);
  }
  .card {
    max-width: 1100px;
    margin: var(--space-4) 0;
    padding: var(--space-4) var(--space-5);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
  }
  fieldset {
    border: 0;
    margin: 0 0 var(--space-4);
    padding: 0;
  }
  legend {
    font-weight: 600;
    margin-bottom: var(--space-2);
  }
  .parts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: var(--space-3);
  }
  .part {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    padding: var(--space-3);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .part input {
    margin-top: 4px;
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .seg button {
    padding: 7px 16px;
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
  .go p {
    margin: var(--space-2) 0 0;
  }
  .primary,
  .stop {
    padding: 9px 18px;
    border-radius: var(--radius-md);
    font-weight: 600;
    cursor: pointer;
  }
  .primary {
    background: var(--accent);
    color: var(--accent-ink);
    border: 1px solid var(--accent);
  }
  .primary:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .stop {
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line);
  }
  .stop.armed {
    background: var(--bad);
    border-color: var(--bad);
    color: #fff;
  }
  .clock {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .clock p {
    margin: 0;
  }
  .big {
    font-family: var(--font-display);
    font-size: var(--t-hero);
    font-variant-numeric: tabular-nums;
    line-height: 1.1;
  }
  .track {
    margin: var(--space-3) 0;
    height: 8px;
    background: var(--surface-2);
    border-radius: 999px;
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.8s linear;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: var(--space-3);
  }
  .tiles div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .tiles strong {
    font-size: var(--t-xl);
    font-variant-numeric: tabular-nums;
  }
  .verdict {
    border-left: 4px solid var(--line);
  }
  .verdict.good {
    border-left-color: var(--good);
  }
  .verdict.bad {
    border-left-color: var(--bad);
  }
  .verdict h2 {
    font-family: var(--font-display);
    font-size: var(--t-2xl);
    font-weight: 500;
    margin: var(--space-1) 0 var(--space-2);
  }
  .verdict p {
    margin: var(--space-1) 0;
    max-width: 80ch;
  }
  .err {
    margin-top: var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: var(--surface-2);
    border-radius: var(--radius-sm);
  }
  .bad-text {
    color: var(--bad);
  }
  td {
    white-space: nowrap;
  }
  td:last-child {
    white-space: normal;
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
  .note.bad {
    border-color: var(--bad);
    font-weight: 600;
  }
  .small {
    font-size: var(--t-sm);
  }
  .dim {
    color: var(--text-2);
  }
</style>
