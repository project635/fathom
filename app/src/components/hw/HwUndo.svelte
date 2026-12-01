<!-- Hivewright Undo Center: every change session Fathom made to a Windows
     registry (cleans, tweaks, editor edits), newest first. Undo one change or
     a whole session. Sessions made to another Windows are listed but can only
     be undone with that Windows open. The registry files backed up before
     each session stay on FATHOM-DATA (hivewright/undo/<session>). -->
<script lang="ts">
  import { hwUndoList, hwUndo, errText, type OpenWindows } from "../../lib/tools";
  import type { UndoSummary } from "../../types/generated/UndoSummary";

  let { win }: { win: OpenWindows } = $props();

  let sessions = $state<UndoSummary[] | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let open = $state<Record<string, boolean>>({});

  async function load() {
    try {
      sessions = await hwUndoList();
    } catch (e) {
      error = errText(e);
    }
  }
  void load();

  async function undo(s: UndoSummary, index: number | null) {
    busy = s.id + (index ?? "all");
    error = null;
    message = null;
    try {
      await hwUndo(s.id, index);
      message = index == null ? `Undid "${s.label}".` : "Undid that change.";
      await load();
    } catch (e) {
      error = errText(e);
    }
    busy = null;
  }

  const when = (t: number) => new Date(t * 1000).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" });
</script>

<p class="dim">
  Every clean, tweak and edit, newest first. Before each one the registry files were copied to FATHOM-DATA, in
  <code>hivewright/undo</code>.
</p>
{#if error}<p class="notice bad" role="alert">{error}</p>{/if}
{#if message}<p class="notice good" role="status">{message}</p>{/if}

{#if !sessions}
  <p class="empty-state">Reading the undo history…</p>
{:else if sessions.length === 0}
  <p class="empty-state">Nothing to undo yet.</p>
{:else}
  <ul class="sessions">
    {#each sessions as s (s.id)}
      {@const active = s.changes.filter((c) => !c.undone).length}
      <li>
        <div class="head">
          <div>
            <strong>{s.label}</strong>
            <span class="dim">{when(s.created)}, {s.windows}</span>
            {#if s.fully_undone}<span class="badge dim">Undone</span>{/if}
          </div>
          <div class="row">
            <button class="btn small" onclick={() => (open[s.id] = !open[s.id])} aria-expanded={!!open[s.id]}>
              {s.changes.length} {s.changes.length === 1 ? "change" : "changes"}
            </button>
            {#if active > 0}
              <button class="btn small primary" disabled={!win.writable || busy != null} onclick={() => undo(s, null)}>
                {busy === s.id + "all" ? "Undoing…" : active === s.changes.length ? "Undo all" : `Undo the other ${active}`}
              </button>
            {/if}
          </div>
        </div>
        {#if open[s.id]}
          <table class="data-table">
            <tbody>
              {#each s.changes as c (c.index)}
                <tr class:undone={c.undone}>
                  <td>{c.what}</td>
                  <td class="place">{c.place}</td>
                  <td class="dim">{c.description}</td>
                  <td class="acts">
                    {#if c.undone}<span class="dim">Undone</span>{:else}
                      <button class="btn small" disabled={!win.writable || busy != null} onclick={() => undo(s, c.index)}>Undo</button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </li>
    {/each}
  </ul>
  {#if !win.writable}<p class="dim">Read-only: allow changes in Drives to undo.</p>{/if}
{/if}

<style>
  .dim {
    color: var(--text-2);
    margin: 0 var(--space-2) 0 0;
  }
  code {
    font-size: var(--t-sm);
  }
  .sessions {
    list-style: none;
    padding: 0;
    max-width: 1100px;
  }
  .sessions > li {
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-3);
    align-items: center;
  }
  .head strong {
    margin-right: var(--space-2);
  }
  .row {
    display: flex;
    gap: var(--space-2);
  }
  .place {
    font-family: ui-monospace, monospace;
    font-size: var(--t-sm);
    overflow-wrap: anywhere;
  }
  .acts {
    text-align: right;
    white-space: nowrap;
  }
  tr.undone td {
    opacity: 0.6;
  }
</style>
