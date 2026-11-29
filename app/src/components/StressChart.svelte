<!-- Temperature graph for the stability test: processor and graphics card
     over time, with each stop limit as a dashed line of the same color.
     The x axis spans the planned length (or the time so far). -->
<script lang="ts">
  import type { StressSample } from "../types/generated/StressSample";

  let {
    samples,
    span,
    cpuLimit,
    gpuLimit,
  }: { samples: StressSample[]; span: number; cpuLimit: number; gpuLimit: number } = $props();

  const W = 1000;
  const H = 240;
  const PAD = { l: 44, r: 12, t: 12, b: 28 };
  const LO = 20;
  const HI = 105;

  const x = (t: number) => PAD.l + (t / Math.max(span, 1)) * (W - PAD.l - PAD.r);
  const y = (c: number) => PAD.t + (1 - (Math.min(Math.max(c, LO), HI) - LO) / (HI - LO)) * (H - PAD.t - PAD.b);

  function line(pick: (s: StressSample) => number | null) {
    let d = "";
    let pen = false;
    for (const s of samples) {
      const v = pick(s);
      if (v == null) {
        pen = false;
        continue;
      }
      d += `${pen ? "L" : "M"}${x(s.t_s).toFixed(1)},${y(v).toFixed(1)}`;
      pen = true;
    }
    return d;
  }
  const cpu = $derived(line((s) => s.cpu_temp_c));
  const gpu = $derived(line((s) => s.gpu_temp_c));
  const hasGpu = $derived(samples.some((s) => s.gpu_temp_c != null));

  // Time ticks: about five, on whole minutes.
  const ticks = $derived.by(() => {
    const step = Math.max(60, Math.ceil(span / 5 / 60) * 60);
    const out = [];
    for (let t = 0; t <= span; t += step) out.push(t);
    return out;
  });
  const fmtMin = (t: number) => (t >= 3600 ? `${(t / 3600).toFixed(t % 3600 ? 1 : 0)} h` : `${Math.round(t / 60)} min`);
</script>

<figure>
  <svg viewBox="0 0 {W} {H}" role="img" aria-label="Processor and graphics card temperature during the test">
    {#each [40, 60, 80, 100] as c (c)}
      <line x1={PAD.l} x2={W - PAD.r} y1={y(c)} y2={y(c)} class="grid" />
      <text x={PAD.l - 8} y={y(c) + 4} class="axis" text-anchor="end">{c}°</text>
    {/each}
    {#each ticks as t (t)}
      <text x={x(t)} y={H - 8} class="axis" text-anchor="middle">{fmtMin(t)}</text>
    {/each}
    <line x1={PAD.l} x2={W - PAD.r} y1={y(cpuLimit)} y2={y(cpuLimit)} class="limit cpu" />
    {#if hasGpu}<line x1={PAD.l} x2={W - PAD.r} y1={y(gpuLimit)} y2={y(gpuLimit)} class="limit gpu" />{/if}
    <path d={cpu} class="series cpu" />
    {#if hasGpu}<path d={gpu} class="series gpu" />{/if}
  </svg>
  <figcaption>
    <span class="key cpu">Processor</span>
    {#if hasGpu}<span class="key gpu">Graphics card</span>{/if}
    <span class="key limit-key">Dashed: the temperature that stops the test ({cpuLimit} °C{hasGpu ? `, ${gpuLimit} °C` : ""})</span>
  </figcaption>
</figure>

<style>
  figure {
    margin: 0;
  }
  svg {
    display: block;
    width: 100%;
    height: auto;
  }
  .grid {
    stroke: var(--line-soft);
    stroke-width: 1;
  }
  .axis {
    fill: var(--text-2);
    font-size: 13px;
    font-family: var(--font-body);
  }
  .series {
    fill: none;
    stroke-width: 2.4;
    stroke-linejoin: round;
  }
  .series.cpu {
    stroke: var(--accent);
  }
  .series.gpu {
    stroke: var(--series-2);
  }
  .limit {
    stroke-width: 1.4;
    stroke-dasharray: 6 5;
  }
  .limit.cpu {
    stroke: var(--accent);
  }
  .limit.gpu {
    stroke: var(--series-2);
  }
  figcaption {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    margin-top: var(--space-2);
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .key::before {
    content: "";
    display: inline-block;
    width: 14px;
    height: 3px;
    margin-right: 6px;
    vertical-align: 3px;
    border-radius: 2px;
  }
  .key.cpu::before {
    background: var(--accent);
  }
  .key.gpu::before {
    background: var(--series-2);
  }
  .key.limit-key::before {
    background: repeating-linear-gradient(90deg, var(--text-2) 0 5px, transparent 5px 9px);
  }
</style>
