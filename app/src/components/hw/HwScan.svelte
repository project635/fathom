<!-- Hivewright: scan the offline registry for provable leftovers (machine-wide
     and every user at once), choose what to clean, clean with backup. Safe
     items start selected; startup programs ask before they are removed.
     Expert findings (COM classes) appear in Pro mode only. -->
<script lang="ts">
  import { app } from "../../lib/state.svelte";
  import { hwScan, hwClean, errText, type OpenWindows } from "../../lib/tools";
  import type { ScanReport } from "../../types/generated/ScanReport";
  import type { Finding } from "../../types/generated/Finding";

  let { win }: { win: OpenWindows } = $props();

  let report = $state<ScanReport | null>(null);
  let scanning = $state(false);
  let cleaning = $state(false);
  let error = $state<string | null>(null);
  let done = $state<string | null>(null);
  let picked = $state<Record<string, boolean>>({});
  let confirmStartup = $state<Finding[] | null>(null);
  let open = $state<Record<string, boolean>>({});

  async function scan() {
    scanning = true;
    error = null;
    done = null;
    try {
      report = await hwScan(app.mode === "pro");
      picked = Object.fromEntries(report.findings.map((f) => [f.id, f.risk === "Safe"]));
    } catch (e) {
      error = errText(e);
    }
    scanning = false;
  }

  const chosen = $derived(report?.findings.filter((f) => picked[f.id]) ?? []);
  const groups = $derived(
    (report?.categories ?? [])
      .map((c) => ({ c, items: report!.findings.filter((f) => f.category === c.id) }))
      .filter((g) => g.items.length > 0),
  );

  function start() {
    const startup = chosen.filter((f) => f.startup);
    if (startup.length) confirmStartup = startup;
    else void clean();
  }

  async function clean() {
    confirmStartup = null;
    cleaning = true;
    error = null;
    try {
      const r = await hwClean($state.snapshot(chosen));
      const msg =
        `Cleaned ${r.cleaned.length} ${r.cleaned.length === 1 ? "item" : "items"}.` +
        (r.failed.length ? ` ${r.failed.length} could not be cleaned: ${r.failed.map((f) => f[1]).join("; ")}` : "") +
        (r.session ? " The registry files were backed up first; undo it from the Undo Center." : "");
      await scan(); // the list now shows what is left
      done = msg;
    } catch (e) {
      error = errText(e);
    }
    cleaning = false;
  }

  const who = (f: Finding) => f.user_name ?? "All users (machine)";
  const target = (f: Finding) =>
    f.fix === "DeleteKey"
      ? `Delete key ${f.loc.root}\\${f.loc.path}`
      : `Delete ${f.extra_values.length ? "values" : "value"} ${[f.value || "(Default)", ...f.extra_values].join(", ")} in ${f.loc.root}\\${f.loc.path}`;
</script>

<div class="bar">
  <button class="btn primary" onclick={scan} disabled={scanning || cleaning}>{report ? "Scan again" : "Scan the registry"}</button>
  {#if scanning}<span class="dim" role="status">Scanning every user's settings…</span>{/if}
  {#if app.mode !== "pro"}<span class="dim">COM classes (expert) are scanned in Pro mode.</span>{/if}
</div>

{#if error}<p class="notice bad" role="alert">{error}</p>{/if}
{#if done}<p class="notice good" role="status">{done}</p>{/if}

{#if report}
  <div class="score">
    <div class="grade" aria-label={`Grade ${report.grade}`}>{report.grade}</div>
    <div>
      <p class="verdict">{report.verdict}</p>
      <p class="dim">Score {report.score} of 100. {report.startup_items} programs start with Windows.</p>
    </div>
  </div>

  {#if report.findings.length}
    {#each groups as g (g.c.id)}
      <section>
        <h3>
          {g.c.name}
          <span class={`badge ${g.c.risk === "Safe" ? "good" : g.c.risk === "Review" ? "warn" : "bad"}`}>{g.c.risk}</span>
        </h3>
        <p class="dim">{g.c.description}</p>
        <ul>
          {#each g.items as f (f.id)}
            <li>
              <label>
                <input type="checkbox" bind:checked={picked[f.id]} disabled={!win.writable || cleaning} />
                <span>
                  <strong>{f.title}</strong>
                  <span class="who">{who(f)}</span>
                  <span class="reason">{f.reason}</span>
                </span>
              </label>
              <button class="link" onclick={() => (open[f.id] = !open[f.id])} aria-expanded={!!open[f.id]}>What changes</button>
              {#if open[f.id]}<p class="target">{target(f)}</p>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}

    <div class="bar sticky">
      <button class="btn primary" onclick={start} disabled={!win.writable || cleaning || chosen.length === 0}>
        {cleaning ? "Cleaning…" : `Clean ${chosen.length} selected`}
      </button>
      {#if !win.writable}<span class="dim">Read-only: allow changes in Drives to clean.</span>{/if}
    </div>
  {/if}

  {#if app.mode === "pro"}
    <h3>Registry files</h3>
    <table class="data-table small">
      <tbody>
        {#each report.hive_sizes as [name, bytes], i (i)}
          <tr><td>{name}</td><td class="num">{(bytes / 1024 / 1024).toFixed(1)} MB</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
{/if}

{#if confirmStartup}
  <div class="notice" role="dialog" aria-label="Remove startup items">
    <p><strong>Remove {confirmStartup.length} startup {confirmStartup.length === 1 ? "item" : "items"}?</strong> Windows tries to start these programs when someone signs in, but their files are gone:</p>
    <ul>
      {#each confirmStartup as f (f.id)}<li>{f.title} ({who(f)})</li>{/each}
    </ul>
    <div class="bar">
      <button class="btn primary" onclick={clean}>Remove and clean</button>
      <button class="btn" onclick={() => (confirmStartup = null)}>Cancel</button>
    </div>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin: var(--space-3) 0;
  }
  .sticky {
    position: sticky;
    bottom: 0;
    background: var(--bg);
    padding: var(--space-3) 0;
    border-top: 1px solid var(--line);
  }
  .dim {
    color: var(--text-2);
    margin: 0;
  }
  .score {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin: var(--space-4) 0;
  }
  .grade {
    font-family: var(--font-display);
    font-size: var(--t-hero);
    line-height: 1;
    color: var(--accent);
  }
  .verdict {
    font-size: var(--t-lg);
    margin: 0 0 var(--space-1);
  }
  section {
    margin: var(--space-5) 0;
    max-width: 1000px;
  }
  h3 {
    font-size: var(--t-lg);
    font-weight: 600;
    display: flex;
    gap: var(--space-2);
    align-items: center;
    margin: var(--space-4) 0 var(--space-1);
  }
  ul {
    list-style: none;
    padding: 0;
    margin: var(--space-2) 0;
  }
  li {
    padding: var(--space-2) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  label {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    cursor: pointer;
  }
  input[type="checkbox"] {
    margin-top: 4px;
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
  .who {
    margin-left: var(--space-2);
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .reason {
    display: block;
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    margin-left: 30px;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
    font-size: var(--t-sm);
  }
  .target {
    margin: var(--space-1) 0 0 30px;
    font-family: ui-monospace, monospace;
    font-size: var(--t-xs);
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  .small {
    max-width: 480px;
  }
</style>
