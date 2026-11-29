<!-- Reports: the one-click full checkup (Quick or Thorough), "save a report
     now", and the list of saved reports, each opened inside Fathom.
     fathomd runs the checkup, so it continues while other pages are open. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { app } from "../lib/state.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";
  import { benchStatus, checkupStart, checkupStatus, checkupStop, reportHtml, reportList, reportSave, stressStatus } from "../lib/api";
  import type { CheckupStatus } from "../types/generated/CheckupStatus";
  import type { ReportSummary } from "../types/generated/ReportSummary";
  import type { Verdict } from "../types/generated/Verdict";

  let kind = $state<"quick" | "thorough">("quick");
  let serials = $state(false);
  let status = $state<CheckupStatus | null>(null);
  let reports = $state<ReportSummary[]>([]);
  let detail = $state<string | null>(null); // what the current step is doing
  let error = $state<string | null>(null);
  let saving = $state(false);
  let armedStop = $state(false);
  let viewing = $state<{ name: string; html: string } | null>(null);
  let timer: ReturnType<typeof setTimeout> | null = null;

  const running = $derived(status?.running ?? false);
  const onBattery = $derived(app.snapshot?.power?.ac_online === false);

  const STEPS = [
    { step: "benchmarks", label: "Benchmarks", note: "about 2 minutes" },
    { step: "stability", label: "Stability test", note: "" },
    { step: "report", label: "Save the report", note: "" },
  ] as const;
  const ORDER = ["benchmarks", "stability", "report", "done"];
  function stepState(step: string): "done" | "now" | "todo" {
    const at = ORDER.indexOf(status?.step ?? "benchmarks");
    const i = ORDER.indexOf(step);
    if (i < at) return "done";
    return i === at && running ? "now" : "todo";
  }

  async function refresh() {
    try {
      status = await checkupStatus();
      error = null;
      // Live detail of the step in progress.
      if (status.running && status.step === "benchmarks") {
        const b = await benchStatus().catch(() => null);
        detail = b?.running ? `${b.current ?? "Starting"} (${b.done} of ${b.total})` : null;
      } else if (status.running && status.step === "stability") {
        const s = await stressStatus().catch(() => null);
        const r = s?.run;
        const t = r?.samples.at(-1)?.cpu_temp_c;
        detail = r ? `${fmtTime(r.elapsed_s)}${r.planned_s ? ` of ${fmtTime(r.planned_s)}` : ""}${t != null ? ` · processor ${t.toFixed(0)} °C` : ""}` : null;
      } else detail = null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    if (status?.running) timer = setTimeout(refresh, 1000);
    else {
      timer = null;
      reports = await reportList().catch(() => reports);
    }
  }

  onMount(async () => {
    reports = await reportList().catch(() => []);
    await refresh();
  });
  onDestroy(() => timer && clearTimeout(timer));

  async function start() {
    error = null;
    try {
      await checkupStart(kind, serials);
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
    checkupStop().then(() => setTimeout(refresh, 500)).catch((e) => (error = String(e)));
  }

  async function saveNow() {
    saving = true;
    error = null;
    try {
      const r = await reportSave(serials);
      reports = [r, ...reports.filter((x) => x.name !== r.name)];
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    saving = false;
  }

  async function open(name: string) {
    try {
      viewing = { name, html: await reportHtml(name) };
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  function fmtTime(s: number): string {
    const m = Math.floor(s / 60);
    const sec = Math.floor(s % 60);
    return m ? (sec ? `${m} min ${sec} s` : `${m} min`) : `${sec} s`;
  }
  const fmtDate = (iso: string) => new Date(iso).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" });
  const VERDICT: Record<Verdict, string> = { healthy: "Healthy", needs_attention: "Needs attention", problems_found: "Problems found" };
</script>

{#if viewing}
  <!-- Report viewer: the saved HTML, isolated in a frame without scripts. -->
  <div class="viewer">
    <div class="viewer-bar">
      <p><strong>Report</strong> <span class="dim small">{viewing.name}</span></p>
      <p class="dim small">The PDF and JSON copies are next to it in the Fathom\reports folder on the stick.</p>
      <button class="secondary" onclick={() => (viewing = null)}>Close</button>
    </div>
    <iframe title="Report" srcdoc={viewing.html} sandbox=""></iframe>
  </div>
{:else}
  <PageHead
    title="Reports"
    sub="A full checkup tests this PC and saves a report you can open on any computer. Each report is saved as HTML, PDF and JSON in the Fathom\reports folder on the stick."
  />

  {#if onBattery && !running}
    <p class="note watch" role="status">This PC is running on battery. Plug it in first: the checkup puts the PC under full load.</p>
  {/if}
  {#if error}<p class="note bad" role="alert">{error}</p>{/if}
  {#if status?.error}<p class="note bad" role="alert">The checkup stopped: {status.error}</p>{/if}

  <section class="card" aria-labelledby="checkup-title">
    <h2 id="checkup-title">Full checkup</h2>
    {#if running && status}
      <ol class="steps">
        {#each STEPS as s (s.step)}
          {@const st = stepState(s.step)}
          <li class={st}>
            <span class="mark" aria-hidden="true">{st === "done" ? "✓" : ""}</span>
            <span>
              <strong>{s.label}</strong>
              {#if s.step === "stability"}<span class="dim small">{status.kind === "thorough" ? "15 minutes" : "3 minutes"}</span>
              {:else if s.note}<span class="dim small">{s.note}</span>{/if}
              {#if st === "now" && detail}<br /><span class="small">{detail}</span>{/if}
            </span>
          </li>
        {/each}
      </ol>
      <div class="row">
        <p class="dim small">Leave the PC alone until it finishes. You can look at other pages meanwhile.</p>
        <button class="secondary" class:armed={armedStop} onclick={stop}>{armedStop ? "Click again to stop" : "Stop"}</button>
      </div>
    {:else}
      {#if status?.step === "done" && status.report}
        <div class="finished">
          <p><strong>Checkup finished.</strong> Result: {VERDICT[status.report.verdict]}.</p>
          <button class="primary" onclick={() => open(status!.report!.name)}>Open the report</button>
        </div>
      {:else if status?.cancelled}
        <p class="dim">The last checkup was stopped before it finished, so no report was saved.</p>
      {/if}
      <div class="choices" role="radiogroup" aria-label="Checkup length">
        <button role="radio" aria-checked={kind === "quick"} class="choice" onclick={() => (kind = "quick")}>
          <strong>Quick</strong><span class="dim small">About 5 minutes. Benchmarks and a 3-minute stability test.</span>
        </button>
        <button role="radio" aria-checked={kind === "thorough"} class="choice" onclick={() => (kind = "thorough")}>
          <strong>Thorough</strong><span class="dim small">About 20 minutes. Benchmarks and a 15-minute stability test.</span>
        </button>
      </div>
      <label class="check">
        <input type="checkbox" bind:checked={serials} />
        <span>Include serial numbers <span class="dim small">(for warranty or inventory records; leave off to share the report safely)</span></span>
      </label>
      <div class="row">
        <button class="primary" onclick={start}>Start {kind} checkup</button>
        <button class="secondary" onclick={saveNow} disabled={saving}>{saving ? "Saving…" : "Save a report now, without tests"}</button>
      </div>
    {/if}
  </section>

  <Section title="Saved reports" meta="Newest first. Open one here, or plug the stick into another computer to share it.">
    {#if reports.length}
      <table class="data-table">
        <thead>
          <tr><th scope="col">Made</th><th scope="col">PC</th><th scope="col">Result</th><th scope="col">Kind</th><th scope="col"><span class="visually-hidden">Open</span></th></tr>
        </thead>
        <tbody>
          {#each reports as r (r.name)}
            <tr>
              <td>{fmtDate(r.generated_at)}</td>
              <td>{r.pc_label || "This PC"}{#if r.serials_included}<span class="dim small"> · with serial numbers</span>{/if}</td>
              <td><span class="verdict {r.verdict}">{VERDICT[r.verdict]}</span></td>
              <td>{r.checkup ? `${r.checkup[0].toUpperCase()}${r.checkup.slice(1)} checkup` : "Saved without tests"}{r.has_pdf ? "" : " (no PDF)"}</td>
              <td><button class="link" onclick={() => open(r.name)} aria-label={`Open the report from ${fmtDate(r.generated_at)}`}>Open</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="dim">No reports yet. Run a full checkup, or save a report now.</p>
    {/if}
  </Section>
{/if}

<style>
  .card {
    max-width: 1100px;
    margin: var(--space-4) 0;
    padding: var(--space-4) var(--space-5);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
    margin: 0 0 var(--space-3);
  }
  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }
  .choice {
    display: flex;
    flex-direction: column;
    gap: 4px;
    text-align: left;
    padding: var(--space-3) var(--space-4);
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    cursor: pointer;
    font: inherit;
  }
  .choice[aria-checked="true"] {
    border: 2px solid var(--accent);
    background: var(--surface-2);
  }
  .check {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    margin: var(--space-2) 0 var(--space-3);
  }
  .check input {
    width: 18px;
    height: 18px;
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
    justify-content: space-between;
  }
  .row p {
    margin: 0;
  }
  .primary,
  .secondary {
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
  .secondary {
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line);
  }
  .secondary:disabled {
    opacity: 0.6;
    cursor: progress;
  }
  .secondary.armed {
    background: var(--bad);
    border-color: var(--bad);
    color: #fff;
  }
  .steps {
    list-style: none;
    padding: 0;
    margin: 0 0 var(--space-4);
  }
  .steps li {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    padding: var(--space-2) 0;
  }
  .steps li.todo {
    color: var(--text-2);
  }
  .mark {
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 2px solid var(--line);
    display: grid;
    place-items: center;
    font-size: 13px;
    font-weight: 700;
  }
  li.done .mark {
    background: var(--good);
    border-color: var(--good);
    color: var(--bg);
  }
  li.now .mark {
    border-color: var(--accent);
    border-top-color: transparent;
    animation: spin 1s linear infinite;
  }
  @media (prefers-reduced-motion: reduce) {
    li.now .mark {
      animation: none;
      border-top-color: var(--accent);
    }
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .finished {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    align-items: center;
    margin-bottom: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-left: 4px solid var(--good);
    background: var(--surface-2);
  }
  .finished p {
    margin: 0;
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font-weight: 600;
    cursor: pointer;
  }
  .verdict::before {
    content: "";
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 6px;
    border-radius: 50%;
    vertical-align: 1px;
    background: var(--line);
  }
  .verdict.healthy::before {
    background: var(--good);
  }
  .verdict.needs_attention::before {
    background: var(--warn);
  }
  .verdict.problems_found::before {
    background: var(--bad);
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
  .viewer {
    display: flex;
    flex-direction: column;
    height: calc(100vh - var(--topbar-h) - var(--strip-h) - 2 * var(--space-5));
  }
  .viewer-bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    align-items: center;
    justify-content: space-between;
    margin-bottom: var(--space-3);
  }
  .viewer-bar p {
    margin: 0;
  }
  iframe {
    flex: 1;
    width: 100%;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: #fff;
  }
  .small {
    font-size: var(--t-sm);
  }
  .dim {
    color: var(--text-2);
  }
</style>
