<!-- Fathom for Windows, Sensors page: one-click PawnIO install.
     The motherboard's sensor chip (voltages, fans, board temperatures) can
     only be read through a kernel driver; PawnIO is the signed one
     LibreHardwareMonitor uses. Fathom downloads its official installer,
     checks the signature and runs it. Hidden once the driver is running. -->
<script lang="ts">
  import { pawnioInstall, pawnioStatus } from "../lib/api";
  import type { PawnIoStatus } from "../types/generated/PawnIoStatus";

  type Phase = "checking" | "missing" | "installing" | "restart" | "done" | "failed";
  let phase = $state<Phase>("checking");
  let status = $state<PawnIoStatus | null>(null);
  let error = $state<string | null>(null);

  async function check() {
    try {
      status = await pawnioStatus();
      // Installed but not running: only a restart starts it.
      phase = status.loaded ? "done" : status.installed ? "restart" : "missing";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      phase = "failed";
    }
  }
  void check();

  async function install() {
    phase = "installing";
    error = null;
    try {
      const r = await pawnioInstall();
      status = r.status;
      if (!r.ok) {
        error = r.error ?? "PawnIO was not installed.";
        phase = "failed";
      } else {
        phase = r.restart_needed ? "restart" : "done";
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      phase = "failed";
    }
  }
</script>

{#if phase === "missing" || phase === "installing" || phase === "failed"}
  <aside class="card" aria-labelledby="pawnio-title">
    <h2 id="pawnio-title">Read the motherboard's sensors</h2>
    <p>
      Motherboard voltages, most fan speeds and the board's temperatures come from its sensor chip. Windows only lets
      programs read that chip through a small driver. Fathom uses PawnIO, the signed driver LibreHardwareMonitor uses.
    </p>
    <p class="dim">
      Fathom downloads PawnIO's installer from its official release page, checks its digital signature and installs
      it. You can remove it later from Installed apps in Windows Settings.
    </p>
    {#if phase === "failed" && error}<p class="error" role="alert">{error}</p>{/if}
    <button class="primary" onclick={install} disabled={phase === "installing"}>
      {phase === "installing" ? "Installing PawnIO…" : phase === "failed" ? "Try again" : "Install PawnIO"}
    </button>
  </aside>
{:else if phase === "restart"}
  <aside class="card" role="status">
    <h2>PawnIO is installed</h2>
    <p><strong>This requires a restart.</strong> Restart Windows, then open Fathom again to see the motherboard's readings.</p>
  </aside>
{/if}

<style>
  .card {
    margin: var(--space-4) 0;
    padding: var(--space-4) var(--space-5);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--surface-2);
    max-width: 72ch;
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 500;
    margin: 0 0 var(--space-2);
  }
  p {
    margin: 0 0 var(--space-3);
    color: var(--text);
  }
  .dim {
    color: var(--text-2);
  }
  .error {
    color: var(--bad, #b3261e);
    font-weight: 600;
  }
  .primary {
    padding: 9px 18px;
    border-radius: var(--radius-md);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    background: var(--accent);
    color: var(--accent-ink);
    border: 1px solid var(--accent);
  }
  .primary:disabled {
    opacity: 0.55;
    cursor: default;
  }
</style>
