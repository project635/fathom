<!-- Every PCI and USB device, with a filter. -->
<script lang="ts">
  import type { Snapshot } from "../types/generated/Snapshot";
  import { app } from "../lib/state.svelte";
  import { pcie, usbSpeed } from "../lib/format";
  import { usbIssue } from "../lib/health";
  import PageHead from "../components/PageHead.svelte";
  import Callout from "../components/Callout.svelte";

  let { s }: { s: Snapshot } = $props();
  let filter = $state("");

  const match = (...parts: (string | null | undefined)[]) => {
    const q = filter.trim().toLowerCase();
    return !q || parts.some((p) => p?.toLowerCase().includes(q));
  };
  const pci = $derived(s.pci.filter((d) => match(d.name, d.vendor, d.class, d.driver, d.address, `${d.vendor_id}:${d.device_id}`)));
  const usb = $derived(s.usb.filter((d) => match(d.name, d.vendor, d.class, d.driver, d.port, `${d.vendor_id}:${d.product_id}`)));
  const slowUsb = $derived(s.usb.filter((u) => usbIssue(u)));
</script>

<PageHead title="Devices" sub="Everything on the PCI and USB buses, named from the hardware ID databases." />

<label class="filter">
  <span class="visually-hidden">Filter devices</span>
  <input bind:value={filter} placeholder="Filter by name, maker, type or ID" />
</label>

{#each slowUsb as u (u.port)}
  <Callout>{u.name ?? "A USB device"}: {usbIssue(u)}</Callout>
{/each}

<h2>PCI devices <span class="n">{pci.length}</span></h2>
<table class="data-table">
  <thead>
    <tr>
      <th scope="col">Device</th><th scope="col">Type</th><th scope="col">Maker</th>
      {#if app.mode === "pro"}<th scope="col">Driver</th><th scope="col">Link</th><th scope="col">Address / ID</th>{/if}
    </tr>
  </thead>
  <tbody>
    {#each pci as d (d.address)}
      <tr>
        <td>{d.name ?? `Device ${d.device_id}`}</td>
        <td class="dim">{d.class ?? d.class_code}</td>
        <td class="dim">{d.vendor ?? d.vendor_id}</td>
        {#if app.mode === "pro"}
          <td class="dim">{d.driver ?? "none"}</td>
          <td class="dim">{d.link ? `${pcie(d.link.gen, d.link.width)} of ${pcie(d.link.max_gen, d.link.max_width)}` : "—"}</td>
          <td class="dim">{d.address}<br />{d.vendor_id}:{d.device_id}</td>
        {/if}
      </tr>
    {:else}
      <tr><td colspan="6" class="dim">Nothing matches “{filter}”.</td></tr>
    {/each}
  </tbody>
</table>

<h2>USB devices <span class="n">{usb.length}</span></h2>
<table class="data-table">
  <thead>
    <tr>
      <th scope="col">Device</th><th scope="col">Type</th><th scope="col">Speed</th>
      {#if app.mode === "pro"}<th scope="col">Maker</th><th scope="col">Driver</th><th scope="col">Port / ID</th>{/if}
    </tr>
  </thead>
  <tbody>
    {#each usb as d (d.port)}
      <tr>
        <td>{d.name ?? `Device ${d.product_id}`}</td>
        <td class="dim">{d.class ?? "—"}</td>
        <td class="dim">{usbSpeed(d.speed_mbps) ?? "—"}</td>
        {#if app.mode === "pro"}
          <td class="dim">{d.vendor ?? d.vendor_id}</td>
          <td class="dim">{d.driver ?? "none"}</td>
          <td class="dim">{d.port}<br />{d.vendor_id}:{d.product_id}</td>
        {/if}
      </tr>
    {:else}
      <tr><td colspan="6" class="dim">{filter ? `Nothing matches “${filter}”.` : "No USB devices plugged in."}</td></tr>
    {/each}
  </tbody>
</table>

<style>
  .filter input {
    width: min(420px, 100%);
    padding: 8px var(--space-3);
    background: var(--surface);
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    font: inherit;
  }
  h2 {
    margin: var(--space-6) 0 var(--space-2);
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 500;
  }
  .n {
    color: var(--text-2);
    font-size: var(--t-md);
  }
</style>
