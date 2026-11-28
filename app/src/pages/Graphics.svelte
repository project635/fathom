<!-- Graphics adapters with PCIe link state. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { bytes, pcie } from "../lib/format";
  import { forPage } from "../lib/insights";
  import InsightNote from "../components/InsightNote.svelte";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";

  let { s }: { s: Snapshot } = $props();
</script>

<PageHead title="Graphics" sub="Graphics cards and built-in graphics, and how they connect to the system." />

{#each s.graphics as g (g.address)}
  <Section
    title={g.name ?? "Unknown graphics adapter"}
    meta={[g.vendor, g.integrated ? "Built into the processor" : "Graphics card"].filter(Boolean).join(", ")}
    status={g.primary ? "Showing the screen" : null}
  >
    <FieldList
      fields={[
        { label: "Card model", value: g.board, hint: "The board maker's product name, when known." },
        { label: "Video memory", value: bytes(g.vram_bytes), hint: g.integrated ? "Built-in graphics borrow system memory." : "Only reported by some drivers (AMD)." },
        {
          label: "PCIe link now",
          value: g.integrated ? null : pcie(g.link?.gen, g.link?.width),
          hint: "Graphics cards drop to a slower PCIe speed when idle and speed up under load. That is normal.",
        },
        { label: "PCIe link maximum", value: g.integrated ? null : pcie(g.link?.max_gen, g.link?.max_width) },
        { label: "Driver", value: g.driver, pro: true, optional: true },
        { label: "Bus address", value: g.address, pro: true },
      ]}
    />
    {#each forPage(s, "graphics", g.address) as i (i.id)}<InsightNote insight={i} />{/each}
  </Section>
{:else}
  <p class="empty-state">No graphics adapter was found on the PCI bus.</p>
{/each}

