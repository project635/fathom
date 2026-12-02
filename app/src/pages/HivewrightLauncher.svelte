<!-- Fathom for Windows: open Hivewright, the registry cleaner, tweaker and
     editor that comes with the Fathom stick. Hivewright works on the Windows
     it runs on; from the stick's own Hivewright page it works on a Windows
     that is not running. -->
<script lang="ts">
  import { inTauri } from "../lib/api";
  import PageHead from "../components/PageHead.svelte";

  let path = $state<string | null | undefined>(undefined);
  let error = $state<string | null>(null);
  let started = $state(false);

  async function call<T>(cmd: string): Promise<T> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd);
  }

  async function find() {
    path = inTauri() ? await call<string | null>("hivewright_path") : "E:\\Hivewright.exe";
  }
  void find();

  async function launch() {
    error = null;
    try {
      if (inTauri()) await call<void>("hivewright_launch");
      started = true;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
</script>

<PageHead
  title="Hivewright"
  sub="Registry health check, cleanup, tweaks and a registry editor for this Windows, with every change backed up and undoable."
/>

{#if path === undefined}
  <p class="empty-state">Looking for Hivewright…</p>
{:else if path}
  <button class="btn primary big" onclick={launch}>Open Hivewright</button>
  <p class="dim">From {path}</p>
  {#if started}<p class="notice good" role="status">Hivewright is starting in its own window.</p>{/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
{:else}
  <p class="notice">
    Hivewright.exe comes with the Fathom stick: it sits next to Fathom.exe on the FATHOM-DATA drive. Plug the stick in,
    then try again.
  </p>
  <button class="btn" onclick={find}>Look again</button>
{/if}

<p class="dim note">
  To work on a Windows that is not running (for example one that no longer starts), boot the PC from the Fathom stick
  and open Hivewright there.
</p>

<style>
  .big {
    font-size: var(--t-lg);
    padding: 12px 24px;
  }
  .dim {
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  .note {
    margin-top: var(--space-6);
    max-width: 70ch;
  }
</style>
