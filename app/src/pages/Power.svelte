<!-- Batteries and the mains adapter. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { batteryIssue } from "../lib/health";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";
  import Callout from "../components/Callout.svelte";

  let { s }: { s: Snapshot } = $props();
  const p = $derived(s.power);
</script>

<PageHead title="Power and battery" sub="Battery health measures how much charge it can still hold compared with when it was new." />

{#if p.ac_online != null}
  <p class="ac">Power adapter: <strong>{p.ac_online ? "plugged in" : "not plugged in"}</strong></p>
{/if}

{#each p.batteries as b (b.name)}
  {@const issue = batteryIssue(b)}
  <Section
    title={[b.manufacturer, b.model].filter(Boolean).join(" ") || "Battery"}
    meta={b.technology}
    status={b.health_percent != null ? `${b.health_percent}% health` : null}
    tone={b.health_percent == null ? "neutral" : b.health_percent < 80 ? "watch" : "good"}
  >
    {#if issue}<Callout>{issue}</Callout>{/if}
    <FieldList
      fields={[
        { label: "Charge now", value: b.charge_percent != null ? `${b.charge_percent}%` : null },
        { label: "Status", value: b.status },
        { label: "Capacity today", value: b.full_wh != null ? `${b.full_wh} Wh` : null, optional: true },
        { label: "Capacity when new", value: b.design_wh != null ? `${b.design_wh} Wh` : null, optional: true },
        { label: "Charge cycles", value: b.cycle_count != null ? String(b.cycle_count) : null, hint: "Most laptop batteries are rated for 300 to 1,000 cycles." },
        { label: "Kernel name", value: b.name, pro: true },
      ]}
    />
  </Section>
{:else}
  <p class="empty-state">No battery found. This looks like a desktop, or the firmware does not report its battery.</p>
{/each}

<style>
  .ac {
    font-size: var(--t-lg);
  }
</style>
