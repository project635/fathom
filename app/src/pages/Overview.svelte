<!-- The first screen after boot: what this machine is, in a few seconds. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { app } from "../lib/state.svelte";
  import { installedGuess, bytes, ghz, memSize, driveSize } from "../lib/format";
  import { counts } from "../lib/insights";
  import { envFields } from "../lib/fields";
  import FieldList from "../components/FieldList.svelte";

  let { s }: { s: Snapshot } = $props();

  /** "AMD Ryzen 9 7950X 16-Core Processor" → "Ryzen 9 7950X" */
  function shortCpu(brand: string | null): string {
    if (!brand) return "Unknown processor";
    return brand
      .replace(/\((R|TM)\)/gi, "")
      .replace(/\b(AMD|Intel|CPU|Processor|with Radeon.*|\d+-Core)\b/gi, "")
      .replace(/@.*$/, "")
      .replace(/\s+/g, " ")
      .trim() || brand;
  }

  const title = $derived(s.system.product ?? s.system.board_name ?? "This computer");
  const maker = $derived(
    [s.system.manufacturer, s.system.chassis?.toLowerCase()].filter(Boolean).join(" "),
  );
  const gpu = $derived(s.graphics.find((g) => !g.integrated) ?? s.graphics[0]);
  const drives = $derived(s.storage.filter((d) => !d.boot_medium));
  const driveTotal = $derived(drives.reduce((n, d) => n + d.size_bytes, 0));
  const unhealthy = $derived(
    drives.filter((d) => s.insights.some((i) => i.subject === d.name && i.severity !== "info")).length,
  );
  const c = $derived(counts(s));
  /** "1 problem and 2 things worth checking" */
  const summary = $derived(
    [
      c.risk ? `${c.risk} problem${c.risk === 1 ? "" : "s"}` : "",
      c.watch ? `${c.watch} thing${c.watch === 1 ? "" : "s"} worth checking` : "",
    ]
      .filter(Boolean)
      .join(" and "),
  );
  const installed = $derived(s.memory.modules.reduce((n, m) => n + (m.size_bytes ?? 0), 0));
  const firmware = $derived(
    s.os.boot_mode === "uefi"
      ? s.os.secure_boot ? "Secure Boot on" : "Secure Boot off"
      : "Legacy boot",
  );
</script>

