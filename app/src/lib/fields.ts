// Field definitions for each page. One source for both the page tables and
// the search index. `hint` is the plain-English line shown in Easy mode;
// `pro` rows only appear in Pro mode.

import type { Snapshot } from "../types/generated/Snapshot";
import type { PageId } from "./pages";
import { bytes, ghz, installedGuess, duration, memSize } from "./format";

export interface Field {
  label: string;
  value: string | null;
  hint?: string;
  pro?: boolean;
  /** Hide the row entirely when there is no value (field does not apply). */
  optional?: boolean;
}

const yesNo = (b: boolean | null | undefined, yes = "Yes", no = "No") =>
  b == null ? null : b ? yes : no;

export function cpuFields(s: Snapshot): Field[] {
  const c = s.cpu;
  const h = c.hybrid;
  return [
    { label: "Model", value: c.brand },
    { label: "Vendor", value: c.vendor },
    {
      label: "Cores",
      value: `${c.physical_cores} cores, ${c.logical_cpus} threads`,
      hint: "Threads are what the system schedules work on. More than one per core means Hyper-Threading or SMT is on.",
    },
    ...(h
      ? [{
          label: "Core types",
          value: `${h.performance_cores} performance + ${h.efficiency_cores} efficiency`,
          hint: "Hybrid design: big cores for heavy work, small cores for background tasks.",
        }]
      : []),
    { label: "Base clock", value: ghz(c.base_mhz), hint: "The guaranteed speed under sustained load." },
    { label: "Maximum boost", value: ghz(c.max_mhz), hint: "The highest speed a core can reach for short bursts." },
    { label: "Lowest clock", value: ghz(c.min_mhz), pro: true },
    { label: "Sockets", value: String(c.packages), pro: true },
    { label: "Family / model / stepping", value: [c.family, c.model, c.stepping].every((v) => v != null) ? `${c.family} / ${c.model} / ${c.stepping}` : null, pro: true },
    { label: "Microcode", value: c.microcode, pro: true, hint: "CPU firmware revision, updated through BIOS updates." },
    {
      label: "x86-64 level",
      value: c.x86_64_level ? `v${c.x86_64_level}` : null,
      pro: true,
      hint: "Instruction-set baseline. Some software needs v2 or v3.",
    },
  ];
}

export function boardFields(s: Snapshot): Field[] {
  const y = s.system;
  const o = s.os;
  return [
    { label: "Computer maker", value: y.manufacturer },
    { label: "Computer model", value: y.product },
    { label: "Form factor", value: y.chassis },
    { label: "Motherboard maker", value: y.board_vendor },
    { label: "Motherboard model", value: y.board_name, hint: "Use this exact name when downloading BIOS updates or drivers." },
    { label: "Board revision", value: y.board_version, pro: true },
    { label: "BIOS version", value: y.bios_version, hint: "Compare with the maker's support page to see if an update is available." },
    { label: "BIOS date", value: y.bios_date },
    { label: "BIOS vendor", value: y.bios_vendor, pro: true },
    {
      label: "Boot mode",
      value: o.boot_mode === "uefi" ? "UEFI" : o.boot_mode === "legacy" ? "Legacy BIOS" : null,
      hint: "UEFI is the modern standard. Windows 11 requires it.",
    },
    {
      label: "Secure Boot",
      value: o.boot_mode === "legacy" ? "Not available in legacy mode" : yesNo(o.secure_boot, "On", "Off"),
      hint: "Blocks unsigned boot software. Windows 11 expects it on.",
    },
    { label: "Family", value: y.family, pro: true },
    { label: "Version", value: y.version, pro: true },
  ];
}

export function memoryFields(s: Snapshot): Field[] {
  const m = s.memory;
  const fromModules = m.modules.reduce((sum, d) => sum + (d.size_bytes ?? 0), 0);
  return [
    fromModules > 0
      ? { label: "Installed", value: memSize(fromModules) }
      : { label: "Installed (estimated)", value: installedGuess(m.total_bytes), hint: "Rounded from what the system can use, since the modules themselves were not readable." },
    { label: "Usable by the system", value: bytes(m.total_bytes), hint: "A little is reserved by firmware and built-in graphics." },
    { label: "Available now", value: bytes(m.available_bytes) },
    { label: "Swap", value: bytes(m.swap_total_bytes), pro: true },
  ];
}

export function envFields(s: Snapshot): Field[] {
  const o = s.os;
  return [
    { label: "Running", value: o.distro },
    { label: "Kernel", value: o.kernel_release, pro: true },
    { label: "Uptime", value: duration(o.uptime_secs) },
  ];
}

/** Everything searchable, keyed to the page it lives on. */
export function searchIndex(s: Snapshot): { page: PageId; field: Field }[] {
  const add = (page: PageId, fs: Field[]) => fs.map((field) => ({ page, field }));
  const named = (page: PageId, label: string, values: (string | null | undefined)[]) =>
    values.filter((v): v is string => !!v).map((value) => ({ page, field: { label, value } }));
  return [
    ...add("cpu", cpuFields(s)),
    ...add("board", boardFields(s)),
    ...add("memory", memoryFields(s)),
    ...add("overview", envFields(s)),
    ...named("memory", "Memory module", s.memory.modules.map((m) => [m.locator, m.part_number].filter(Boolean).join(": "))),
    ...named("graphics", "Graphics", s.graphics.map((g) => g.name)),
    ...named("storage", "Drive", s.storage.map((d) => d.model ?? d.name)),
    ...named("displays", "Display", s.displays.map((d) => d.name ?? d.manufacturer)),
    ...named("network", "Network adapter", s.network.map((n) => n.name ?? n.interface)),
    ...named("devices", "PCI device", s.pci.map((d) => d.name)),
    ...named("devices", "USB device", s.usb.map((d) => d.name)),
  ];
}
