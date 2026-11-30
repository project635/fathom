<!-- Saved results (Fathom for Windows): everything the stick recorded, on the
     stick and on this PC, in one list. "Move to this PC" copies results to
     the PC folder, checks every file byte for byte, and only then deletes
     them from the stick. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../lib/state.svelte";
  import PageHead from "../components/PageHead.svelte";
  import {
    choosePcFolder,
    libraryList,
    libraryMove,
    libraryReportHtml,
    openPcFolder,
    type Library,
  } from "../lib/api";
  import type { Item } from "../types/generated/Item";
  import type { ItemKind } from "../types/generated/ItemKind";
  import type { MoveReport } from "../types/generated/MoveReport";

  let lib = $state<Library | null>(null);
  let error = $state<string | null>(null);
  let filter = $state<ItemKind | "all">("all");
  let picked = $state<Set<string>>(new Set());
  let moving = $state(false);
  let result = $state<MoveReport | null>(null);
  let viewing = $state<{ item: Item; html: string } | null>(null);

  async function load() {
    try {
      lib = await libraryList();
      error = null;
      // Forget selections that are no longer on the stick.
      picked = new Set([...picked].filter((id) => lib!.items.some((i) => i.id === id)));
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
  onMount(load);

  const KINDS: { kind: ItemKind | "all"; label: string }[] = [
    { kind: "all", label: "All" },
    { kind: "report", label: "Reports" },
    { kind: "benchmark", label: "Benchmarks" },
    { kind: "stability", label: "Stability tests" },
    { kind: "snapshot", label: "Hardware records" },
  ];
  const KIND_NAME: Record<ItemKind, string> = {
    report: "Report",
    benchmark: "Benchmark run",
    stability: "Stability test",
    snapshot: "Hardware record",
  };

  const items = $derived((lib?.items ?? []).filter((i) => filter === "all" || i.kind === filter));
  const onStick = $derived((lib?.items ?? []).filter((i) => i.place === "stick"));
  const stickBytes = $derived(onStick.reduce((n, i) => n + i.bytes, 0));
  const space = $derived(lib?.stick?.space ?? null);
  const usedPct = $derived(space && space.total ? Math.round(((space.total - space.free) / space.total) * 100) : 0);
  // Below 10% free the stick may not fit the next report or stability run.
  const low = $derived(space != null && space.free < space.total * 0.1);

  async function move(ids: string[]) {
    if (!ids.length || moving) return;
    moving = true;
    result = null;
    error = null;
    try {
      result = await libraryMove(ids);
      picked = new Set();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    moving = false;
    await load();
  }

  async function changeFolder() {
    try {
      if (await choosePcFolder()) await load();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  function toggle(id: string) {
    const next = new Set(picked);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    picked = next;
  }

  async function open(item: Item) {
    error = null;
    try {
      if (item.kind === "report") viewing = { item, html: await libraryReportHtml(item.id) };
      else if (item.kind === "snapshot") await app.openRecord(item);
      else if (item.kind === "stability") {
        app.stabilityId = item.id;
        app.go("stability");
      } else {
        app.focusKey = item.pc_key;
        app.go("benchmarks");
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  /** File sizes the way Windows Explorer shows them. */
  function size(n: number): string {
    if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toFixed(1)} GB`;
    if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(n / 1024))} KB`;
  }
  const fmtDate = (iso: string) =>
    iso ? new Date(iso).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" }) : "Unknown date";
  const openLabel: Record<ItemKind, string> = { report: "Open", benchmark: "Show", stability: "Show", snapshot: "Show" };
</script>

{#if viewing}
  <!-- Report viewer: the saved HTML, isolated in a frame without scripts. -->
  <div class="viewer">
    <div class="viewer-bar">
      <p><strong>Report</strong> <span class="dim small">{viewing.item.pc}, {fmtDate(viewing.item.date)}</span></p>
      <p class="dim small">
        {viewing.item.place === "stick" ? "On the stick" : "On this PC"}, with its PDF and JSON copies in the reports folder.
      </p>
      <button class="secondary" onclick={() => (viewing = null)}>Close</button>
    </div>
    <iframe title="Report" srcdoc={viewing.html} sandbox=""></iframe>
  </div>
{:else}
  <PageHead
    title="Saved results"
    sub="Reports, benchmark runs, stability tests and hardware records from the Fathom stick, whether they are still on the stick or already moved to this PC."
  />

  {#if error}<p class="note bad" role="alert">{error}</p>{/if}

  <section class="card stick" class:low aria-labelledby="stick-title">
    {#if lib?.stick}
      <div class="stick-head">
        <div>
          <h2 id="stick-title">Fathom stick <span class="dim">({lib.stick.drive})</span></h2>
          {#if space}
            <p class="space">
              <strong>{size(space.free)} free</strong> of {size(space.total)}
              {#if low}<span class="warn-text"> · Nearly full. Move results to this PC to make room.</span>{/if}
            </p>
            <div class="track" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow={usedPct} aria-label="Stick space used">
              <span style:width={`${usedPct}%`}></span>
            </div>
          {/if}
        </div>
        <div class="stick-action">
          <button class="primary" onclick={() => move(onStick.map((i) => i.id))} disabled={!onStick.length || moving}>
            {moving ? "Moving…" : "Move all to this PC"}
          </button>
          <p class="dim small">
            {onStick.length
              ? `${onStick.length} result${onStick.length === 1 ? "" : "s"}, ${size(stickBytes)}. Each file is checked before it is deleted from the stick.`
              : "Nothing left to move."}
          </p>
        </div>
      </div>
    {:else}
      <h2 id="stick-title">Fathom stick not found</h2>
      <p class="dim">
        Plug in the Fathom stick to see its newest results and free up its space. Results already moved to this PC are
        listed below.
      </p>
      <button class="secondary" onclick={load}>Check again</button>
    {/if}
  </section>

  {#if result}
    <div class="note" class:good={!result.failed.length} class:bad={result.failed.length > 0} role="status">
      {#if result.moved}
        <p>
          Moved {result.moved} result{result.moved === 1 ? "" : "s"} ({size(result.bytes)}) to this PC. Every file was checked
          before it was deleted from the stick.{result.space ? ` The stick now has ${size(result.space.free)} free.` : ""}
        </p>
      {/if}
      {#if result.failed.length}
        <p><strong>{result.failed.length} could not be moved and {result.failed.length === 1 ? "is" : "are"} still on the stick:</strong></p>
        <ul>
          {#each result.failed as f (f.id)}<li>{f.reason}</li>{/each}
        </ul>
      {/if}
    </div>
  {/if}

  <div class="folder">
    <p>
      <span class="dim">Saved on this PC in</span> <span class="path">{lib?.pc_folder ?? "…"}</span>
    </p>
    <button class="secondary" onclick={changeFolder}>Change folder</button>
    <button class="secondary" onclick={() => openPcFolder().catch((e) => (error = String(e)))}>Open folder</button>
  </div>

  <div class="filters" role="tablist" aria-label="Show">
    {#each KINDS as k (k.kind)}
      <button role="tab" aria-selected={filter === k.kind} onclick={() => (filter = k.kind)}>{k.label}</button>
    {/each}
  </div>

  {#if picked.size}
    <div class="selection" role="status">
      <span>{picked.size} selected</span>
      <button class="primary" onclick={() => move([...picked])} disabled={moving}>
        {moving ? "Moving…" : "Move selected to this PC"}
      </button>
      <button class="secondary" onclick={() => (picked = new Set())}>Clear</button>
    </div>
  {/if}

  {#if !lib}
    <p class="dim">Looking for results…</p>
  {:else if items.length}
    <table class="data-table">
      <thead>
        <tr>
          {#if onStick.length}<th scope="col"><span class="visually-hidden">Select</span></th>{/if}
          <th scope="col">What</th>
          <th scope="col">PC</th>
          <th scope="col">Date</th>
          <th scope="col">Result</th>
          <th scope="col" class="num">Size</th>
          <th scope="col">Where</th>
          <th scope="col"><span class="visually-hidden">Open</span></th>
        </tr>
      </thead>
      <tbody>
        {#each items as i (i.id)}
          <tr class:selected={picked.has(i.id)}>
            {#if onStick.length}<td>
              {#if i.place === "stick"}
                <input
                  type="checkbox"
                  checked={picked.has(i.id)}
                  onchange={() => toggle(i.id)}
                  aria-label={`Select ${KIND_NAME[i.kind]} of ${i.pc}, ${fmtDate(i.date)}`}
                />
              {/if}
            </td>{/if}
            <td>{KIND_NAME[i.kind]}</td>
            <td>{i.pc || "Unknown PC"}</td>
            <td class="nowrap">{fmtDate(i.date)}</td>
            <td>{i.readable ? i.summary : "Could not be read"}</td>
            <td class="num nowrap">{size(i.bytes)}</td>
            <td><span class="place {i.place}">{i.place === "stick" ? "On stick" : "On this PC"}</span></td>
            <td>
              {#if i.readable}
                <button class="link" onclick={() => open(i)} aria-label={`${openLabel[i.kind]} ${KIND_NAME[i.kind]} of ${i.pc}`}>{openLabel[i.kind]}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else}
    <p class="dim">
      {filter === "all"
        ? "No saved results yet. Start a PC from the Fathom stick: it saves a hardware record each time, and every benchmark, stability test and report."
        : "None of this kind yet."}
    </p>
  {/if}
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
  .card.low {
    border-left: 4px solid var(--warn);
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
    margin: 0 0 var(--space-2);
  }
  .stick-head {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-5);
    justify-content: space-between;
    align-items: flex-start;
  }
  .stick-head > div:first-child {
    flex: 1 1 340px;
  }
  .stick-action {
    flex: 0 1 340px;
  }
  .stick-action p {
    margin: var(--space-2) 0 0;
  }
  .space {
    margin: 0 0 var(--space-2);
  }
  .warn-text {
    color: var(--warn);
    font-weight: 600;
  }
  .track {
    height: 10px;
    background: var(--surface-2);
    border-radius: 5px;
    overflow: hidden;
    max-width: 480px;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .low .track span {
    background: var(--warn);
  }
  .folder {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    max-width: 1100px;
    margin: var(--space-4) 0;
  }
  .folder p {
    margin: 0;
    flex: 1 1 auto;
    min-width: 0;
  }
  .path {
    font-weight: 600;
    word-break: break-all;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: var(--space-4) 0 var(--space-3);
  }
  .filters button {
    padding: 6px 14px;
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: 999px;
    font: inherit;
    cursor: pointer;
  }
  .filters button[aria-selected="true"] {
    background: var(--surface-2);
    border-color: var(--accent);
    font-weight: 600;
  }
  .selection {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    max-width: 1100px;
    padding: var(--space-2) var(--space-4);
    margin-bottom: var(--space-3);
    background: var(--surface-2);
    border-radius: var(--radius-md);
  }
  .selection span {
    flex: 1;
    font-weight: 600;
  }
  .data-table {
    max-width: 1100px;
  }
  tr.selected td {
    background: var(--surface-2);
  }
  td input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
  .nowrap {
    white-space: nowrap;
  }
  .place {
    display: inline-block;
    padding: 1px 8px;
    border-radius: 999px;
    font-size: var(--t-sm);
    font-weight: 600;
    border: 1px solid var(--line);
    white-space: nowrap;
  }
  .place.stick {
    border-color: var(--accent);
  }
  .primary,
  .secondary {
    padding: 9px 18px;
    border-radius: var(--radius-md);
    font-weight: 600;
    cursor: pointer;
    font: inherit;
    font-weight: 600;
  }
  .primary {
    background: var(--accent);
    color: var(--accent-ink);
    border: 1px solid var(--accent);
  }
  .primary:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .secondary {
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line);
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .note {
    max-width: 1100px;
    margin: var(--space-3) 0;
    padding: var(--space-2) var(--space-4);
    border-left: 3px solid var(--line);
  }
  .note p {
    margin: var(--space-1, 4px) 0;
  }
  .note.good {
    border-color: var(--good);
  }
  .note.bad {
    border-color: var(--bad);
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
