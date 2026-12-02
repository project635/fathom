<!-- Hivewright on the stick: an installed Windows' registry, edited while
     Windows is not running. Pick the Windows (a mounted partition), then
     scan and clean, apply tweaks, edit keys and values, or undo. Every
     change backs up the registry file first and lands in the Undo Center. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { inTauri } from "../lib/api";
  import { drivesList, driveMount, hwOpen, hwCurrent, hwClose, errText, type OpenWindows } from "../lib/tools";
  import type { Partition } from "../types/generated/Partition";
  import PageHead from "../components/PageHead.svelte";
  import HwScan from "../components/hw/HwScan.svelte";
  import HwTweaks from "../components/hw/HwTweaks.svelte";
  import HwEditor from "../components/hw/HwEditor.svelte";
  import HwUndo from "../components/hw/HwUndo.svelte";

  type Tab = "scan" | "tweaks" | "editor" | "undo";
  let tab = $state<Tab>("scan");
  let win = $state<OpenWindows | null>(null);
  let candidates = $state<Partition[] | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function refresh() {
    try {
      win = await hwCurrent();
      const disks = await drivesList();
      candidates = disks.filter((d) => !d.is_stick).flatMap((d) => d.partitions).filter((p) => p.windows);
    } catch (e) {
      error = errText(e);
    }
  }

  async function open(p: Partition) {
    busy = true;
    error = null;
    try {
      // Read-only unless Drives already allowed changes.
      if (!p.mount) await driveMount(p.name, false);
      win = await hwOpen(p.name);
    } catch (e) {
      error = errText(e);
    }
    busy = false;
  }

  $effect(() => {
    const name = app.openWindowsOn;
    if (name) {
      app.openWindowsOn = null;
      void (async () => {
        await refresh();
        const p = candidates?.find((c) => c.name === name);
        if (p) await open(p);
      })();
    }
  });
  void refresh();

  async function closeWindows() {
    await hwClose();
    win = null;
    await refresh();
  }

  const TABS: [Tab, string][] = [
    ["scan", "Scan and clean"],
    ["tweaks", "Tweaks"],
    ["editor", "Registry editor"],
    ["undo", "Undo Center"],
  ];
</script>

<PageHead
  title="Hivewright"
  sub="Clean, tweak and edit an installed Windows' registry while Windows is not running. Every change is backed up to FATHOM-DATA first and can be undone."
/>

{#if !inTauri()}<p class="notice">Preview: a made-up Windows. On the stick this works on the PC's own Windows.</p>{/if}
{#if error}<p class="notice bad" role="alert">{error}</p>{/if}

{#if !win}
  {#if candidates == null}
    <p class="empty-state">Looking for Windows…</p>
  {:else if candidates.length === 0}
    <p class="empty-state">
      No Windows installation found on this PC's drives. A drive locked with BitLocker has to be unlocked in Drives
      first.
    </p>
    <button class="btn" onclick={() => app.go("drives")}>Go to Drives</button>
  {:else}
    <h2>Choose a Windows</h2>
    <ul class="pick">
      {#each candidates as p (p.name)}
        <li>
          <div>
            <strong>{p.windows}</strong>
            <span class="dim">on {p.label || p.name}</span>
            {#if p.win_state === "Hibernated"}<span class="badge warn">Hibernated or Fast Startup: read-only</span>{/if}
          </div>
          <button class="btn primary" onclick={() => open(p)} disabled={busy}>Open</button>
        </li>
      {/each}
    </ul>
  {/if}
{:else}
  <div class="head">
    <div>
      <strong>{win.info.product}</strong>
      <span class="dim">{win.info.display_version ?? ""} build {win.info.build}, {win.info.users.length} {win.info.users.length === 1 ? "user" : "users"}</span>
      <span class={`badge ${win.writable ? "warn" : "dim"}`}>{win.writable ? "Changes allowed" : "Read-only"}</span>
    </div>
    <div class="row">
      {#if !win.writable}<button class="btn small" onclick={() => app.go("drives")}>Allow changes in Drives</button>{/if}
      <button class="btn small" onclick={closeWindows}>Choose another Windows</button>
    </div>
  </div>
  {#if !win.writable}
    <p class="notice">
      Read-only: you can scan, browse and plan, but nothing is written. To clean, tweak or edit, allow changes for this
      partition in Drives (possible only when Windows was shut down fully).
    </p>
  {/if}

  <div class="tabs" role="tablist" aria-label="Hivewright">
    {#each TABS as [id, label] (id)}
      <button role="tab" aria-selected={tab === id} class:on={tab === id} onclick={() => (tab = id)}>{label}</button>
    {/each}
  </div>

  {#if tab === "scan"}
    <HwScan {win} />
  {:else if tab === "tweaks"}
    <HwTweaks {win} />
  {:else if tab === "editor"}
    <HwEditor {win} />
  {:else}
    <HwUndo {win} />
  {/if}
{/if}

<style>
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
    margin-bottom: var(--space-3);
  }
  .pick {
    list-style: none;
    padding: 0;
    max-width: 900px;
  }
  .pick li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .dim {
    color: var(--text-2);
    margin: 0 var(--space-2);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }
  .row {
    display: flex;
    gap: var(--space-2);
  }
  .tabs {
    display: flex;
    gap: var(--space-1);
    margin: var(--space-4) 0 var(--space-5);
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    background: none;
    border: 0;
    border-bottom: 3px solid transparent;
    padding: var(--space-2) var(--space-4);
    color: var(--text-2);
    font-weight: 600;
    cursor: pointer;
  }
  .tabs button.on {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
</style>
