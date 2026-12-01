<!-- Drives: this PC's disks and partitions. Open them read-only (the default)
     or with changes allowed, unlock BitLocker, and hand a partition to the
     Terminal or to Hivewright. Changes to Windows are blocked while it is
     hibernated or was shut down with Fast Startup. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { inTauri } from "../lib/api";
  import { drivesList, driveMount, driveUnmount, driveUnlock, driveLock, errText, size } from "../lib/tools";
  import type { Disk } from "../types/generated/Disk";
  import type { Partition } from "../types/generated/Partition";
  import PageHead from "../components/PageHead.svelte";

  let disks = $state<Disk[] | null>(null);
  let error = $state<string | null>(null);
  /** Partition with an action in progress. */
  let busy = $state<string | null>(null);
  /** Per-partition error from the last action. */
  let failed = $state<Record<string, string>>({});
  /** Partition whose "allow changes" confirmation is open. */
  let confirmWrite = $state<string | null>(null);
  /** BitLocker: partition whose key form is open, and the key typed. */
  let unlocking = $state<string | null>(null);
  let key = $state("");

  async function load() {
    try {
      disks = await drivesList();
      error = null;
    } catch (e) {
      error = errText(e);
    }
  }
  void load();

  async function act(p: Partition, f: () => Promise<unknown>) {
    busy = p.name;
    const { [p.name]: _, ...rest } = failed;
    failed = rest;
    try {
      await f();
    } catch (e) {
      failed = { ...failed, [p.name]: errText(e) };
    }
    busy = null;
    await load();
  }

  const isNtfs = (p: Partition) => p.fstype === "ntfs" || p.fstype === "BitLocker (ntfs)";
  /** Partitions worth mounting (not the reserved or empty ones). */
  const mountable = (p: Partition) => p.fstype != null && p.win_state !== "Locked" && p.fstype !== "BitLocker" && p.fstype !== "swap";
  const name = (p: Partition) => p.label || p.windows || p.role || p.part_label || p.name;

  function openTerminal(p: Partition) {
    app.openTerminalAt = p.mount;
    app.go("terminal");
  }
  function openHivewright(p: Partition) {
    app.openWindowsOn = p.name;
    app.go("hivewright");
  }
</script>

<PageHead
  title="Drives"
  sub="This PC's drives. Partitions open read-only unless you allow changes, and Windows partitions only allow changes when Windows was shut down fully."
/>

