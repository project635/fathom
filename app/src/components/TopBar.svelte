<!-- Search, Easy/Pro, theme and power. Power actions need a second click to
     confirm, since a misclick would end the session. -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { power } from "../lib/api";

  let armed = $state<"reboot" | "poweroff" | null>(null);
  let powerError = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function press(action: "reboot" | "poweroff") {
    if (armed !== action) {
      armed = action;
      powerError = null;
      clearTimeout(timer);
      timer = setTimeout(() => (armed = null), 4000);
      return;
    }
    armed = null;
    power(action).catch((e) => (powerError = e instanceof Error ? e.message : String(e)));
  }
</script>

<header class="top">
  <button class="search" onclick={() => (app.searchOpen = true)} aria-keyshortcuts="Control+K">
    <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
      <circle cx="8.5" cy="8.5" r="5.5" fill="none" stroke="currentColor" stroke-width="1.8" />
      <path d="M13 13l4.5 4.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
    </svg>
    <span>Search hardware and pages</span>
    <kbd>Ctrl K</kbd>
  </button>

  <div class="seg" role="radiogroup" aria-label="Detail level">
    <button role="radio" aria-checked={app.mode === "easy"} onclick={() => app.setMode("easy")}>Easy</button>
    <button role="radio" aria-checked={app.mode === "pro"} onclick={() => app.setMode("pro")}>Pro</button>
  </div>

  <button class="icon" onclick={() => app.toggleTheme()} aria-label="Switch to {app.theme === 'dark' ? 'light' : 'dark'} theme" title="Theme">
    {#if app.theme === "dark"}
      <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><circle cx="10" cy="10" r="4" fill="currentColor" /><g stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M10 1.5v2M10 16.5v2M1.5 10h2M16.5 10h2M4 4l1.4 1.4M14.6 14.6L16 16M4 16l1.4-1.4M14.6 5.4L16 4" /></g></svg>
    {:else}
      <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M15.5 12.5A6.5 6.5 0 017.5 4.5a6.5 6.5 0 108 8z" fill="currentColor" /></svg>
    {/if}
  </button>

  {#if app.lock?.enabled}
    <button class="lockbtn" onclick={() => app.lockNow()} title="Lock Fathom now">Lock</button>
  {/if}
  {#if app.info?.kiosk}
    <div class="power">
      <button class:armed={armed === "reboot"} onclick={() => press("reboot")}>
        {armed === "reboot" ? "Click again to restart" : "Restart"}
      </button>
      <button class:armed={armed === "poweroff"} onclick={() => press("poweroff")}>
        {armed === "poweroff" ? "Click again to shut down" : "Shut down"}
      </button>
    </div>
  {/if}
  {#if powerError}<p class="err" role="alert">{powerError}</p>{/if}
</header>

<style>
  .lockbtn {
    padding: 6px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text);
    font-weight: 600;
    cursor: pointer;
  }
  .top {
    height: var(--topbar-h);
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-5);
    border-bottom: 1px solid var(--line);
  }
  .search {
    flex: 1;
    max-width: 520px;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 8px var(--space-3);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    color: var(--text-2);
    cursor: text;
    text-align: left;
  }
  .search span {
    flex: 1;
  }
  kbd {
    font: inherit;
    font-size: var(--t-xs);
    border: 1px solid var(--line);
    border-radius: 3px;
    padding: 0 5px;
  }
  .seg {
    display: inline-flex;
    margin-left: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .seg button {
    background: none;
    border: 0;
    padding: 7px 14px;
    cursor: pointer;
    font-size: var(--t-sm);
  }
  .seg button[aria-checked="true"] {
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 600;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    background: none;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    cursor: pointer;
  }
  .power {
    display: flex;
    gap: var(--space-2);
  }
  .power button {
    background: none;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 7px 12px;
    cursor: pointer;
    font-size: var(--t-sm);
  }
  .power button.armed {
    border-color: var(--bad);
    color: var(--bad);
    font-weight: 600;
  }
  .err {
    position: absolute;
    top: calc(var(--topbar-h) + 6px);
    right: var(--space-5);
    margin: 0;
    padding: var(--space-2) var(--space-3);
    background: var(--surface);
    border: 1px solid var(--bad);
    border-radius: var(--radius-md);
    font-size: var(--t-sm);
  }
</style>
