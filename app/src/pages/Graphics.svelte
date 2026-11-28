<!-- Graphics adapters with PCIe link state. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { bytes, pcie } from "../lib/format";
  import { forPage } from "../lib/insights";
  import InsightNote from "../components/InsightNote.svelte";
  import FieldList from "../components/FieldList.svelte";
  import PageHead from "../components/PageHead.svelte";
  import Section from "../components/Section.svelte";
  import DriverKey from "../components/DriverKey.svelte";
  import type { DriverStatus } from "../types/generated/DriverStatus";
  import { app } from "../lib/state.svelte";

  let { s }: { s: Snapshot } = $props();

  const KEY: Record<DriverStatus["key"], string> = {
    not_needed: "Not needed (Secure Boot is off)",
    enrolled: "Trusted by this PC",
    pending: "Waiting for a restart to confirm",
    not_enrolled: "Not set up on this PC",
    unknown: "Could not be read",
  };
  const GPU: Record<NonNullable<DriverStatus["gpu"]>, string> = {
    nvidia: "Running",
    disabled: "Off for this start (safe graphics)",
    key: "Blocked by Secure Boot: set up the driver key",
    unsupported: "Not used: this card is too old for it",
    failed: "Did not start",
  };
  const SENSOR: Record<DriverStatus["sensors"][number]["state"], string> = {
    loaded: "Running",
    absent: "Not needed on this board",
    kernel_driver: "Blocked by Secure Boot: using the older built-in driver",
    refused: "Blocked by Secure Boot",
  };
  const SENSOR_NAME: Record<string, string> = { it87: "ITE sensor driver (it87)", nct6687: "Nuvoton sensor driver (nct6687)" };
</script>

<PageHead title="Graphics" sub="Graphics cards and built-in graphics, and how they connect to the system." />

{#if s.drivers}<DriverKey d={s.drivers} />{/if}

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

<!-- Easy mode shows the drivers section only when it matters on this PC
     (an NVIDIA card, or a key that would unlock something); Pro always does. -->
{#if s.drivers && (app.mode === "pro" || s.drivers.gpu || s.drivers.key_would_help || s.drivers.key === "pending")}
  {@const d = s.drivers}
  <Section title="Fathom drivers" meta="Drivers Fathom adds to the standard Linux ones, signed with the Fathom key">
    <FieldList
      fields={[
        {
          label: "Driver key",
          value: d.key === "not_enrolled" && !d.key_would_help ? "Not set up. Nothing on this PC needs it." : KEY[d.key],
          hint: "Under Secure Boot, a PC only runs Fathom's drivers after it trusts this key.",
        },
        { label: "NVIDIA driver", value: d.gpu ? GPU[d.gpu] : null, optional: true },
        { label: "NVIDIA driver version", value: d.nvidia_version, pro: true, optional: true },
        ...d.sensors.map((x) => ({ label: SENSOR_NAME[x.module] ?? x.module, value: SENSOR[x.state], pro: true })),
      ]}
    />
  </Section>
{/if}
