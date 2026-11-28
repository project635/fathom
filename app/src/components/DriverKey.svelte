<!-- One-time setup of the Fathom driver key on this PC (Graphics page).
     Secure Boot only runs drivers signed by a key the PC trusts. Fathom's
     NVIDIA and sensor drivers are signed with the Fathom key; adding it to
     the PC's key list takes one restart and one password on a blue
     firmware screen. Shown only when the key would unlock something here,
     or while a key request is waiting for that restart. -->
<script lang="ts">
  import type { DriverStatus } from "../types/generated/DriverStatus";
  import { enrollDriverKey, power } from "../lib/api";

  let { d }: { d: DriverStatus } = $props();

  // The request can change the key state before the snapshot is re-read.
  let pending = $state(false);
  let busy = $state(false);
  let armed = $state(false);
  let error = $state<string | null>(null);
  let waiting = $derived(pending || d.key === "pending");

  // Name what the key unlocks on this PC, in plain words.
  let unlocks = $derived(
    [
      d.gpu === "key" ? "NVIDIA's driver for your graphics card" : null,
      d.sensors.some((x) => x.state === "kernel_driver" || x.state === "refused") ? "newer fan and voltage readings" : null,
    ].filter(Boolean) as string[],
  );

  async function setUp() {
    busy = true;
    error = null;
    try {
      const k = await enrollDriverKey();
      pending = k === "pending" || k === "enrolled";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  function restart() {
    // Second click confirms, as with the top bar's Restart.
    if (!armed) {
      armed = true;
      setTimeout(() => (armed = false), 4000);
      return;
    }
    power("reboot").catch((e) => (error = e instanceof Error ? e.message : String(e)));
  }
</script>

{#if waiting || d.key_would_help}
  <section class="key" aria-labelledby="key-title">
    {#if !waiting}
      <h2 id="key-title">Let this PC run Fathom's drivers</h2>
      <p>
        Secure Boot is on, so this PC only runs drivers signed by a key it trusts. Adding the Fathom key turns on
        {unlocks.join(" and ")}. You do this once per PC, and the key stays until you remove it.
      </p>
      <p class="restart"><strong>This requires a restart.</strong> Nothing on this PC's drives is changed.</p>
      <button class="primary" onclick={setUp} disabled={busy}>{busy ? "Setting up…" : "Set up the key"}</button>
    {:else}
      <h2 id="key-title">Restart to finish setting up the key</h2>
      <p>The key is ready. <strong>This requires a restart.</strong> A blue screen appears before Fathom starts:</p>
      <ol>
        <li>Press any key when it says <em>Press any key to perform MOK management</em>. It waits 10 seconds.</li>
        <li>Choose <em>Enroll MOK</em>, then <em>Continue</em>, then <em>Yes</em>.</li>
        <li>Type the password <kbd>fathom</kbd> and press Enter. Nothing shows while you type.</li>
        <li>Choose <em>Reboot</em>. Fathom starts with the new drivers.</li>
      </ol>
      <p class="dim">If you miss the blue screen, nothing changes. Choose Set up the key again next time.</p>
      <button class="primary" class:armed onclick={restart}>{armed ? "Click again to restart" : "Restart now"}</button>
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </section>
{/if}

<style>
  .key {
    margin-top: var(--space-5);
    padding: var(--space-4) var(--space-5);
    background: var(--surface);
    border: 1px solid var(--line);
    border-left: 4px solid var(--accent);
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
    max-width: 80ch;
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
    margin: 0 0 var(--space-2);
  }
  p,
  ol {
    margin: var(--space-2) 0;
    line-height: 1.5;
  }
  li {
    margin: var(--space-1) 0;
  }
  kbd {
    font-family: inherit;
    font-weight: 700;
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .restart strong {
    color: var(--warn);
  }
  .dim {
    color: var(--text-2);
  }
  .primary {
    margin-top: var(--space-3);
    padding: 9px 18px;
    background: var(--accent);
    color: var(--accent-ink);
    border: 1px solid var(--accent);
    border-radius: var(--radius-md);
    font-weight: 600;
    cursor: pointer;
  }
  .primary:disabled {
    opacity: 0.7;
    cursor: progress;
  }
  .primary.armed {
    background: var(--bad);
    border-color: var(--bad);
  }
  .err {
    color: var(--bad);
    font-weight: 600;
  }
</style>
