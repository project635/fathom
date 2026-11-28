<!-- Network adapters. Fathom never connects to a network, so links are
     usually down; the page reports the hardware, not connectivity. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";

  let { s }: { s: Snapshot } = $props();

  const linkText = (state: string | null, speed: number | null) =>
    state === "up"
      ? speed ? `Connected at ${speed >= 1000 ? `${speed / 1000} Gb/s` : `${speed} Mb/s`}` : "Connected"
      : "Not in use";
</script>

<PageHead
  title="Network"
  sub="Network adapters in this computer. Fathom stays offline, so they show as not in use."
/>

{#each s.network as n (n.interface)}
  <Section title={n.name ?? n.interface} meta={`${n.kind}, ${n.bus ?? "unknown bus"}`}>
    <FieldList
      fields={[
        { label: "Status", value: linkText(n.state, n.speed_mbps) },
        { label: "Hardware address", value: n.mac, hint: "The MAC address, unique to this adapter." },
        { label: "Driver", value: n.driver, pro: true, optional: true },
        { label: "Interface", value: n.interface, pro: true },
      ]}
    />
  </Section>
{:else}
  <p class="empty-state">No network adapters were found.</p>
{/each}
