<!-- Terminal cheat sheet: a side panel beside the terminal. Clicking a command
     types it at the prompt without running it, so {PLACEHOLDERS} can be
     replaced first. The commands come from fathom-core's cheatsheet.json,
     the same file the boot test runs on the real image. "Your drives" lists
     what is open right now, with one-click cd. -->
<script lang="ts">
  import sheetJson from "../../../crates/fathom-core/src/offline/cheatsheet.json";
  import type { Disk } from "../types/generated/Disk";
  import { drivesList, errText, size } from "../lib/tools";

  interface Item {
    cmd: string;
    what: string;
  }
  interface Section {
    id: string;
    title: string;
    note?: string;
    items: Item[];
  }
  const sheet = sheetJson as unknown as { sections: Section[]; tips: string[] };

  let { ontype, onclose }: { ontype: (text: string) => void; onclose: () => void } = $props();

  // FATHOM-DATA's folder on the stick (image/rootfs/usr/lib/fathom/data-partition.sh).
  const DATA = "/var/lib/fathom/data";

  interface OpenDrive {
    name: string;
    title: string;
    path: string;
    writable: boolean;
    size: number;
  }
  let drives = $state<OpenDrive[]>([]);
  let drivesError = $state<string | null>(null);
  let filter = $state("");

  /** Partitions of this PC open right now (the stick's own are left out). */
  async function refresh() {
    drivesError = null;
    try {
      const disks: Disk[] = await drivesList();
      drives = disks
        .filter((d) => !d.is_stick)
        .flatMap((d) =>
          d.partitions
            .filter((p) => p.mount)
            .map((p) => ({
              name: p.name,
              title: p.windows ? `${p.windows}${p.label ? ` (${p.label})` : ""}` : p.label || p.part_label || p.name,
              path: p.mount!,
              writable: p.writable,
              size: p.size,
            })),
        );
    } catch (e) {
      drivesError = errText(e);
    }
  }
  refresh();

  /** "cp -v {FILE} x" → parts for display, placeholders marked. */
  function parts(cmd: string): { text: string; ph: boolean }[] {
    return cmd.split(/(\{[A-Z_]+\})/).filter(Boolean).map((t) => {
      const m = /^\{([A-Z_]+)\}$/.exec(t);
      return m ? { text: m[1], ph: true } : { text: t, ph: false };
    });
  }
  /** What gets typed: placeholders become their bare names. */
  const typed = (cmd: string) => cmd.replace(/\{([A-Z_]+)\}/g, "$1");
  const quote = (p: string) => `"${p.replace(/(["\\$`])/g, "\\$1")}"`;

  const q = $derived(filter.trim().toLowerCase());
  const sections = $derived(
    q
      ? sheet.sections
          .map((s) => ({ ...s, items: s.items.filter((i) => `${s.title} ${i.cmd} ${i.what}`.toLowerCase().includes(q)) }))
          .filter((s) => s.items.length)
      : sheet.sections,
  );
</script>

<aside class="sheet" aria-label="Terminal cheat sheet">
  <header>
    <h2>Cheat sheet</h2>
    <button class="btn small" onclick={onclose} aria-label="Close cheat sheet (F1)">Close</button>
  </header>
  <p class="how">
    Click a command to type it at the prompt. Nothing runs until you press Enter. Replace the <span class="ph">HIGHLIGHTED</span> words
    first.
  </p>
  <input class="field" type="search" placeholder="Filter: copy, find, space…" bind:value={filter} aria-label="Filter commands" />

  <div class="scroll">
    {#if !q}
      <section>
        <div class="row-head">
          <h3>Your drives</h3>
          <button class="btn small" onclick={refresh}>Refresh</button>
        </div>
        {#if drivesError}<p class="note bad">{drivesError}</p>{/if}
        {#if drives.length === 0 && !drivesError}
          <p class="note">No partition of this PC is open. Open one on the Drives page, then Refresh.</p>
        {/if}
        <ul>
          {#each drives as d, i (i)}
            <li>
              <button class="cmd" onclick={() => ontype(`cd ${quote(d.path)}`)} title="Type: cd {d.path}">
                <span class="drive">{d.title}, {size(d.size)}, {d.writable ? "changes allowed" : "read-only"}</span>
                <code>cd {quote(d.path)}</code>
              </button>
            </li>
          {/each}
          <li>
            <button class="cmd" onclick={() => ontype(`cd ${DATA}`)} title="Type: cd {DATA}">
              <span class="drive">FATHOM-DATA on this stick: save copies here</span>
              <code>cd {DATA}</code>
            </button>
          </li>
        </ul>
      </section>
    {/if}

    {#each sections as s (s.id)}
      <section>
        <h3>{s.title}</h3>
        {#if s.note && !q}<p class="note">{s.note}</p>{/if}
        <ul>
          {#each s.items as it, i (i)}
            <li>
              <button class="cmd" onclick={() => ontype(typed(it.cmd))} title="Type: {typed(it.cmd)}">
                <code>{#each parts(it.cmd) as p, j (j)}{#if p.ph}<span class="ph">{p.text}</span>{:else}{p.text}{/if}{/each}</code>
                <span class="what">{it.what}</span>
              </button>
            </li>
          {/each}
        </ul>
      </section>
    {:else}
      <p class="note">No command matches “{filter}”.</p>
    {/each}

    {#if !q}
      <section>
        <h3>Tips</h3>
        <ul class="tips">
          {#each sheet.tips as t, i (i)}<li>{t}</li>{/each}
        </ul>
      </section>
    {/if}
  </div>
</aside>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-height: 0;
    height: 100%;
    padding: var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--surface);
    color: var(--text);
  }
  header,
  .row-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }
  h2 {
    margin: 0;
    font-size: var(--t-lg);
  }
  h3 {
    margin: 0 0 var(--space-1);
    font-size: var(--t-md);
    color: var(--text);
  }
  .how,
  .note {
    margin: 0;
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .note {
    margin-bottom: var(--space-2);
  }
  .note.bad {
    color: var(--bad);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-right: var(--space-1);
  }
  section {
    margin-bottom: var(--space-4);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 4px;
  }
  .cmd {
    display: grid;
    gap: 2px;
    width: 100%;
    text-align: left;
    padding: 6px 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--text);
    cursor: pointer;
    font: inherit;
  }
  .cmd:hover {
    border-color: var(--accent);
  }
  .cmd:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  code {
    font-family: ui-monospace, "DejaVu Sans Mono", monospace;
    font-size: var(--t-sm);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .what,
  .drive {
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .ph {
    color: var(--accent);
    font-weight: 700;
  }
  .tips {
    list-style: disc;
    padding-left: 1.2em;
    font-size: var(--t-sm);
    color: var(--text);
  }
</style>
