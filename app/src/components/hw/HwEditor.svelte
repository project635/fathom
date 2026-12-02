<!-- Hivewright registry editor on the offline Windows: a key tree on the
     left (machine hives and each user), values on the right. Add, change,
     rename and delete values; add and delete keys. Each change is backed up
     and goes to the Undo Center on its own. -->
<script lang="ts">
  import { hwEditorRoots, hwEditorKey, hwEditorChange, errText, type OpenWindows } from "../../lib/tools";
  import type { EditorRoot } from "../../types/generated/EditorRoot";
  import type { KeyView } from "../../types/generated/KeyView";
  import type { RegLoc } from "../../types/generated/RegLoc";
  import type { ValueEntry } from "../../types/generated/ValueEntry";
  import type { EditorChange } from "../../types/generated/EditorChange";

  let { win }: { win: OpenWindows } = $props();

  interface Node {
    label: string;
    loc: RegLoc;
    user: string | null;
    hasChildren: boolean;
    open: boolean;
    children: Node[] | null;
    depth: number;
  }

  let roots = $state<Node[]>([]);
  let selected = $state<Node | null>(null);
  let key = $state<KeyView | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  /** The value being edited (null name = a new value). */
  let editing = $state<{ old: string | null; name: string; kind: number; input: string } | null>(null);
  let newKey = $state<string | null>(null);
  let confirmDelete = $state<{ what: string; change: EditorChange; loc: RegLoc } | null>(null);

  const TYPES: [number, string][] = [
    [1, "REG_SZ (text)"],
    [2, "REG_EXPAND_SZ (text with %variables%)"],
    [7, "REG_MULTI_SZ (lines)"],
    [4, "REG_DWORD (32-bit number)"],
    [11, "REG_QWORD (64-bit number)"],
    [3, "REG_BINARY (hex bytes)"],
  ];

  hwEditorRoots()
    .then((r: EditorRoot[]) => {
      roots = r.map((x) => ({ label: x.label, loc: x.loc, user: x.user, hasChildren: true, open: false, children: null, depth: 0 }));
    })
    .catch((e) => (error = errText(e)));

  const child = (n: Node, name: string): RegLoc => ({ ...n.loc, path: n.loc.path ? `${n.loc.path}\\${name}` : name });
  const fullPath = (n: Node) => (n.depth === 0 ? n.label : `${n.label}`);

  async function toggle(n: Node) {
    n.open = !n.open;
    if (n.open && n.children == null) {
      try {
        const k = await hwEditorKey(n.loc, n.user);
        n.children = k.subkeys.map((s) => ({ label: s.name, loc: child(n, s.name), user: n.user, hasChildren: s.has_children, open: false, children: null, depth: n.depth + 1 }));
        n.hasChildren = n.children.length > 0;
      } catch (e) {
        error = errText(e);
      }
    }
  }

  async function select(n: Node) {
    selected = n;
    editing = null;
    newKey = null;
    message = null;
    try {
      key = await hwEditorKey(n.loc, n.user);
    } catch (e) {
      error = errText(e);
    }
  }

  async function apply(change: EditorChange, loc: RegLoc, done: string) {
    if (!selected) return;
    error = null;
    try {
      const id = await hwEditorChange(loc, selected.user, change);
      message = id ? `${done} Undo it from the Undo Center.` : "Nothing changed.";
      editing = null;
      newKey = null;
      confirmDelete = null;
      if (change === "DeleteKey") {
        selected = null;
        key = null;
        // The tree reloads from the roots.
        for (const r of roots) {
          r.children = null;
          r.open = false;
        }
        return;
      }
      // Refresh the key and its children in the tree.
      const n = selected;
      key = await hwEditorKey(n.loc, n.user);
      n.children = key.subkeys.map((s) => ({ label: s.name, loc: child(n, s.name), user: n.user, hasChildren: s.has_children, open: false, children: null, depth: n.depth + 1 }));
      n.hasChildren = n.children.length > 0;
    } catch (e) {
      error = errText(e);
    }
  }

  function save() {
    if (!editing || !selected) return;
    const e = editing;
    void apply({ SetValue: { name: e.name, kind: e.kind, input: e.input, old_name: e.old } }, selected.loc, `Saved ${e.name || "(Default)"}.`);
  }

  const shownName = (v: ValueEntry) => (v.name === "" ? "(Default)" : v.name);
  const where = $derived(selected ? `${selected.loc.root}\\${selected.loc.path}`.replace(/\\$/, "") : "");
</script>

