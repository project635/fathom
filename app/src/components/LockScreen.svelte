<!-- Shown instead of everything else while Fathom is locked. Takes a code
     from Google Authenticator, the PIN or a recovery code. On the stick it
     also offers Restart and Shut down, so nobody is stuck at this screen. -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { app } from "../lib/state.svelte";
  import { power } from "../lib/api";
  import { lockUnlock } from "../lib/lock";
  import type { LockStatus } from "../types/generated/LockStatus";

  let { status, onunlock }: { status: LockStatus; onunlock: (note: string | null) => void } = $props();

  let input = $state("");
  let message = $state<string | null>(null);
  let busy = $state(false);
  let wait = $state(0);
  let field: HTMLInputElement | undefined = $state();
  let timer: ReturnType<typeof setInterval> | undefined;

  function countdown(secs: number) {
    wait = secs;
    clearInterval(timer);
    if (secs > 0) {
      timer = setInterval(() => {
        wait = Math.max(0, wait - 1);
        if (wait === 0) {
          clearInterval(timer);
          message = null;
          setTimeout(() => field?.focus(), 0);
        }
      }, 1000);
    }
  }
  $effect(() => {
    countdown(status.wait_secs);
    field?.focus();
  });
  onDestroy(() => clearInterval(timer));

  async function submit(e: Event) {
    e.preventDefault();
    if (!input.trim() || busy || wait > 0) return;
    busy = true;
    try {
      const r = await lockUnlock(input.trim());
      input = "";
      if (r.ok) {
        onunlock(r.message);
      } else {
        message = r.message;
        countdown(r.wait_secs);
      }
    } catch (err) {
      message = err instanceof Error ? err.message : String(err);
    }
    busy = false;
    setTimeout(() => field?.focus(), 0);
  }
</script>

<div class="lock" role="dialog" aria-modal="true" aria-labelledby="lock-title">
  <form class="card" onsubmit={submit}>
    <svg viewBox="0 0 24 24" width="40" height="40" aria-hidden="true" class="icon">
      <rect x="5" y="10" width="14" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.8" />
      <path d="M8 10V7a4 4 0 018 0v3" fill="none" stroke="currentColor" stroke-width="1.8" />
    </svg>
    <h1 id="lock-title">Fathom is locked</h1>
    {#if status.damaged}
      <p class="msg bad">The lock settings cannot be read, so Fathom stays locked. To remove the lock, delete {status.location ?? "Fathom\\lock.json"} on another computer.</p>
    {:else}
      <label for="unlock">Enter the code from Google Authenticator, your PIN, or a recovery code.</label>
      <input
        id="unlock"
        bind:this={field}
        bind:value={input}
        class="field"
        type="password"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
        disabled={wait > 0}
      />
      <button class="btn primary" type="submit" disabled={busy || wait > 0 || !input.trim()}>
        {wait > 0 ? `Wait ${wait} s` : busy ? "Checking…" : "Unlock"}
      </button>
      {#if message}<p class="msg bad" role="alert">{message}</p>{/if}
    {/if}
    {#if app.info?.kiosk}
      <div class="power">
        <button type="button" class="btn small" onclick={() => power("reboot")}>Restart</button>
        <button type="button" class="btn small" onclick={() => power("poweroff")}>Shut down</button>
      </div>
    {/if}
  </form>
</div>

<style>
  .lock {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    place-items: center;
    background: var(--bg);
  }
  .card {
    width: min(440px, 92vw);
    display: grid;
    gap: var(--space-3);
    padding: var(--space-6);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--surface);
    text-align: center;
  }
  .icon {
    justify-self: center;
    color: var(--accent);
  }
  h1 {
    font-family: var(--font-display);
    font-size: var(--t-2xl);
    font-weight: 500;
  }
  label {
    color: var(--text-2);
  }
  .field {
    font-size: var(--t-xl);
    text-align: center;
    letter-spacing: 0.15em;
    padding: 10px;
  }
  .msg {
    margin: 0;
  }
  .bad {
    color: var(--bad);
    font-weight: 600;
  }
  .power {
    display: flex;
    justify-content: center;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
</style>
