<!-- Pro: rank every PC saved on the stick for one test, AIDA64-style.
     Each PC appears once (its newest run) unless "every run" is ticked. -->
<script lang="ts">
  import { bench, fmtScore, shortDate } from "../lib/bench.svelte";
  import type { BenchRun } from "../types/generated/BenchRun";

  let { thisKey }: { thisKey: string | null } = $props();

  // Every test id seen in the history, in a stable, readable order.
  const ORDER = ["memory", "cache", "cpu", "drive", "gpu"];
  const tests = $derived.by(() => {
    const seen = new Map<string, { name: string; group: string; unit: string }>();
    for (const run of bench.history) for (const r of run.results) if (!seen.has(r.id)) seen.set(r.id, { name: r.name, group: r.group, unit: r.unit });
    return [...seen.entries()].sort(([, a], [, b]) => ORDER.indexOf(a.group) - ORDER.indexOf(b.group));
  });
  const GROUP_NAMES: Record<string, string> = { memory: "Memory", cache: "Cache", cpu: "Processor", drive: "Drives", gpu: "Graphics" };

  let chosen = $state("memory.read");
  let everyRun = $state(false);

  const rows = $derived.by(() => {
    const out: { run: BenchRun; value: number; hib: boolean; unit: string }[] = [];
    const seenPc = new Set<string>();
    for (const run of bench.history) {
      const r = run.results.find((x) => x.id === chosen);
      if (!r) continue;
      if (!everyRun && seenPc.has(run.machine.key)) continue; // history is newest first
      seenPc.add(run.machine.key);
      out.push({ run, value: r.value, hib: r.higher_is_better, unit: r.unit });
    }
    return out.sort((a, b) => (a.hib ? b.value - a.value : a.value - b.value));
  });
  const best = $derived(rows.length ? rows[0].value : 1); // rows are sorted best first
  // Bars: share of the best score (for latency, best / value so shorter = slower).
  const share = (v: number, hib: boolean) => (hib ? v / best : best / v);
</script>

<div class="controls">
  <label>
    Test
    <select bind:value={chosen}>
      {#each Object.keys(GROUP_NAMES) as g (g)}
        {@const list = tests.filter(([, t]) => t.group === g)}
        {#if list.length}
          <optgroup label={GROUP_NAMES[g]}>
            {#each list as [id, t] (id)}<option value={id}>{t.name}</option>{/each}
          </optgroup>
        {/if}
      {/each}
    </select>
  </label>
  <label class="check"><input type="checkbox" bind:checked={everyRun} /> Show every run, not only the newest per PC</label>
</div>

{#if !rows.length}
  <p class="empty-state">No saved runs have this test yet. Run the benchmarks on this PC, then on others with the same stick, to compare them here.</p>
{:else}
  <table class="data-table rank">
    <thead>
      <tr>
        <th scope="col" class="num">#</th>
        <th scope="col">PC</th>
        <th scope="col">Processor and memory</th>
        <th scope="col" class="num">{rows[0].unit}</th>
        <th scope="col"><span class="visually-hidden">Compared with the best</span></th>
        <th scope="col">Date</th>
      </tr>
    </thead>
    <tbody>
      {#each rows as row, i (row.run.started_at + row.run.machine.key)}
        {@const mine = row.run.machine.key === thisKey}
        <tr class:mine>
          <td class="num dim">{i + 1}</td>
          <td>
            {row.run.machine.label}
            {#if mine}<span class="tag">This PC</span>{/if}
          </td>
          <td class="dim small">
            {row.run.machine.cpu ?? "Unknown processor"}<br />{row.run.machine.memory ?? ""}
          </td>
          <td class="num val">{fmtScore(row.value)}</td>
          <td class="barcell"><div class="bar"><span style:width={`${share(row.value, row.hib) * 100}%`}></span></div></td>
          <td class="dim small">{shortDate(row.run.started_at)}{row.run.conditions.throttled ? " · throttled" : ""}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  <p class="dim small">{rows[0].hib ? "Higher is better." : "Lower is better."} Bars show each score against the best one in the list.</p>
{/if}

<style>
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-5);
    margin: var(--space-5) 0 var(--space-4);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    color: var(--text);
  }
  select {
    min-width: 320px;
    padding: 7px 10px;
    font: inherit;
    font-size: var(--t-md);
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }
  .rank tr.mine td {
    font-weight: 600;
  }
  .rank tr.mine td:first-child {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .tag {
    margin-left: 8px;
    padding: 1px 8px;
    font-size: var(--t-xs);
    font-weight: 600;
    border: 1px solid var(--accent);
    border-radius: 999px;
  }
  .val {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .barcell {
    width: 22%;
  }
  .bar {
    height: 8px;
    margin-top: 7px;
    background: var(--surface-2);
    border-radius: 999px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .small {
    font-size: var(--t-sm);
  }
  .dim {
    color: var(--text-2);
  }
</style>
