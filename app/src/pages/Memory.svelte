<!-- Memory: totals, then one section per installed module with its SPD
     profiles. Easy mode keeps to size, type, speed and maker. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import type { MemoryModule } from "../types/generated/MemoryModule";
  import type { SpdProfile } from "../types/generated/SpdProfile";
  import { app } from "../lib/state.svelte";
  import { memoryFields, type Field } from "../lib/fields";
  import { bytes, installedGuess, memSize, mts } from "../lib/format";
  import { forPage } from "../lib/insights";
  import InsightNote from "../components/InsightNote.svelte";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";

  let { s }: { s: Snapshot } = $props();
  const mods = $derived(s.memory.modules);
  const found = $derived(forPage(s, "memory"));
  /** Fastest XMP/EXPO profile stored on a module. */
  const bestProfile = (m: MemoryModule): SpdProfile | null =>
    (m.spd?.profiles ?? []).reduce<SpdProfile | null>((a, b) => (!a || b.mts > a.mts ? b : a), null);

  function moduleFields(m: (typeof mods)[number]): Field[] {
    const best = bestProfile(m);
    return [
      { label: "Size", value: memSize(m.size_bytes) },
      { label: "Type", value: [m.kind, m.form_factor].filter(Boolean).join(" ") || null },
      { label: "Running at", value: mts(m.configured_mts), hint: "The speed the board set at boot." },
      {
        label: "Rated for",
        value: best ? `${best.mts} MT/s (${best.name})` : mts(m.rated_mts),
        hint: best ? "The tested speed stored on the module, used when XMP or EXPO is turned on in the BIOS." : undefined,
      },
      { label: "Maker", value: m.spd?.manufacturer ?? m.manufacturer ?? null },
      { label: "Part number", value: m.part_number ?? m.spd?.part_number ?? null },
      { label: "Memory chips by", value: m.spd?.dram_manufacturer ?? null, pro: true, optional: true },
      { label: "Ranks", value: m.ranks != null ? String(m.ranks) : null, pro: true, optional: true },
      { label: "Voltage", value: m.configured_voltage_mv ? `${(m.configured_voltage_mv / 1000).toFixed(2)} V` : null, pro: true, optional: true },
      { label: "Module type", value: m.spd?.module_type ?? null, pro: true, optional: true },
      { label: "ECC", value: m.spd ? (m.spd.ecc ? "Yes" : "No") : null, pro: true, optional: true },
      { label: "Made", value: m.spd?.manufactured ?? null, pro: true, optional: true },
      { label: "Serial number", value: m.serial ?? m.spd?.serial ?? null, pro: true, optional: true },
      { label: "Bank", value: m.bank, pro: true, optional: true },
    ];
  }
</script>

<PageHead title="Memory" sub="Installed RAM, how fast it is running, and the speeds stored on each module." />

<FieldList
  fields={[
    ...memoryFields(s),
    {
      label: "Slots used",
      value: s.memory.slots_total ? `${mods.length} of ${s.memory.slots_total}` : mods.length ? String(mods.length) : null,
    },
    { label: "Board maximum", value: memSize(s.memory.max_capacity_bytes), pro: true },
  ]}
/>

{#each found as i (i.id)}<InsightNote insight={i} />{/each}

{#each mods as m, i (m.locator ?? i)}
  <Section
    title={m.locator ?? `Module ${i + 1}`}
    meta={[memSize(m.size_bytes), m.kind, m.part_number].filter(Boolean).join(", ")}
  >
    <FieldList fields={moduleFields(m)} />

    {#if app.mode === "pro" && m.spd}
      <h3>Speed profiles stored on the module</h3>
      <table class="data-table">
        <thead>
          <tr><th scope="col">Profile</th><th scope="col">Speed</th><th scope="col">Timings (CL-tRCD-tRP-tRAS)</th><th scope="col">Voltage</th></tr>
        </thead>
        <tbody>
          {#each [m.spd.jedec, ...m.spd.profiles].filter((p) => p != null) as p}
            <tr>
              <td>{p.name}</td>
              <td>{p.mts} MT/s</td>
              <td>{p.cl}-{p.trcd}-{p.trp}-{p.tras}</td>
              <td>{p.vdd_mv ? `${(p.vdd_mv / 1000).toFixed(2)} V` : "—"}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </Section>
{:else}
  <p class="empty-state">
    {#if s.privileged}
      The firmware did not list any memory modules.
    {:else}
      Module details (slots, part numbers, speeds) are read by the Fathom service, which is not
      running. Totals above come straight from the operating system.
    {/if}
  </p>
{/each}

<style>
  h3 {
    margin: var(--space-5) 0 var(--space-2);
    font-size: var(--t-md);
  }
</style>
