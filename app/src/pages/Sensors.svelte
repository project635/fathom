<!-- Live sensors, grouped by device. Easy mode hides unnamed inputs and
     empty fan headers; Pro shows everything, limits, drivers and per-core load. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { live, cpuTemp, fmtValue } from "../lib/live.svelte";
  import type { Sensor } from "../types/generated/Sensor";
  import PageHead from "../components/PageHead.svelte";
  import Sparkline from "../components/Sparkline.svelte";
  import InsightNote from "../components/InsightNote.svelte";
  import { forPage } from "../lib/insights";

  const f = $derived(live.frame);
  const KIND_ORDER = ["temperature", "fan", "power", "clock", "percent", "voltage", "current"];

  const shown = (s: Sensor) =>
    app.mode === "pro" || (s.labelled || s.kind === "temperature") && !(s.kind === "fan" && s.value === 0 && !s.labelled);

  const groups = $derived.by(() => {
    const by = new Map<string, Sensor[]>();
    for (const s of (f?.sensors ?? []).filter(shown)) {
      if (!by.has(s.device)) by.set(s.device, []);
      by.get(s.device)!.push(s);
    }
    const rank = (d: string) =>
      d === "CPU" ? 0 : d.startsWith("GPU") ? 1 : d.startsWith("Memory") ? 2 : d.startsWith("NVMe") || d.startsWith("Drive") ? 3 : d === "Motherboard" ? 4 : 5;
    return [...by.entries()]
      .sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b))
      .map(([device, list]) => ({ device, list: list.sort((a, b) => KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind)) }));
  });

  const hidden = $derived((f?.sensors.length ?? 0) - (f?.sensors.filter(shown).length ?? 0));
  const near = (s: Sensor) => (s.crit != null && s.value >= s.crit - 5) || (s.max != null && s.value >= s.max);
  const t = $derived(cpuTemp(f));
</script>

<PageHead title="Sensors" sub="Live readings, updated every second. Lowest and highest are since Fathom started." />

{#if app.snapshot}{#each forPage(app.snapshot, "sensors") as i (i.id)}<InsightNote insight={i} />{/each}{/if}

{#if live.error && !f}
  <p class="empty-state">Sensors could not be read: {live.error}</p>
{:else if !f}
  <p class="empty-state">Reading sensors…</p>
{:else}
  <dl class="summary">
    <div>
      <dt>Processor load</dt>
      <dd>{f.cpu_usage != null ? `${f.cpu_usage.toFixed(0)}%` : "—"}</dd>
      <Sparkline values={live.stats["cpu.usage"]?.history ?? []} label="Processor load trend" />
    </div>
    <div>
      <dt>Average clock</dt>
      <dd>{f.cpu_mhz ? `${(f.cpu_mhz / 1000).toFixed(2)} GHz` : "—"}</dd>
      <Sparkline values={live.stats["cpu.mhz"]?.history ?? []} label="Clock trend" />
    </div>
    <div>
      <dt>Processor power</dt>
      <dd>{f.cpu_power_w != null ? `${f.cpu_power_w.toFixed(0)} W` : "—"}</dd>
      <Sparkline values={live.stats["cpu.power"]?.history ?? []} label="Power trend" />
    </div>
    <div>
      <dt>Processor temperature</dt>
      <dd>{t != null ? `${t.toFixed(0)} °C` : "—"}</dd>
    </div>
  </dl>

  {#each groups as g (g.device)}
    <section>
      <h2>{g.device}</h2>
      <table class="data-table">
        <thead>
          <tr>
            <th scope="col">Sensor</th>
            <th scope="col" class="num">Now</th>
            <th scope="col" class="num">Lowest</th>
            <th scope="col" class="num">Highest</th>
            {#if app.mode === "pro"}<th scope="col" class="num">Limit</th><th scope="col">Driver</th>{/if}
            <th scope="col">Last 5 minutes</th>
          </tr>
        </thead>
        <tbody>
          {#each g.list as s (s.id)}
            {@const st = live.stats[s.id]}
            <tr class:hot={near(s)}>
              <td>{s.label}</td>
              <td class="num now">{fmtValue(s.kind, s.value)}</td>
              <td class="num dim">{fmtValue(s.kind, st?.min)}</td>
              <td class="num dim">{fmtValue(s.kind, st?.max)}</td>
              {#if app.mode === "pro"}
                <td class="num dim">{s.crit != null ? `${fmtValue(s.kind, s.crit)} crit` : s.max != null ? `${fmtValue(s.kind, s.max)} max` : "—"}</td>
                <td class="dim">{s.chip}</td>
              {/if}
              <td><Sparkline values={st?.history ?? []} label={`${s.label} trend`} /></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {:else}
    <p class="empty-state">
      No hardware sensors were found. Virtual machines have none, and some motherboards need an
      extra driver that loads after the one-time driver setup on the Graphics page.
    </p>
  {/each}

  {#if app.mode === "easy" && hidden > 0}
    <p class="dim small">{hidden} unnamed inputs and empty fan headers are hidden. Switch to Pro to see them.</p>
  {/if}

  {#if app.mode === "pro" && f.cores.length}
    <section>
      <h2>Per logical processor</h2>
      <div class="cores">
        {#each f.cores as c (c.cpu)}
          <div class="core" title={`CPU ${c.cpu}`}>
            <span class="cid">{c.cpu}</span>
            <span class="bar"><span style:width={`${c.usage ?? 0}%`}></span></span>
            <span class="cval">{c.mhz ? `${(c.mhz / 1000).toFixed(1)} GHz` : "—"}</span>
          </div>
        {/each}
      </div>
    </section>
  {/if}
{/if}

<style>
  .summary {
    margin: 0 0 var(--space-2);
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-5);
  }
  .summary > div {
    border-left: 1px solid var(--line);
    padding-left: var(--space-4);
  }
  dt {
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  dd {
    margin: var(--space-1) 0 var(--space-2);
    font-family: var(--font-display);
    font-size: var(--t-2xl);
    font-weight: 500;
    line-height: 1.05;
  }
  section {
    margin-top: var(--space-6);
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
    margin-bottom: var(--space-2);
  }
  .now {
    font-weight: 600;
  }
  tr.hot .now {
    color: var(--bad);
  }
  .small {
    font-size: var(--t-sm);
    margin-top: var(--space-4);
  }
  .dim {
    color: var(--text-2);
  }
  .cores {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--space-2) var(--space-5);
  }
  .core {
    display: grid;
    grid-template-columns: 2.2em 1fr 5.5em;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--t-sm);
  }
  .cid {
    color: var(--text-2);
    text-align: right;
  }
  .bar {
    height: 8px;
    background: var(--surface-2);
    border-radius: 4px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .cval {
    text-align: right;
  }
  @media (max-width: 1100px) {
    .summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
