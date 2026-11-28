<!-- Drives: health first, then identity, link and partitions. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { app } from "../lib/state.svelte";
  import { count, driveSize, pcie, powerOnHours } from "../lib/format";
  import { forPage, statusOf } from "../lib/insights";
  import InsightNote from "../components/InsightNote.svelte";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";
  import Callout from "../components/Callout.svelte";

  let { s }: { s: Snapshot } = $props();
  const kindLabel = (media: string, iface: string) =>
    media === "HDD" ? `${iface} hard drive` : media === "Flash" ? `${iface} flash drive` : `${iface} SSD`;
</script>

<PageHead title="Storage" sub="Every drive, its health as the drive itself reports it (SMART), and what is on it." />

{#if !s.privileged && s.source === "live"}
  <Callout>Drive health needs the Fathom service, which is not running, so health is not shown.</Callout>
{/if}

{#each forPage(s, "storage", null) as i (i.id)}<InsightNote insight={i} />{/each}

{#each s.storage as d (d.name)}
  {@const found = forPage(s, "storage", d.name)}
  {@const h = statusOf(found, !!d.smart)}
  {@const sm = d.smart}
  <Section
    title={d.model ?? d.name}
    meta={`${driveSize(d.size_bytes)} ${kindLabel(d.media, d.interface)}${d.boot_medium ? ", the Fathom stick" : ""}`}
    status={d.boot_medium ? null : h.label}
    tone={h.level === "unknown" ? "neutral" : h.level}
  >
    {#each found as i (i.id)}<InsightNote insight={i} />{/each}

    <FieldList
      fields={[
        { label: "Temperature", value: sm?.temperature_c != null ? `${sm.temperature_c} °C` : null, optional: true },
        { label: "Time switched on", value: powerOnHours(sm?.power_on_hours), optional: true },
        {
          label: "Wear",
          value: sm?.percent_used != null ? `${sm.percent_used}% of rated endurance used` : null,
          hint: "SSDs are rated for a total amount of writing. 100% is the rating, not a hard limit.",
          optional: true,
        },
        { label: "Data written", value: sm?.data_written_bytes != null ? driveSize(sm.data_written_bytes) : null, optional: true },
        { label: "Spare blocks left", value: sm?.available_spare != null ? `${sm.available_spare}%` : null, pro: true, optional: true },
        { label: "Reallocated sectors", value: count(sm?.reallocated_sectors), pro: true, optional: true },
        { label: "Pending sectors", value: count(sm?.pending_sectors), pro: true, optional: true },
        { label: "Uncorrectable sectors", value: count(sm?.uncorrectable_sectors), pro: true, optional: true },
        { label: "Media errors", value: count(sm?.media_errors), pro: true, optional: true },
        { label: "Unsafe shutdowns", value: count(sm?.unsafe_shutdowns), pro: true, hint: "Power cuts while the drive was busy.", optional: true },
        { label: "Power cycles", value: count(sm?.power_cycles), pro: true, optional: true },
        { label: "Spindle speed", value: sm?.rpm ? `${count(sm.rpm)} RPM` : null, optional: true },
        { label: "Connection", value: d.link ? pcie(d.link.gen, d.link.width) : sm?.link_current ?? d.interface },
        { label: "Fastest connection supported", value: d.link ? pcie(d.link.max_gen, d.link.max_width) : sm?.link_max ?? null, pro: true, optional: true },
        { label: "Partition table", value: d.partition_table, pro: true, optional: true },
        { label: "Firmware", value: d.firmware, pro: true, optional: true },
        { label: "Serial number", value: d.serial, pro: true, optional: true },
        { label: "Device name", value: `/dev/${d.name}`, pro: true },
      ]}
    />

    {#if d.partitions.length}
      <h3>Partitions</h3>
      <table class="data-table">
        <thead>
          <tr>
            <th scope="col">Label</th><th scope="col" class="num">Size</th><th scope="col">File system</th><th scope="col">Type</th>
            {#if app.mode === "pro"}<th scope="col">Device</th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each d.partitions as p (p.name)}
            <tr>
              <td>{p.label ?? "—"}</td>
              <td class="num">{driveSize(p.size_bytes)}</td>
              <td>{p.filesystem ?? "—"}</td>
              <td class="dim">{p.kind ?? "—"}</td>
              {#if app.mode === "pro"}<td class="dim">{p.name}</td>{/if}
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </Section>
{:else}
  <p class="empty-state">No drives were found.</p>
{/each}

<style>
  h3 {
    margin: var(--space-5) 0 var(--space-2);
    font-size: var(--t-md);
  }
</style>
