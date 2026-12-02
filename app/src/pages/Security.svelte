<!-- Security: set up, change or remove the lock. Setup has three steps:
     choose a PIN, scan the QR code with Google Authenticator and enter the
     code it shows, then write down the recovery codes (shown once). -->
<script lang="ts">
  import { app } from "../lib/state.svelte";
  import { inTauri } from "../lib/api";
  import { lockPairStart, lockPairFinish, lockChangePin, lockNewRecovery, lockDisable } from "../lib/lock";
  import type { Pairing } from "../types/generated/Pairing";
  import PageHead from "../components/PageHead.svelte";

  type Step = "idle" | "pin" | "scan" | "codes";
  let step = $state<Step>("idle");
  let pin = $state("");
  let pin2 = $state("");
  let code = $state("");
  let pairing = $state<Pairing | null>(null);
  let codes = $state<string[]>([]);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  let busy = $state(false);
  let showSecret = $state(false);
  /** Open sub-form: change PIN or turn off. */
  let form = $state<"pin" | "off" | null>(null);
  let offInput = $state("");

  const enabled = $derived(app.lock?.enabled ?? false);
  const PIN_RE = /^\d{6,12}$/;

  function reset() {
    step = "idle";
    pin = pin2 = code = offInput = "";
    pairing = null;
    error = null;
    form = null;
    showSecret = false;
  }

  async function run(f: () => Promise<void>) {
    busy = true;
    error = null;
    message = null;
    try {
      await f();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    busy = false;
  }

  function pinProblem(): string | null {
    if (!PIN_RE.test(pin)) return "The PIN must be 6 to 12 digits.";
    if (pin !== pin2) return "The two PINs are different.";
    return null;
  }

  const toScan = () =>
    run(async () => {
      const p = pinProblem();
      if (p) throw new Error(p);
      pairing = await lockPairStart();
      step = "scan";
    });

  const confirm = () =>
    run(async () => {
      codes = await lockPairFinish(code.trim(), pin);
      await app.refreshLock();
      step = "codes";
    });

  const changePin = () =>
    run(async () => {
      const p = pinProblem();
      if (p) throw new Error(p);
      await lockChangePin(pin);
      reset();
      message = "PIN changed.";
    });

  const newCodes = () =>
    run(async () => {
      codes = await lockNewRecovery();
      await app.refreshLock();
      step = "codes";
    });

  const turnOff = () =>
    run(async () => {
      await lockDisable(offInput.trim());
      await app.refreshLock();
      reset();
      message = "The lock is off. Fathom opens without a code.";
    });
</script>

<PageHead title="Security" sub="Lock Fathom so it asks for a code from Google Authenticator, or your PIN, before showing anything." />

{#if !inTauri()}<p class="notice">Preview: open with ?lock to see a locked Fathom (PIN 482913). Nothing is saved.</p>{/if}
{#if error}<p class="notice bad" role="alert">{error}</p>{/if}
{#if message}<p class="notice good" role="status">{message}</p>{/if}

{#if step === "codes"}
  <section class="notice good">
    <h2>Recovery codes</h2>
    <p>Each one unlocks Fathom once if you lose your phone and forget your PIN. Write them down or print them, and keep them somewhere other than the stick. They will not be shown again.</p>
    <ol class="codes">
      {#each codes as c (c)}<li><code>{c}</code></li>{/each}
    </ol>
    <button class="btn primary" onclick={reset}>I have written them down</button>
  </section>
{:else if step === "pin"}
  <section class="card">
    <h2>Step 1 of 3: choose a PIN</h2>
    <p class="dim">6 to 12 digits. The PIN unlocks Fathom when you do not have your phone, or when a PC's clock is wrong.</p>
    <label>PIN <input class="field" type="password" inputmode="numeric" autocomplete="new-password" bind:value={pin} /></label>
    <label>PIN again <input class="field" type="password" inputmode="numeric" autocomplete="new-password" bind:value={pin2} /></label>
    <div class="row">
      <button class="btn primary" onclick={toScan} disabled={busy}>Next</button>
      <button class="btn" onclick={reset}>Cancel</button>
    </div>
  </section>
{:else if step === "scan" && pairing}
  <section class="card">
    <h2>Step 2 of 3: add Fathom to Google Authenticator</h2>
    <ol class="how">
      <li>In Google Authenticator, tap <strong>+</strong>, then <strong>Scan a QR code</strong>.</li>
      <li>Scan this code. Fathom appears in the app with a 6-digit code that changes every 30 seconds.</li>
      <li>Enter the code it shows now.</li>
    </ol>
    <div class="qr" aria-label="QR code for Google Authenticator">{@html pairing.qr_svg}</div>
    <button class="linkish" onclick={() => (showSecret = !showSecret)}>{showSecret ? "Hide" : "Cannot scan? Show"} the setup key</button>
    {#if showSecret}<p class="secret"><code>{pairing.secret.match(/.{1,4}/g)?.join(" ")}</code><br /><span class="dim">In the app choose Enter a setup key, type this key, and pick Time based.</span></p>{/if}
    <label>Code from the app <input class="field code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" bind:value={code} /></label>
    <div class="row">
      <button class="btn primary" onclick={confirm} disabled={busy || code.replace(/\s/g, "").length !== 6}>Confirm and turn on the lock</button>
      <button class="btn" onclick={reset}>Cancel</button>
    </div>
  </section>
{:else if !enabled}
  <section>
    <p>The lock is off: Fathom opens without asking.</p>
    <p class="dim">
      With the lock on, Fathom asks before showing anything: on the stick (including the text summary) and in Fathom for
      Windows. A code from Google Authenticator or your PIN unlocks it; wrong guesses add a growing wait.
    </p>
    <button class="btn primary" onclick={() => (step = "pin")}>Set up the lock</button>
  </section>
{:else}
  <section>
    <p><span class="badge good">On</span> Fathom asks for a code from Google Authenticator or your PIN. {app.lock?.recovery_left ?? 0} recovery codes left.</p>
    {#if app.mode === "pro" && app.lock?.location}<p class="dim">Saved in {app.lock.location}</p>{/if}
    <div class="row">
      <button class="btn" onclick={() => app.lockNow()}>Lock now</button>
      <button class="btn" onclick={() => ((form = "pin"), (pin = pin2 = ""))}>Change PIN</button>
      <button class="btn" onclick={() => ((step = "pin"), (pin = pin2 = ""))}>Set up a new phone</button>
      <button class="btn" onclick={newCodes} disabled={busy}>New recovery codes</button>
      <button class="btn danger" onclick={() => ((form = "off"), (offInput = ""))}>Turn off the lock</button>
    </div>

    {#if form === "pin"}
      <div class="card">
        <label>New PIN <input class="field" type="password" inputmode="numeric" autocomplete="new-password" bind:value={pin} /></label>
        <label>New PIN again <input class="field" type="password" inputmode="numeric" autocomplete="new-password" bind:value={pin2} /></label>
        <div class="row">
          <button class="btn primary" onclick={changePin} disabled={busy}>Change PIN</button>
          <button class="btn" onclick={() => (form = null)}>Cancel</button>
        </div>
      </div>
    {:else if form === "off"}
      <div class="card">
        <label>To turn the lock off, enter a code from the app, your PIN or a recovery code
          <input class="field" type="password" autocomplete="off" bind:value={offInput} />
        </label>
        <div class="row">
          <button class="btn danger" onclick={turnOff} disabled={busy || !offInput.trim()}>Turn off the lock</button>
          <button class="btn" onclick={() => (form = null)}>Cancel</button>
        </div>
      </div>
    {/if}
  </section>
{/if}

<p class="dim note">
  The lock keeps people from using Fathom without you; it does not encrypt anything. Someone with the stick and
  another computer can still read the saved results on FATHOM-DATA, or delete Fathom\lock.json to remove the lock.
</p>

<style>
  section,
  .card {
    max-width: 640px;
    margin-bottom: var(--space-5);
  }
  .card {
    display: grid;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-5);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--surface);
    margin-top: var(--space-3);
  }
  h2 {
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
  }
  label {
    display: grid;
    gap: var(--space-1);
  }
  .field {
    max-width: 260px;
  }
  .code {
    font-size: var(--t-xl);
    letter-spacing: 0.2em;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .dim {
    color: var(--text-2);
  }
  .note {
    max-width: 70ch;
    margin-top: var(--space-6);
  }
  .how {
    margin: 0;
    padding-left: 1.2em;
  }
  .qr {
    background: #fff;
    padding: 8px;
    width: max-content;
    border-radius: var(--radius-sm);
    line-height: 0;
  }
  .linkish {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
    justify-self: start;
  }
  .secret code {
    font-size: var(--t-lg);
    letter-spacing: 0.08em;
  }
  .codes {
    columns: 2;
    font-size: var(--t-lg);
    margin: var(--space-3) 0;
  }
  .codes code {
    letter-spacing: 0.08em;
  }
</style>
