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
  import { live } from "./lib/live.svelte";

  app.load();
  // Live sensors run for the whole session: the status strip shows them everywhere.
  live.start();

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
  let main: HTMLElement | undefined = $state();
  // New page starts at the top.
  $effect(() => {
    app.page;
    main?.scrollTo(0, 0);
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="shell">
  <Rail />
  <div class="col">
    <TopBar />
    {#if app.snapshot?.source === "sample"}
      <div class="banner" role="status">
        Sample data. This is not your computer. Boot Fathom from the USB stick to read real hardware.
      </div>
    {/if}
    <main bind:this={main}>
      {#if app.error}
        <div class="state">
          <h1>Fathom could not read this machine</h1>
          <p>{app.error}</p>
          <button onclick={() => app.load()}>Try again</button>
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
    </main>
    <Strip />
  </div>
</div>
<Search />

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