<section class="hero">
  <p class="maker">{maker || "Unidentified maker"}</p>
  <h1>{title}</h1>

  <dl class="facts">
    <div>
      <dt>Processor</dt>
      <dd>{shortCpu(s.cpu.brand)}</dd>
      <p>{s.cpu.vendor ?? ""} {ghz(s.cpu.max_mhz) ? `up to ${ghz(s.cpu.max_mhz)}` : ""}</p>
    </div>
    <div>
      <dt>Cores and threads</dt>
      <dd>{s.cpu.physical_cores}<span class="sep">/</span>{s.cpu.logical_cpus}</dd>
      <p>
        {#if s.cpu.hybrid}
          {s.cpu.hybrid.performance_cores} performance, {s.cpu.hybrid.efficiency_cores} efficiency
        {:else}
          {s.cpu.packages > 1 ? `${s.cpu.packages} sockets` : "One socket"}
        {/if}
      </p>
    </div>
    <div>
      <dt>Memory</dt>
      <dd>{installed ? memSize(installed) : installedGuess(s.memory.total_bytes) ?? bytes(s.memory.total_bytes) ?? "?"}</dd>
      <p>
        {#if s.memory.modules.length}
          {s.memory.modules.length} module{s.memory.modules.length === 1 ? "" : "s"}{s.memory.modules[0].configured_mts ? `, ${s.memory.modules[0].configured_mts} MT/s` : ""}
        {:else}
          {bytes(s.memory.total_bytes) ?? "?"} usable
        {/if}
      </p>
    </div>
    <div>
      <dt>Firmware</dt>
      <dd>{s.os.boot_mode === "uefi" ? "UEFI" : "BIOS"}</dd>
      <p class:warn={s.os.boot_mode === "uefi" && s.os.secure_boot === false}>{firmware}</p>
    </div>
  </dl>
</section>

<section class="findings" class:bad={c.risk > 0} class:warn={c.risk === 0 && c.watch > 0}>
  <p>
    {#if c.risk + c.watch === 0}
      <strong>No problems found.</strong>
      {#if c.info}{c.info} thing{c.info === 1 ? "" : "s"} good to know.{/if}
    {:else}
      <strong>{summary}.</strong>
      {s.insights[0].title}{c.risk + c.watch > 1 ? ", and more." : "."}
    {/if}
  </p>
  <button onclick={() => app.go("insights")}>See insights</button>
</section>

<section class="checkup" aria-labelledby="checkup-h">
  <div>
    <h2 id="checkup-h">Full checkup</h2>
    <p>
      One click will read every part, run a short stress test with safety cut-offs, benchmark
      the system and save a report to the stick. It arrives in Phase 5, once sensors,
      benchmarks and the stability test are built.
    </p>
  </div>
  <button disabled>Run full checkup</button>
</section>

<div class="cols">
  <section>
    <h2>Processor</h2>
    <p class="lede">{s.cpu.brand ?? "Unknown processor"}</p>
    <button class="more" onclick={() => app.go("cpu")}>Processor details</button>
  </section>
  <section>
    <h2>Graphics</h2>
    <p class="lede">
      {gpu?.name ?? "No graphics adapter found"}
      {#if s.graphics.length > 1}<br /><span class="dim">plus {s.graphics.length - 1} more</span>{/if}
    </p>
    <button class="more" onclick={() => app.go("graphics")}>Graphics details</button>
  </section>
  <section>
    <h2>Storage</h2>
    <p class="lede">
      {drives.length} drive{drives.length === 1 ? "" : "s"}{driveTotal ? `, ${driveSize(driveTotal)} total` : ""}
      {#if unhealthy}<br /><span class="warn">{unhealthy} need{unhealthy === 1 ? "s" : ""} attention</span>{/if}
    </p>
    <button class="more" onclick={() => app.go("storage")}>Storage details</button>
  </section>
  <section>
    <h2>Board and firmware</h2>
    <p class="lede">
      {[s.system.board_vendor, s.system.board_name].filter(Boolean).join(" ") || "Board not identified"}
      {#if s.system.bios_version}<br />BIOS {s.system.bios_version}{s.system.bios_date ? `, ${s.system.bios_date}` : ""}{/if}
    </p>
    <button class="more" onclick={() => app.go("board")}>Board details</button>
  </section>
  <section class="env">
    <h2>This session</h2>
    <FieldList fields={envFields(s)} />
  </section>
</div>

{#if app.mode === "pro" && s.notes.length}
  <section class="notes">
    <h2>Read notes</h2>
    <p class="dim">What Fathom could not read on this machine, and why.</p>
    <ul>
      {#each s.notes as n}<li><span class="area">{n.area}</span> {n.message}</li>{/each}
    </ul>
  </section>
{/if}

<style>
  .hero {
    padding: var(--space-5) 0 var(--space-6);
    border-bottom: 2px solid var(--accent);
  }
  .maker {
    margin: 0 0 var(--space-1);
    color: var(--text-2);
    font-size: var(--t-lg);
  }
  h1 {
    font-family: var(--font-display);
    font-size: var(--t-hero);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1;
    max-width: 22ch;
  }
  .facts {
    margin: var(--space-6) 0 0;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-5);
  }
  .facts > div {
    border-left: 1px solid var(--line);
    padding-left: var(--space-4);
  }
  dt {
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  dd {
    margin: var(--space-1) 0 0;
    font-family: var(--font-display);
    font-size: var(--t-2xl);
    font-weight: 500;
    line-height: 1.05;
  }
  .sep {
    color: var(--text-2);
    margin: 0 0.15em;
  }
  .facts p {
    margin: var(--space-1) 0 0;
    color: var(--text-2);
    font-size: var(--t-sm);
  }
  .facts p.warn {
    color: var(--warn);
    font-weight: 500;
  }
  .findings {
    margin: var(--space-6) 0 0;
    display: flex;
    align-items: center;
    gap: var(--space-5);
    padding: var(--space-4) var(--space-5);
    border-left: 4px solid var(--good);
    background: var(--surface);
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
  }
  .findings.warn {
    border-left-color: var(--warn);
  }
  .findings.bad {
    border-left-color: var(--bad);
  }
  .findings p {
    margin: 0;
    flex: 1;
  }
  .findings button {
    flex: none;
    background: none;
    border: 0;
    color: var(--accent);
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .checkup {
    margin: var(--space-6) 0;
    display: flex;
    align-items: center;
    gap: var(--space-6);
    padding: var(--space-5);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
  }
  .checkup h2 {
    font-size: var(--t-lg);
  }
  .checkup p {
    margin: var(--space-2) 0 0;
    color: var(--text-2);
    max-width: 70ch;
  }
  .checkup button {
    flex: none;
    margin-left: auto;
    padding: 12px 22px;
    font-weight: 600;
    background: var(--accent);
    color: var(--accent-ink);
    border: 0;
    border-radius: var(--radius-md);
  }
  .checkup button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-6);
  }
  .cols .env {
    grid-column: span 2;
  }
  .dim {
    color: var(--text-2);
    font-size: var(--t-md);
  }
  .warn {
    color: var(--warn);
    font-weight: 600;
    font-size: var(--t-md);
  }
  .notes {
    margin-top: var(--space-7);
  }
  .notes h2 {
    font-size: var(--t-md);
    color: var(--text-2);
    font-weight: 500;
  }
  .notes ul {
    margin: var(--space-2) 0 0;
    padding-left: var(--space-5);
  }
  .notes li {
    margin-bottom: var(--space-1);
  }
  .area {
    font-weight: 600;
    margin-right: var(--space-1);
  }
  .cols h2 {
    font-size: var(--t-md);
    color: var(--text-2);
    font-weight: 500;
    margin-bottom: var(--space-2);
  }
  .lede {
    margin: 0 0 var(--space-3);
    font-size: var(--t-lg);
  }
  .more {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font-weight: 600;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  @media (max-width: 1100px) {
    .facts {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .cols {
      grid-template-columns: 1fr;
    }
    .cols .env {
      grid-column: auto;
    }
    .checkup {
      flex-direction: column;
      align-items: flex-start;
    }
    .checkup button {
      margin-left: 0;
    }
  }
</style>
