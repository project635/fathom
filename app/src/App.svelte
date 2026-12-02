<script lang="ts">
  import { app } from "./lib/state.svelte";
  import { pageById } from "./lib/pages";
  import { boardFields } from "./lib/fields";
  import { forPage } from "./lib/insights";
  import Rail from "./components/Rail.svelte";
  import TopBar from "./components/TopBar.svelte";
  import Strip from "./components/Strip.svelte";
  import Search from "./components/Search.svelte";
  import Overview from "./pages/Overview.svelte";
  import Cpu from "./pages/Cpu.svelte";
  import Simple from "./pages/Simple.svelte";
  import Planned from "./pages/Planned.svelte";
  import Memory from "./pages/Memory.svelte";
  import Graphics from "./pages/Graphics.svelte";
  import Storage from "./pages/Storage.svelte";
  import Displays from "./pages/Displays.svelte";
  import Network from "./pages/Network.svelte";
  import Devices from "./pages/Devices.svelte";
  import Power from "./pages/Power.svelte";
  import Sensors from "./pages/Sensors.svelte";
  import Insights from "./pages/Insights.svelte";
  import Benchmarks from "./pages/Benchmarks.svelte";
  import Stability from "./pages/Stability.svelte";
  import Reports from "./pages/Reports.svelte";
  import Results from "./pages/Results.svelte";
  import LockScreen from "./components/LockScreen.svelte";
  import Security from "./pages/Security.svelte";
  import Drives from "./pages/Drives.svelte";
  import Terminal from "./pages/Terminal.svelte";
  import Hivewright from "./pages/Hivewright.svelte";
  import HivewrightLauncher from "./pages/HivewrightLauncher.svelte";

  // Starts live sensors on the stick (the status strip shows them everywhere)
  // and in Fathom for Windows reading this PC; a saved record shows its own readings.
  app.start();

  // Theme lives on <html> so every token switches at once.
  $effect(() => {
    document.documentElement.dataset.theme = app.theme;
  });

  function onKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      app.searchOpen = !app.searchOpen;
    }
  }

  const page = $derived(pageById(app.page));
  // Viewer banner: which saved record is on screen.
  const recordPc = $derived.by(() => {
    const sys = app.snapshot?.system;
    const label = [sys?.manufacturer, sys?.product].filter(Boolean).join(" ");
    return app.record?.pc || label || "this PC";
  });
  const recordDate = $derived(
    app.snapshot ? new Date(app.snapshot.collected_at).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" }) : "",
  );
  let main: HTMLElement | undefined = $state();
  // New page starts at the top.
  $effect(() => {
    app.page;
    main?.scrollTo(0, 0);
  });
</script>

<svelte:window onkeydown={onKey} />