{#if !inTauri()}<p class="notice">Preview: a made-up PC. On the stick this lists the real drives.</p>{/if}

{#if error}
  <p class="notice bad" role="alert">{error}</p>
  <button class="btn" onclick={load}>Try again</button>
{:else if !disks}
  <p class="empty-state">Reading drives…</p>
{:else if disks.filter((d) => !d.is_stick).length === 0}
  <p class="empty-state">This PC has no drives besides the Fathom stick.</p>
{:else}
  <div class="bar">
    <button class="btn small" onclick={load} disabled={busy != null}>Refresh</button>
  </div>
  {#each disks.filter((d) => !d.is_stick) as d (d.name)}
    <section aria-labelledby={`disk-${d.name}`}>
      <h2 id={`disk-${d.name}`}>{d.model ?? d.name}</h2>
      <p class="dim">{size(d.size)}{d.transport ? `, ${d.transport.toUpperCase()}` : ""}{d.removable ? ", removable" : ""}{app.mode === "pro" ? `, ${d.path}` : ""}</p>

      {#each d.partitions as p (p.name)}
        <div class="part" class:busy={busy === p.name}>
          <div class="what">
            <h3>{name(p)}</h3>
            <p class="dim">
              {size(p.size)}{p.fstype ? `, ${p.fstype}` : ""}{p.windows && p.label ? `, ${p.windows}` : ""}{app.mode === "pro" ? `, ${p.path}` : ""}
            </p>
          </div>

          <div class="state">
            {#if p.win_state === "Locked"}
              <span class="badge warn">BitLocker locked</span>
            {:else if p.unlocked_as}
              <span class="badge good">BitLocker unlocked</span>
            {/if}
            {#if p.win_state === "Hibernated"}
              <span class="badge warn">Hibernated or Fast Startup</span>
            {:else if p.windows && p.win_state === "Ready"}
              <span class="badge good">Shut down fully</span>
            {/if}
            {#if p.mount}
              <span class={`badge ${p.writable ? "warn" : "dim"}`}>{p.writable ? "Changes allowed" : "Read-only"}</span>
            {/if}
          </div>

          <div class="actions">
            {#if p.win_state === "Locked"}
              <button class="btn small" onclick={() => ((unlocking = p.name), (key = ""))} disabled={busy != null}>Unlock</button>
            {:else if mountable(p)}
              {#if !p.mount}
                <button class="btn small" onclick={() => act(p, () => driveMount(p.name, false))} disabled={busy != null}>Open read-only</button>
              {:else}
                {#if !p.writable}
                  <button class="btn small" onclick={() => (confirmWrite = p.name)} disabled={busy != null || p.win_state === "Hibernated"}>Allow changes</button>
                {:else}
                  <button class="btn small" onclick={() => act(p, () => driveMount(p.name, false))} disabled={busy != null}>Make read-only</button>
                {/if}
                <button class="btn small" onclick={() => openTerminal(p)}>Open in terminal</button>
                {#if p.windows}<button class="btn small primary" onclick={() => openHivewright(p)}>Open in Hivewright</button>{/if}
                <button class="btn small" onclick={() => act(p, () => driveUnmount(p.name))} disabled={busy != null}>Close</button>
              {/if}
            {/if}
            {#if p.unlocked_as}
              <button class="btn small" onclick={() => act(p, () => driveLock(p.name))} disabled={busy != null}>Lock</button>
            {/if}
          </div>

          {#if busy === p.name}<p class="dim full" role="status">Working…</p>{/if}
          {#if failed[p.name]}<p class="notice bad full" role="alert">{failed[p.name]}</p>{/if}

          {#if p.win_state === "Hibernated" && isNtfs(p)}
            <p class="notice full">
              Windows on this partition is hibernated or was shut down with Fast Startup, so it opens read-only: Windows
              would overwrite changes, or be damaged, when it resumes. To allow changes, start Windows and shut it down
              fully (hold Shift while choosing Shut down), or turn off Fast Startup in Control Panel, Power Options.
            </p>
          {/if}

          {#if confirmWrite === p.name}
            <div class="notice full" role="dialog" aria-label="Allow changes">
              <p>
                <strong>Allow changes to {name(p)}?</strong> Anything you do in the terminal or Hivewright will then be
                written to this partition. Hivewright backs up each registry file before changing it, and every change can
                be undone from its Undo Center.
              </p>
              <div class="row">
                <button class="btn primary" onclick={() => { confirmWrite = null; void act(p, () => driveMount(p.name, true)); }}>Allow changes</button>
                <button class="btn" onclick={() => (confirmWrite = null)}>Cancel</button>
              </div>
            </div>
          {/if}

          {#if unlocking === p.name}
            <form
              class="notice full"
              onsubmit={(e) => {
                e.preventDefault();
                const k = key;
                unlocking = null;
                key = "";
                void act(p, () => driveUnlock(p.name, k));
              }}
            >
              <label for={`key-${p.name}`}><strong>BitLocker recovery key</strong> (48 digits) or password</label>
              <p class="dim">
                On another device, find it at aka.ms/myrecoverykey (the Microsoft account the PC was set up with) or
                aka.ms/aadrecoverykey (a work or school account), or wherever it was saved or printed. It is used only to
                open the drive and is not stored.
              </p>
              <div class="row">
                <input id={`key-${p.name}`} class="field key" type="password" autocomplete="off" bind:value={key} placeholder="000000-000000-000000-000000-000000-000000-000000-000000" />
                <button class="btn primary" type="submit" disabled={!key.trim()}>Unlock</button>
                <button class="btn" type="button" onclick={() => (unlocking = null)}>Cancel</button>
              </div>
            </form>
          {/if}
        </div>
      {/each}
    </section>
  {/each}
{/if}

<style>
  .bar {
    margin-bottom: var(--space-4);
  }
  section {
    margin-bottom: var(--space-6);
    max-width: 1100px;
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
  }
  h3 {
    font-size: var(--t-md);
    font-weight: 600;
  }
  .dim {
    color: var(--text-2);
    margin: var(--space-1) 0 var(--space-3);
  }
  .part {
    display: grid;
    grid-template-columns: minmax(200px, 1.2fr) minmax(160px, 1fr) auto;
    gap: var(--space-2) var(--space-4);
    align-items: center;
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .part .dim {
    margin: 0;
    font-size: var(--t-sm);
  }
  .part.busy {
    opacity: 0.7;
  }
  .state {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    justify-content: flex-end;
  }
  .full {
    grid-column: 1 / -1;
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
  .key {
    min-width: min(60ch, 100%);
    font-family: ui-monospace, monospace;
  }
  label {
    display: block;
  }
</style>
