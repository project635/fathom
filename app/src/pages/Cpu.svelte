<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import type { FeatureGroup } from "../types/generated/FeatureGroup";
  import { app } from "../lib/state.svelte";
  import { cpuFields } from "../lib/fields";
  import { cacheSize } from "../lib/format";
  import FieldList from "../components/FieldList.svelte";
  import InsightNote from "../components/InsightNote.svelte";
  import { forPage } from "../lib/insights";

  let { s }: { s: Snapshot } = $props();

  const groups: { id: FeatureGroup; label: string; hint: string }[] = [
    { id: "simd", label: "Vector math", hint: "Speeds up media, games, compression and AI. AVX2 is the common baseline; AVX-512 is faster still where supported." },
    { id: "crypto", label: "Encryption", hint: "Hardware acceleration for disk encryption, HTTPS and random numbers." },
    { id: "virtualization", label: "Virtualization", hint: "Needed for virtual machines, WSL 2 and Windows security features. If it shows missing, it may be turned off in the BIOS." },
    { id: "security", label: "Security", hint: "Protections that make many attacks harder." },
    { id: "power", label: "Power and timing", hint: "Lets the system manage clocks precisely." },
  ];

  const kindName = (k: string) => (k === "data" ? "data" : k === "instruction" ? "instruction" : "");
</script>

<h1>Processor</h1>
<p class="sub">{s.cpu.brand ?? "Unknown processor"}</p>

{#each forPage(s, "cpu") as i (i.id)}<InsightNote insight={i} />{/each}

<FieldList fields={cpuFields(s)} />

<h2>Caches</h2>
{#if app.mode === "easy"}
  <p class="hint">Small, very fast memory on the processor. Larger caches help games and large workloads.</p>
{/if}
<table>
  <thead>
    <tr>
      <th scope="col">Cache</th>
      <th scope="col">Size each</th>
      <th scope="col">Count</th>
      {#if app.mode === "pro"}
        <th scope="col">Shared by</th>
        <th scope="col">Ways</th>
        <th scope="col">Line</th>
      {/if}
    </tr>
  </thead>
  <tbody>
    {#each s.cpu.caches as c}
      <tr>
        <td>L{c.level} {kindName(c.kind)}</td>
        <td>{cacheSize(c.size_kib)}</td>
        <td>{c.instances}</td>
        {#if app.mode === "pro"}
          <td>{c.shared_by} thread{c.shared_by === 1 ? "" : "s"}</td>
          <td>{c.ways ?? "—"}</td>
          <td>{c.line_bytes ? `${c.line_bytes} B` : "—"}</td>
        {/if}
      </tr>
    {:else}
      <tr><td colspan="6" class="missing">Cache layout not reported</td></tr>
    {/each}
  </tbody>
</table>

<h2>Instruction sets</h2>
<div class="feat">
  {#each groups as g}
    {@const list = s.cpu.features.filter((f) => f.group === g.id && (app.mode === "pro" || f.present))}
    {#if list.length}
      <section>
        <h3>{g.label}</h3>
        {#if app.mode === "easy"}<p class="hint">{g.hint}</p>{/if}
        <ul>
          {#each list as f (f.flag)}
            <li class:absent={!f.present} title={app.mode === "pro" ? `kernel flag: ${f.flag}` : undefined}>
              <span class="mark" aria-hidden="true">{f.present ? "✓" : "–"}</span>
              {f.name}
              <span class="visually-hidden">{f.present ? "supported" : "not supported"}</span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/each}
</div>

<style>
  h1 {
    font-family: var(--font-display);
    font-size: var(--t-2xl);
  }
  .sub {
    margin: var(--space-1) 0 var(--space-5);
    color: var(--text-2);
    font-size: var(--t-lg);
  }
  h2 {
    margin: var(--space-7) 0 var(--space-3);
    font-size: var(--t-xl);
    font-family: var(--font-display);
    font-weight: 500;
  }
  h3 {
    font-size: var(--t-md);
  }
  .hint {
    margin: var(--space-1) 0 var(--space-3);
    color: var(--text-2);
    font-size: var(--t-sm);
    max-width: 70ch;
  }
  table {
    border-collapse: collapse;
    min-width: min(640px, 100%);
  }
  th,
  td {
    text-align: left;
    padding: var(--space-2) var(--space-5) var(--space-2) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  th {
    color: var(--text-2);
    font-weight: 500;
    font-size: var(--t-sm);
  }
  .missing {
    color: var(--text-2);
    font-style: italic;
  }
  .feat {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: var(--space-5) var(--space-6);
  }
  ul {
    list-style: none;
    margin: var(--space-2) 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  li {
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: var(--t-sm);
    background: var(--surface);
  }
  .mark {
    color: var(--good);
    font-weight: 600;
    margin-right: 2px;
  }
  li.absent {
    background: none;
    color: var(--text-2);
    border-style: dashed;
  }
  li.absent .mark {
    color: var(--text-2);
  }
</style>