{#if app.lock && app.locked}
  <LockScreen status={app.lock} onunlock={(note) => app.unlocked(note)} />
{:else if app.lock}
<div class="shell">
  <Rail />
  <div class="col">
    <TopBar />
    {#if app.lockNote}
      <div class="banner" role="status">
        <span>{app.lockNote}</span>
        <button class="dismiss" onclick={() => (app.lockNote = null)}>Dismiss</button>
      </div>
    {:else if app.spaceLow && app.space}
      <div class="banner" role="status">
        The stick is nearly full: {(app.space.free / 1024 ** 3).toFixed(1)} GB free on FATHOM-DATA. Plug it into a Windows PC and open
        Fathom.exe from the stick, then use Saved results to move results off it.
      </div>
    {:else if app.snapshot?.source === "sample" && !app.viewer}
      <div class="banner" role="status">
        Sample data. This is not your computer. Boot Fathom from the USB stick to read real hardware.
      </div>
    {:else if app.viewer && app.snapshot && app.page !== "results" && (app.record || !app.live)}
      <div class="banner record" role="status">
        <span>
          Saved hardware record of <strong>{recordPc}</strong>, {recordDate}. These are the readings the stick took, not this PC live.
        </span>
        <span class="actions">
          {#if app.live}<button onclick={() => void app.showLive()}>Back to this PC</button>{/if}
          <button onclick={() => app.go("results")}>Open another</button>
        </span>
      </div>
    {/if}
    <main bind:this={main}>
      <!-- A page that fails to render says so (instead of leaving the previous
           page on screen); switching page starts it fresh. -->
      {#key `${app.page}|${app.record?.id ?? ""}`}
        <svelte:boundary onerror={(e) => console.error("page failed:", e)}>
      {#if app.error}
        <div class="state">
          <h1>Fathom could not read this machine</h1>
          <p>{app.error}</p>
          <button onclick={() => app.load()}>Try again</button>
        </div>
      {:else if app.page === "results"}
        <Results />
      {:else if app.page === "security"}
        <Security />
      {:else if app.page === "drives"}
        <Drives />
      {:else if app.page === "hivewright"}
        {#if app.viewer}<HivewrightLauncher />{:else}<Hivewright />{/if}
      {:else if app.page === "terminal"}
        <!-- The terminal below stays mounted so shells survive page changes. -->
      {:else if app.viewer && !app.snapshot && app.page === "benchmarks"}
        <Benchmarks />
      {:else if app.viewer && !app.snapshot && app.page === "stability"}
        <Stability />
      {:else if app.viewer && app.noRecord}
        <div class="state">
          <h1>No hardware record yet</h1>
          <p>
            The Fathom stick saves a record of the hardware each time it starts a PC. Plug the stick in, then open a
            record from Saved results.
          </p>
          <button onclick={() => app.go("results")}>Go to Saved results</button>
        </div>
      {:else if !app.snapshot}
        <div class="state"><p>Reading hardware…</p></div>
      {:else if page.phase}
        <Planned {page} />
      {:else if app.page === "overview"}
        <Overview s={app.snapshot} />
      {:else if app.page === "cpu"}
        <Cpu s={app.snapshot} />
      {:else if app.page === "board"}
        <Simple
          title="Board and firmware"
          sub="The motherboard, its BIOS, and how this session booted."
          fields={boardFields(app.snapshot)}
          insights={forPage(app.snapshot, "board")}
        />
      {:else if app.page === "memory"}
        <Memory s={app.snapshot} />
      {:else if app.page === "graphics"}
        <Graphics s={app.snapshot} />
      {:else if app.page === "storage"}
        <Storage s={app.snapshot} />
      {:else if app.page === "displays"}
        <Displays s={app.snapshot} />
      {:else if app.page === "network"}
        <Network s={app.snapshot} />
      {:else if app.page === "devices"}
        <Devices s={app.snapshot} />
      {:else if app.page === "power"}
        <Power s={app.snapshot} />
      {:else if app.page === "sensors"}
        <Sensors />
      {:else if app.page === "insights"}
        <Insights s={app.snapshot} />
      {:else if app.page === "benchmarks"}
        <Benchmarks />
      {:else if app.page === "stability"}
        <Stability />
      {:else if app.page === "reports"}
        <Reports />
      {/if}
          {#snippet failed(error, reset)}
            <div class="state">
              <h1>This page could not be shown</h1>
              <p>Fathom hit an error drawing it: {error instanceof Error ? error.message : String(error)}</p>
              <button onclick={reset}>Try again</button>
            </div>
          {/snippet}
        </svelte:boundary>
      {/key}
      {#if app.info && !app.viewer}
        <div class="term-host" hidden={app.page !== "terminal"}><Terminal active={app.page === "terminal"} /></div>
      {/if}
    </main>
    <!-- Live readings; a saved record has none to show live. -->
    {#if !app.viewer || (app.live && !app.record)}<Strip />{/if}
  </div>
</div>
<Search />
{/if}

<style>
  .shell {
    height: 100%;
    display: flex;
  }
  .col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .banner {
    flex: none;
    padding: var(--space-2) var(--space-5);
    background: #ffd98a;
    color: #3a2600;
    font-weight: 600;
    font-size: var(--t-sm);
  }
  .dismiss {
    margin-left: var(--space-3);
    background: none;
    border: 1px solid currentColor;
    border-radius: var(--radius-sm);
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .banner.record {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    background: var(--surface-2);
    color: var(--text);
    font-weight: 400;
    border-bottom: 1px solid var(--line);
  }
  .banner.record .actions {
    display: flex;
    gap: var(--space-2);
    flex: none;
  }
  .banner.record button {
    flex: none;
    padding: 4px 12px;
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  main {
    flex: 1;
    overflow-y: auto;
    /* Contain absolutely positioned children (e.g. .visually-hidden table
       headers): without it they sit relative to the page and make the whole
       window scroll, dragging the sidebar and status strip with it. */
    position: relative;
    padding: var(--space-5) var(--space-7) var(--space-7);
  }
  .state {
    max-width: 60ch;
    padding-top: var(--space-7);
  }
  .state button {
    margin-top: var(--space-3);
    padding: 10px 18px;
    background: var(--accent);
    color: var(--accent-ink);
    border: 0;
    border-radius: var(--radius-md);
    font-weight: 600;
    cursor: pointer;
  }
  @media (max-width: 900px) {
    main {
      padding: var(--space-4);
    }
  }
</style>
