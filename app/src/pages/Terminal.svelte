<!-- Terminal: root shells on this PC's drives (stick only). Stays mounted
     while Fathom runs, so shells keep going when you switch pages. Drives
     opens one in a partition's folder ("Open in terminal"). The cheat sheet
     (button or F1) sits beside the terminal and types commands into it. -->
<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { Terminal as XTerm } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { app } from "../lib/state.svelte";
  import { inTauri } from "../lib/api";
  import { onTerm, termClose, termOpen, termResize, termWrite, errText } from "../lib/tools";
  import PageHead from "../components/PageHead.svelte";
  import CheatSheet from "../components/CheatSheet.svelte";

  let { active }: { active: boolean } = $props();

  interface Tab {
    id: number;
    title: string;
    term: XTerm;
    fit: FitAddon;
    el: HTMLDivElement | null;
    exited: boolean;
  }
  let tabs = $state<Tab[]>([]);
  let current = $state<number | null>(null);
  let error = $state<string | null>(null);
  let unlisten: (() => void) | null = null;
  let sheetOpen = $state(false);

  const dark = $derived(app.theme === "dark");
  const theme = () =>
    dark
      ? { background: "#0b1a26", foreground: "#e8eff3", cursor: "#e0569a", selectionBackground: "#2b5068" }
      : { background: "#ffffff", foreground: "#0f2a3a", cursor: "#a8215f", selectionBackground: "#b9cad3" };

  onTerm(
    (id, bytes) => tabs.find((t) => t.id === id)?.term.write(bytes),
    (id) => {
      const t = tabs.find((x) => x.id === id);
      if (t) {
        t.exited = true;
        t.term.write("\r\n\x1b[2m[The shell has ended. Close this tab or open a new terminal.]\x1b[0m\r\n");
      }
    },
  ).then((u) => (unlisten = u));

  async function open(cwd: string | null) {
    error = null;
    try {
      const id = await termOpen(cwd);
      // lineHeight > 1: xterm clips each row (overflow hidden) to a height
      // rounded from the font's line box. At some screen scales that comes out
      // a fraction of a pixel short and cuts off the bottom pixel row, which is
      // where underscores are drawn. The extra 15% keeps them inside the row.
      const term = new XTerm({
        fontFamily: "ui-monospace, 'DejaVu Sans Mono', monospace",
        fontSize: 14,
        lineHeight: 1.15,
        cursorBlink: true,
        theme: theme(),
      });
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.onData((d) => void termWrite(id, d));
      // F1 toggles the cheat sheet instead of reaching the shell.
      term.attachCustomKeyEventHandler((e) => {
        if (e.key !== "F1") return true;
        if (e.type === "keydown") {
          e.preventDefault();
          sheetOpen = !sheetOpen;
        }
        return false;
      });
      term.onResize(({ cols, rows }) => void termResize(id, cols, rows));
      tabs.push({ id, title: cwd ? cwd.split("/").pop() || cwd : "root", term, fit, el: null, exited: false });
      current = id;
      await tick();
      const t = tabs.find((x) => x.id === id)!;
      if (t.el) {
        term.open(t.el);
        fit.fit();
        term.focus();
      }
    } catch (e) {
      error = errText(e);
    }
  }

  function close(id: number) {
    const t = tabs.find((x) => x.id === id);
    if (!t) return;
    void termClose(id);
    t.term.dispose();
    tabs = tabs.filter((x) => x.id !== id);
    current = tabs.at(-1)?.id ?? null;
  }

  /** Cheat sheet click: type the text at the prompt of the terminal on
   *  screen (opening one if needed), without pressing Enter. */
  async function typeIn(text: string) {
    let t = tabs.find((x) => x.id === current && !x.exited);
    if (!t) {
      await open(null);
      t = tabs.find((x) => x.id === current);
    }
    if (!t) return;
    await termWrite(t.id, text);
    t.term.focus();
  }

  // F1 anywhere on the Terminal page (the terminal itself handles its own).
  function onKey(e: KeyboardEvent) {
    if (!active || e.key !== "F1" || (e.target as HTMLElement | null)?.closest?.(".xterm")) return;
    e.preventDefault();
    sheetOpen = !sheetOpen;
  }
  // The panel changes the terminal's width: refit.
  $effect(() => {
    sheetOpen;
    const t = tabs.find((x) => x.id === current);
    if (active && t) tick().then(() => t.fit.fit());
  });

  // Drives asked for a terminal in a partition's folder.
  $effect(() => {
    const at = app.openTerminalAt;
    if (active && at) {
      app.openTerminalAt = null;
      void open(at);
    }
  });
  // First visit: one terminal.
  $effect(() => {
    if (active && tabs.length === 0 && !app.openTerminalAt && !error) void open(null);
  });
  // Refit when shown, switched or resized; follow the theme.
  $effect(() => {
    if (!active) return;
    const t = tabs.find((x) => x.id === current);
    if (!t) return;
    tick().then(() => {
      t.fit.fit();
      t.term.focus();
    });
    const onResize = () => t.fit.fit();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });
  $effect(() => {
    const th = theme();
    for (const t of tabs) t.term.options.theme = th;
  });

  onDestroy(() => {
    unlisten?.();
    for (const t of tabs) {
      void termClose(t.id);
      t.term.dispose();
    }
  });