{#if error}<p class="notice bad" role="alert">{error}</p>{/if}
{#if message}<p class="notice good" role="status">{message}</p>{/if}

<div class="split">
  <nav class="tree" aria-label="Registry keys">
    {#snippet branch(nodes: Node[])}
      <ul role="group">
        {#each nodes as n (n.loc.root + n.loc.path + (n.user ?? "") + n.label)}
          <li role="treeitem" aria-expanded={n.hasChildren ? n.open : undefined} aria-selected={selected === n}>
            <div class="row" class:sel={selected === n} style={`padding-left: ${n.depth * 14}px`}>
              <button class="twisty" onclick={() => toggle(n)} disabled={!n.hasChildren} aria-label={n.open ? "Collapse" : "Expand"}>{n.hasChildren ? (n.open ? "▾" : "▸") : ""}</button>
              <button class="name" onclick={() => select(n)}>{fullPath(n)}</button>
            </div>
            {#if n.open && n.children}{@render branch(n.children)}{/if}
          </li>
        {/each}
      </ul>
    {/snippet}
    {@render branch(roots)}
  </nav>

  <div class="values">
    {#if !selected}
      <p class="empty-state">Choose a key on the left.</p>
    {:else if key}
      <p class="path">{where}</p>
      {#if !key.exists}
        <p class="notice">This key no longer exists.</p>
      {:else}
        <div class="bar">
          <button class="btn small" disabled={!win.writable} onclick={() => (editing = { old: null, name: "", kind: 1, input: "" })}>New value</button>
          <button class="btn small" disabled={!win.writable} onclick={() => (newKey = "")}>New key</button>
          <button class="btn small danger" disabled={!win.writable || selected.depth === 0} onclick={() => selected && (confirmDelete = { what: `the key ${where} and everything under it`, change: "DeleteKey", loc: selected.loc })}>Delete key</button>
        </div>
        <table class="data-table">
          <thead><tr><th scope="col">Name</th><th scope="col">Type</th><th scope="col">Data</th><th scope="col"><span class="visually-hidden">Actions</span></th></tr></thead>
          <tbody>
            {#each key.values as v (v.name)}
              <tr>
                <td>{shownName(v)}</td>
                <td class="dim">{v.type_name}</td>
                <td class="data">{v.display}</td>
                <td class="acts">
                  <button class="btn small" disabled={!win.writable} onclick={() => (editing = { old: v.name, name: v.name, kind: v.kind, input: v.edit })}>Edit</button>
                  <button class="btn small danger" disabled={!win.writable} onclick={() => selected && (confirmDelete = { what: `the value ${shownName(v)}`, change: { DeleteValue: { name: v.name } }, loc: selected.loc })}>Delete</button>
                </td>
              </tr>
            {/each}
            {#if key.values.length === 0}<tr><td colspan="4" class="dim">No values.</td></tr>{/if}
          </tbody>
        </table>
        {#if key.modified}<p class="dim small">Last changed {new Date(key.modified * 1000).toLocaleString()}</p>{/if}
      {/if}

      {#if editing}
        <form class="notice" onsubmit={(e) => (e.preventDefault(), save())}>
          <h4>{editing.old === null ? "New value" : `Edit ${editing.old || "(Default)"}`}</h4>
          <label>Name <input class="field" bind:value={editing.name} placeholder="(Default) when empty" /></label>
          <label>Type
            <select class="field" bind:value={editing.kind} disabled={editing.old !== null && ![1, 2, 7, 4, 11, 3].includes(editing.kind)}>
              {#each TYPES as [k, label] (k)}<option value={k}>{label}</option>{/each}
            </select>
          </label>
          <label>Data
            {#if editing.kind === 7}
              <textarea class="field" rows="5" bind:value={editing.input}></textarea>
            {:else}
              <input class="field wide" bind:value={editing.input} placeholder={editing.kind === 4 || editing.kind === 11 ? "Decimal, or hex starting with 0x" : editing.kind === 3 ? "Hex bytes, e.g. 01 a0 ff" : ""} />
            {/if}
          </label>
          <div class="bar">
            <button class="btn primary" type="submit">Save</button>
            <button class="btn" type="button" onclick={() => (editing = null)}>Cancel</button>
          </div>
        </form>
      {/if}

      {#if newKey !== null}
        <form class="notice" onsubmit={(e) => (e.preventDefault(), selected && apply({ CreateKey: { name: newKey ?? "" } }, selected.loc, `Created key ${newKey}.`))}>
          <label>New key under {where} <input class="field wide" bind:value={newKey} /></label>
          <div class="bar">
            <button class="btn primary" type="submit" disabled={!newKey?.trim()}>Create</button>
            <button class="btn" type="button" onclick={() => (newKey = null)}>Cancel</button>
          </div>
        </form>
      {/if}

      {#if confirmDelete}
        <div class="notice bad" role="dialog" aria-label="Confirm delete">
          <p>Delete {confirmDelete.what}? The registry file is backed up first and the deletion can be undone.</p>
          <div class="bar">
            <button class="btn danger" onclick={() => confirmDelete && apply(confirmDelete.change, confirmDelete.loc, "Deleted.")}>Delete</button>
            <button class="btn" onclick={() => (confirmDelete = null)}>Cancel</button>
          </div>
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .split {
    display: grid;
    grid-template-columns: minmax(260px, 1fr) 2fr;
    gap: var(--space-5);
    min-height: 480px;
  }
  .tree {
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: var(--space-2);
    overflow: auto;
    max-height: calc(100vh - 360px);
    background: var(--surface);
  }
  .tree ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: flex;
    align-items: center;
    border-radius: var(--radius-sm);
  }
  .row.sel {
    background: var(--surface-2);
  }
  .twisty {
    width: 22px;
    background: none;
    border: 0;
    color: var(--text-2);
    cursor: pointer;
    padding: 0;
  }
  .name {
    background: none;
    border: 0;
    color: var(--text);
    cursor: pointer;
    padding: 3px 4px;
    text-align: left;
    white-space: nowrap;
  }
  .path {
    font-family: ui-monospace, monospace;
    font-size: var(--t-sm);
    overflow-wrap: anywhere;
    margin: 0 0 var(--space-2);
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: var(--space-2) 0;
  }
  .data {
    font-family: ui-monospace, monospace;
    font-size: var(--t-sm);
    overflow-wrap: anywhere;
  }
  .acts {
    white-space: nowrap;
    text-align: right;
  }
  .dim {
    color: var(--text-2);
  }
  .small {
    font-size: var(--t-sm);
  }
  form label {
    display: grid;
    gap: var(--space-1);
    margin: var(--space-2) 0;
  }
  .wide,
  textarea {
    width: 100%;
  }
  h4 {
    margin: 0 0 var(--space-2);
  }
</style>
