// Navigation map. `phase` marks pages that are planned but not built yet;
// they render a placeholder that says what is coming.

export type PageId =
  | "overview" | "insights"
  | "cpu" | "board" | "memory" | "graphics" | "storage" | "displays" | "network" | "devices" | "power"
  | "sensors" | "benchmarks" | "stability"
  | "reports";

export interface Page {
  id: PageId;
  label: string;
  group: "Overview" | "Hardware" | "Tests" | "Reports";
  /** Build phase that delivers this page; absent = available now. */
  phase?: number;
  /** One line for the placeholder and the search index. */
  blurb: string;
}

export const PAGES: Page[] = [
  { id: "overview", label: "Overview", group: "Overview", blurb: "The whole machine at a glance." },
  { id: "insights", label: "Insights", group: "Overview", phase: 2, blurb: "Problems Fathom found, in plain English, with what to do about each." },
  { id: "cpu", label: "Processor", group: "Hardware", blurb: "Model, cores, clocks, caches and instruction sets." },
  { id: "board", label: "Board and firmware", group: "Hardware", blurb: "Motherboard, BIOS version and boot security." },
  { id: "memory", label: "Memory", group: "Hardware", blurb: "Installed RAM; module speeds and timings arrive in Phase 1." },
  { id: "graphics", label: "Graphics", group: "Hardware", phase: 1, blurb: "GPUs, VRAM, driver, PCIe link speed." },
  { id: "storage", label: "Storage", group: "Hardware", phase: 1, blurb: "Drives, health (SMART), wear and link speed." },
  { id: "displays", label: "Displays", group: "Hardware", phase: 1, blurb: "Connected monitors and what they support (EDID)." },
  { id: "network", label: "Network", group: "Hardware", phase: 1, blurb: "Ethernet and Wi-Fi adapters and link state." },
  { id: "devices", label: "Devices", group: "Hardware", phase: 1, blurb: "Every PCI and USB device, with names." },
  { id: "power", label: "Power and battery", group: "Hardware", phase: 1, blurb: "Battery health, wear and charge state." },
  { id: "sensors", label: "Sensors", group: "Tests", phase: 2, blurb: "Live temperatures, voltages, fans and clocks with graphs." },
  { id: "benchmarks", label: "Benchmarks", group: "Tests", phase: 3, blurb: "Memory, cache, CPU, GPU and disk speed, saved for comparison." },
  { id: "stability", label: "Stability test", group: "Tests", phase: 4, blurb: "Stress the system with automatic temperature cut-offs and error checks." },
  { id: "reports", label: "Reports", group: "Reports", phase: 5, blurb: "Save HTML, JSON or PDF reports to the FATHOM-DATA drive." },
];

export const pageById = (id: PageId): Page => PAGES.find((p) => p.id === id)!;
