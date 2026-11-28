<!-- Connected monitors, decoded from EDID. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";

  let { s }: { s: Snapshot } = $props();
</script>

<PageHead title="Displays" sub="Monitors connected right now, identified from the information they send to the computer (EDID)." />

{#each s.displays as d (d.connector)}
  <Section
    title={d.name ?? ([d.manufacturer ?? d.manufacturer_code, d.product_code].filter(Boolean).join(" ") || "Unnamed display")}
    meta={`${d.connection} (${d.connector})`}
  >
    <FieldList
      fields={[
        { label: "Maker", value: d.manufacturer ?? d.manufacturer_code },
        {
          label: "Native resolution",
          value: d.native_width ? `${d.native_width} × ${d.native_height}${d.native_refresh_hz ? ` at ${d.native_refresh_hz} Hz` : ""}` : null,
          hint: "The sharpest setting: one screen pixel per image pixel.",
        },
        {
          label: "Highest refresh rate",
          value: d.max_refresh_hz ? `${d.max_refresh_hz} Hz` : null,
          hint: "What the monitor says it can do. Reaching it may need DisplayPort or a newer HDMI cable.",
        },
        { label: "Screen size", value: d.diagonal_in ? `${d.diagonal_in}″ (${d.size_cm?.[0]} × ${d.size_cm?.[1]} cm)` : null },
        { label: "Made in", value: d.year ? String(d.year) : null, optional: true },
        { label: "Product code", value: d.product_code, pro: true, optional: true },
        { label: "Serial number", value: d.serial, pro: true, optional: true },
        { label: "EDID version", value: d.edid_version, pro: true, optional: true },
        { label: "Modes offered", value: d.modes.length ? d.modes.join(", ") : null, pro: true, optional: true },
      ]}
    />
  </Section>
{:else}
  <p class="empty-state">No connected display reported its details. Monitors on some adapters or KVM switches do not send EDID.</p>
{/each}