</script>

<svelte:window onkeydown={onKey} />

<PageHead title="Terminal" sub="A root shell with full rights over this PC's drives. Drives opens one in a partition's folder." />

{#if !inTauri()}<p class="notice">Preview: no shell runs in the browser; typing is echoed.</p>{/if}
{#if error}<p class="notice bad" role="alert">{error}</p>{/if}

<div class="tabs" role="tablist" aria-label="Terminals">
  {#each tabs as t (t.id)}
    <div class="tab" class:on={t.id === current}>
      <button role="tab" aria-selected={t.id === current} onclick={() => (current = t.id)}>{t.title}{t.exited ? " (ended)" : ""}</button>
      <button class="x" aria-label={`Close terminal ${t.title}`} onclick={() => close(t.id)}>×</button>
    </div>
  {/each}
  <button class="btn small" onclick={() => open(null)}>New terminal</button>
  <button class="btn small sheet-btn" aria-expanded={sheetOpen} onclick={() => (sheetOpen = !sheetOpen)}>
    {sheetOpen ? "Hide cheat sheet" : "Cheat sheet"} (F1)
  </button>
</div>

<div class="work" class:with-sheet={sheetOpen}>
  <div class="screens">
    {#each tabs as t (t.id)}
      <div class="screen" hidden={t.id !== current} bind:this={t.el}></div>
    {/each}
    {#if tabs.length === 0}<p class="empty-state">No terminal open.</p>{/if}
  </div>
  {#if sheetOpen}
    <CheatSheet ontype={(text) => void typeIn(text)} onclose={() => (sheetOpen = false)} />
  {/if}
</div>

<style>
  .tabs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
  }
  .tab {
    display: flex;
    align-items: center;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
  }
  .tab.on {
    border-color: var(--accent);
  }
  .tab button {
    background: none;
    border: 0;
    padding: 4px 10px;
    cursor: pointer;
    color: var(--text);
  }
  .tab .x {
    padding: 4px 8px;
    color: var(--text-2);
  }
  .sheet-btn {
    margin-left: auto;
  }
  .work {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
    height: calc(100vh - var(--topbar-h) - var(--strip-h) - 260px);
    min-height: 320px;
  }
  .work.with-sheet {
    grid-template-columns: minmax(0, 1fr) minmax(300px, 400px);
  }
  .screens {
    height: 100%;
    min-height: 0;
  }
  .screen {
    height: 100%;
    padding: var(--space-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--surface);
  }
</style>
