<!-- Hivewright tweaks on the offline Windows. Machine-wide tweaks apply once;
     per-user tweaks apply to the user chosen, or to every user. Easy mode
     shows the common tweaks; Pro shows the whole catalog. High-risk tweaks
     ask before they turn on. Changes take effect when Windows next starts. -->
<script lang="ts">
  import { app } from "../../lib/state.svelte";
  import { hwTweaks, hwTweakApply, hwAdminStatus, hwAdminSet, errText, type OpenWindows, type TweakList, type AdminAccount } from "../../lib/tools";
  import type { TweakView } from "../../types/generated/TweakView";
  import type { TweakAction } from "../../types/generated/TweakAction";

  let { win }: { win: OpenWindows } = $props();

  const users = $derived(win.info.users.filter((u) => u.has_hive));
  /** The user whose settings are shown and changed. */
  let user = $state<string | null>(null);
  /** Per-user tweaks go to every user instead. */
  let everyone = $state(false);
  let list = $state<TweakList | null>(null);
  let error = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let message = $state<string | null>(null);
  let query = $state("");
  let confirm = $state<{ t: TweakView; action: TweakAction } | null>(null);
  /** Built-in Administrator account (its own card, not a catalog tweak). */
  let admin = $state<AdminAccount | null>(null);
  /** Enabling the admin account asks first (it can weaken security).*/
  let adminConfirm = $state(false);
  /** Typed values of value tweaks. */
  let typed = $state<Record<string, Record<string, string>>>({});

  $effect(() => {
    if (user == null && users.length) user = users[0].sid;
  });

  async function load() {
    try {
      list = await hwTweaks(user);
      typed = Object.fromEntries(list.tweaks.filter((t) => t.tweak.kind === "value").map((t) => [t.tweak.id, { ...t.values } as Record<string, string>]));
      error = null;
    } catch (e) {
      error = errText(e);
    }
  }
  $effect(() => {
    user;
    void load();
  });

  async function loadAdmin() {
    try {
      admin = await hwAdminStatus();
    } catch (e) {
      error = errText(e);
    }
  }
  $effect(() => {
    void loadAdmin();
  });

  /** Turn the built-in Administrator account on or off. */
  async function setAdmin(enable: boolean) {
    adminConfirm = false;
    busy = "admin";
    message = null;
    error = null;
    try {
      const id = await hwAdminSet(enable);
      await loadAdmin();
      message = enable
        ? `Built-in Administrator enabled${id ? "" : " (it was already on)"}. It takes effect when Windows next starts. If this account has no password, anyone who boots this PC can sign in as a full administrator — set one after you sign in.`
        : "Built-in Administrator disabled. It takes effect when Windows next starts.";
    } catch (e) {
      error = errText(e);
    }
    busy = null;
  }

  const shown = $derived.by(() => {
    if (!list) return [];
    const q = query.trim().toLowerCase();
    return list.tweaks.filter(
      (t) =>
        (app.mode === "pro" || t.tweak.common) &&
        (!q || `${t.tweak.name} ${t.tweak.description} ${t.tweak.category}`.toLowerCase().includes(q)),
    );
  });
  const byCategory = $derived(
    (list?.categories ?? []).map((c) => ({ c, items: shown.filter((t) => t.tweak.category === c) })).filter((g) => g.items.length),
  );

  const userName = (sid: string | null) => users.find((u) => u.sid === sid)?.name ?? "";
  const targets = (t: TweakView) => (t.touches_user ? (everyone ? users.map((u) => u.sid) : user ? [user] : []) : []);
  const scope = (t: TweakView) =>
    t.touches_user && t.touches_machine
      ? `the whole PC and ${everyone ? "every user" : userName(user)}`
      : t.touches_user
        ? everyone
          ? "every user"
          : userName(user)
        : "the whole PC";

  function ask(t: TweakView, action: TweakAction) {
    if (action === "On" && t.confirm_text) confirm = { t, action };
    else void run(t, action);
  }

  async function run(t: TweakView, action: TweakAction) {
    confirm = null;
    busy = t.tweak.id;
    message = null;
    error = null;
    try {
      const id = await hwTweakApply(t.tweak.id, action, targets(t));
      message = id
        ? `"${t.tweak.name}" changed for ${scope(t)}. It takes effect when Windows next starts; undo it from the Undo Center.`
        : `"${t.tweak.name}" was already set that way for ${scope(t)}.`;
      await load();
    } catch (e) {
      error = errText(e);
    }
    busy = null;
  }
