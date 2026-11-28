<!-- Always-visible status line along the bottom. Live sensors (temperatures,
     fans, clocks) join it in Phase 2; for now it shows what is known. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { bytes, duration } from "../lib/format";
  import { live, cpuTemp, gpuTemp } from "../lib/live.svelte";

  // Uptime ticks locally between reads.
  let started = Date.now();
  let now = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(id);
  });

  const s = $derived(app.snapshot);
  const f = $derived(live.frame);
  const ct = $derived(cpuTemp(f));
  const gt = $derived(gpuTemp(f));
  const uptime = $derived(
    s?.os.uptime_secs != null ? duration(s.os.uptime_secs + (now - started) / 1000) : null,
  );
</script>

{#if s}
  <footer class="strip" aria-label="Status">
    {#if f}
      <button class="live" onclick={() => app.go("sensors")} title="Open Sensors">
        <span><b>CPU</b> {ct != null ? `${ct.toFixed(0)} °C` : "—"}</span>
        <span>{f.cpu_usage != null ? `${f.cpu_usage.toFixed(0)}%` : "—"}</span>
        {#if f.cpu_mhz}<span>{(f.cpu_mhz / 1000).toFixed(2)} GHz</span>{/if}
        {#if f.cpu_power_w != null}<span>{f.cpu_power_w.toFixed(0)} W</span>{/if}
        {#if gt != null}<span><b>GPU</b> {gt.toFixed(0)} °C</span>{/if}
      </button>
    {/if}
    <span><b>Uptime</b> {uptime ?? "—"}</span>
    <span><b>Memory free</b> {f?.memory_used_bytes != null && s.memory.total_bytes ? bytes(s.memory.total_bytes - f.memory_used_bytes) : bytes(s.memory.available_bytes) ?? "—"}</span>
    <span>
      <b>Boot</b>
      {s.os.boot_mode === "uefi" ? "UEFI" : "Legacy BIOS"}{s.os.secure_boot ? ", Secure Boot on" : ""}
    </span>
    {#if s.source === "live"}
      <span title={s.privileged ? "The Fathom service is reading protected data (memory modules, drive health, serial numbers)." : "The Fathom service is not running, so memory modules, drive health and serial numbers are missing."}>
        <b>Access</b> <span class:limited={!s.privileged}>{s.privileged ? "Full" : "Limited"}</span>
      </span>
    {/if}

  </footer>
{/if}

<style>
  .strip {
    height: var(--strip-h);
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-6);
    padding: 0 var(--space-5);
    border-top: 1px solid var(--line);
    background: var(--surface);
    font-size: var(--t-sm);
    white-space: nowrap;
    overflow: hidden;
  }
  b {
    font-weight: 500;
    color: var(--text-2);
    margin-right: var(--space-1);
  }
  .limited {
    color: var(--warn);
    font-weight: 600;
  }
  .live {
    display: flex;
    gap: var(--space-3);
    background: none;
    border: 0;
    padding: 0;
    font: inherit;
    font-size: var(--t-sm);
    cursor: pointer;
  }
</style>
