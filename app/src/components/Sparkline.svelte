<!-- Tiny trend line for a sensor's recent history. Scales to its own
     min/max so small changes stay visible; the last point is marked. -->
<script lang="ts">
  let { values, width = 120, height = 26, label = "Trend" }: { values: number[]; width?: number; height?: number; label?: string } = $props();

  const path = $derived.by(() => {
    if (values.length < 2) return null;
    const lo = Math.min(...values);
    const hi = Math.max(...values);
    const span = hi - lo || 1;
    const step = width / (values.length - 1);
    const pts = values.map((v, i) => [i * step, height - 2 - ((v - lo) / span) * (height - 4)] as const);
    return { d: pts.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join(""), last: pts[pts.length - 1] };
  });
</script>

<svg {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={label}>
  {#if path}
    <path d={path.d} fill="none" stroke="var(--text-2)" stroke-width="1.4" stroke-linejoin="round" />
    <circle cx={path.last[0]} cy={path.last[1]} r="2.6" fill="var(--accent)" />
  {/if}
</svg>

<style>
  svg {
    display: block;
    overflow: visible;
  }
</style>