</script>

<div class="bar">
  {#if users.length}
    <label>
      Settings of
      <select class="field" bind:value={user} disabled={everyone}>
        {#each users as u (u.sid)}<option value={u.sid}>{u.name}</option>{/each}
      </select>
    </label>
    <label class="check"><input type="checkbox" bind:checked={everyone} /> Apply per-user tweaks to every user</label>
  {/if}
  <input class="field search" type="search" placeholder="Search tweaks" bind:value={query} aria-label="Search tweaks" />
</div>
<p class="dim">
  {app.mode === "pro" ? "All tweaks." : "Common tweaks; Pro mode shows the whole catalog."}
  Each is marked <em>whole PC</em> or <em>per user</em>. Changes take effect when Windows next starts.
</p>

{#if error}<p class="notice bad" role="alert">{error}</p>{/if}
{#if message}<p class="notice good" role="status">{message}</p>{/if}

{#if admin}
  <section>
    <h3>Accounts</h3>
    <div class="tweak">
      <div class="text">
        <div class="name">
          Built-in Administrator account
          <span class="badge dim">whole PC</span>
          {#if admin.enabled}<span class="badge warn">enabled</span>{/if}
        </div>
        <p class="desc">
          Windows keeps the built-in "{admin.name}" administrator turned off by default. Turning it on lets you sign in
          with it the next time Windows starts.
        </p>
        {#if adminConfirm}
          <p class="admin-warn">
            If this account has no password, anyone who can boot this PC can sign in as a full administrator. Set a
            password after you sign in (or use PWRico). The change is backed up and can be undone from the Undo Center.
          </p>
        {/if}
      </div>
      <div class="control">
        {#if !admin.present}
          <span class="state">Not found</span>
        {:else if adminConfirm}
          <div class="row">
            <button class="btn small primary" disabled={!win.writable || busy != null} onclick={() => setAdmin(true)}>Enable anyway</button>
            <button class="btn small" onclick={() => (adminConfirm = false)}>Cancel</button>
          </div>
        {:else}
          <button
            class="switch"
            role="switch"
            aria-checked={admin.enabled}
            aria-label="Built-in Administrator account"
            disabled={!win.writable || busy != null}
            onclick={() => (admin && admin.enabled ? setAdmin(false) : (adminConfirm = true))}
          ><span></span></button>
          <span class="state">{busy === "admin" ? "Saving…" : admin.enabled ? "On" : "Off"}</span>
        {/if}
      </div>
    </div>
    {#if !win.writable}<p class="details">Open this Windows with changes allowed (Drives → Allow changes) to change this.</p>{/if}
  </section>
{/if}

{#if !list}
  <p class="empty-state">Reading settings…</p>
{:else}
  {#each byCategory as g (g.c)}
    <section>
      <h3>{g.c}</h3>
      {#each g.items as t (t.tweak.id)}
        {@const tw = t.tweak}
        <div class="tweak" class:unsupported={!t.supported}>
          <div class="text">
            <div class="name">
              {tw.name}
              <span class="badge dim">{t.touches_user ? (t.touches_machine ? "whole PC + per user" : "per user") : "whole PC"}</span>
              {#if tw.risk === "high"}<span class="badge bad">high risk</span>{:else if tw.risk === "medium"}<span class="badge warn">medium risk</span>{/if}
            </div>
            <p class="desc">{tw.description}</p>
            {#if app.mode === "pro" && tw.details}<p class="details">{tw.details}</p>{/if}
            {#if !t.supported}<p class="details">{t.edition_note ?? "Does not apply to this version of Windows."}</p>{/if}
          </div>
          <div class="control">
            {#if tw.kind === "toggle"}
              {@const on = t.on ?? false}
              <button
                class="switch"
                role="switch"
                aria-checked={on}
                aria-label={tw.name}
                disabled={!win.writable || !t.supported || busy != null}
                onclick={() => ask(t, on ? "Off" : "On")}
              ><span></span></button>
              <span class="state">{busy === tw.id ? "Saving…" : on ? "On" : "Off"}</span>
            {:else}
              <div class="values">
                {#each tw.variables as v (v.id)}
                  <label>
                    {v.label}
                    <input class="field" bind:value={typed[tw.id][v.id]} inputmode={v.type === "int" ? "numeric" : "text"} disabled={!win.writable || !t.supported} />
                    {#if v.unit}<span class="dim">{v.unit}</span>{/if}
                  </label>
                {/each}
                <div class="row">
                  <button class="btn small primary" disabled={!win.writable || !t.supported || busy != null} onclick={() => ask(t, { Apply: { ...typed[tw.id] } })}>Apply</button>
                  {#if tw.reset.length}<button class="btn small" disabled={!win.writable || !t.supported || busy != null} onclick={() => ask(t, "Reset")}>Reset to Windows default</button>{/if}
                </div>
              </div>
            {/if}
          </div>
        </div>
      {/each}
    </section>
  {/each}
  {#if byCategory.length === 0}<p class="empty-state">No tweak matches "{query}".</p>{/if}
{/if}

{#if confirm}
  <div class="notice modal" role="dialog" aria-label="Confirm tweak">
    <p>{confirm.t.confirm_text}</p>
    <div class="row">
      <button class="btn primary" onclick={() => confirm && run(confirm.t, confirm.action)}>Turn on for {scope(confirm.t)}</button>
      <button class="btn" onclick={() => (confirm = null)}>Cancel</button>
    </div>
  </div>
{/if}

<style>
  .admin-warn {
    margin: 4px 0 0;
    color: var(--text);
    font-size: var(--t-sm);
    border-left: 3px solid var(--warn, #b8860b);
    padding-left: 8px;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-4);
    margin-bottom: var(--space-2);
  }
  .check {
    display: flex;
    gap: var(--space-2);
    align-items: center;
  }
  .search {
    margin-left: auto;
    min-width: 240px;
  }
  .dim {
    color: var(--text-2);
  }
  section {
    margin: var(--space-5) 0;
    max-width: 1000px;
  }
  h3 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
    margin-bottom: var(--space-2);
  }
  .tweak {
    display: flex;
    justify-content: space-between;
    gap: var(--space-5);
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .tweak.unsupported {
    opacity: 0.6;
  }
  .name {
    font-weight: 600;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }
  .desc {
    margin: var(--space-1) 0 0;
    color: var(--text-2);
  }
  .details {
    margin: var(--space-1) 0 0;
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .control {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    flex: none;
  }
  .state {
    min-width: 4ch;
    color: var(--text-2);
  }
  .switch {
    width: 46px;
    height: 26px;
    border-radius: 13px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    position: relative;
    cursor: pointer;
    padding: 0;
  }
  .switch span {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--text-2);
    transition: left 0.15s;
  }
  .switch[aria-checked="true"] {
    background: var(--accent);
    border-color: var(--accent);
  }
  .switch[aria-checked="true"] span {
    left: 23px;
    background: var(--accent-ink);
  }
  .switch:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .values {
    display: grid;
    gap: var(--space-2);
  }
  .values label {
    display: flex;
    gap: var(--space-2);
    align-items: center;
  }
  .values input {
    width: 12ch;
  }
  .row {
    display: flex;
    gap: var(--space-2);
  }
  .modal {
    position: fixed;
    left: 50%;
    top: 30%;
    transform: translateX(-50%);
    z-index: 20;
    box-shadow: 0 10px 40px rgb(0 0 0 / 0.4);
    max-width: 60ch;
  }
</style>
