<!-- Always-visible status line along the bottom. Live sensors (temperatures,
     fans, clocks) join it in Phase 2; for now it shows what is known. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { bytes, duration } from "../lib/format";

  // Uptime ticks locally between reads.
  let started = Date.now();
  let now = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(id);
  });

  const s = $derived(app.snapshot);
  const uptime = $derived(
    s?.os.uptime_secs != null ? duration(s.os.uptime_secs + (now - started) / 1000) : null,
  );
</script>

{#if s}
  <footer class="strip" aria-label="Status">
    <span><b>Uptime</b> {uptime ?? "—"}</span>
    <span><b>Memory free</b> {bytes(s.memory.available_bytes) ?? "—"}</span>
    <span>
      <b>Boot</b>
      {s.os.boot_mode === "uefi" ? "UEFI" : "Legacy BIOS"}{s.os.secure_boot ? ", Secure Boot on" : ""}
    </span>
    {#if s.source === "live"}
      <span title={s.privileged ? "The Fathom service is reading protected data (memory modules, drive health, serial numbers)." : "The Fathom service is not running, so memory modules, drive health and serial numbers are missing."}>
        <b>Access</b> <span class:limited={!s.privileged}>{s.privileged ? "Full" : "Limited"}</span>
      </span>
    {/if}
    <span class="later">Live temperatures, fans and clocks appear here in Phase 2</span>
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
  .later {
    margin-left: auto;
    color: var(--text-2);
    font-size: var(--t-xs);
  }
</style>
