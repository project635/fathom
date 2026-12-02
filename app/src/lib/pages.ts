// Navigation map. `phase` marks pages that are planned but not built yet;
// they render a placeholder that says what is coming.

export type PageId =
  | "overview" | "insights"
  | "cpu" | "board" | "memory" | "graphics" | "storage" | "displays" | "network" | "devices" | "power"
  | "sensors" | "benchmarks" | "stability"
  | "reports" | "results"
  | "drives" | "terminal" | "hivewright" | "security";

export interface Page {
  id: PageId;
  label: string;
  group: "Overview" | "Hardware" | "Tests" | "Reports" | "Tools";
  /** Build phase that delivers this page; absent = available now. */
  phase?: number;
  /** One line for the placeholder and the search index. */
  blurb: string;
  /** Shown only in Fathom for Windows ("viewer") or only on the stick. */
  only?: "viewer" | "stick";
}

export const PAGES: Page[] = [
  { id: "results", label: "Saved results", group: "Overview", only: "viewer", blurb: "Everything the Fathom stick recorded, on the stick and on this PC. Move results off the stick to free space." },
  { id: "overview", label: "Overview", group: "Overview", blurb: "The whole machine at a glance." },
  { id: "insights", label: "Insights", group: "Overview", blurb: "Problems Fathom found, in plain English, with what to do about each." },
  { id: "cpu", label: "Processor", group: "Hardware", blurb: "Model, cores, clocks, caches and instruction sets." },
  { id: "board", label: "Board and firmware", group: "Hardware", blurb: "Motherboard, BIOS version and boot security." },
  { id: "memory", label: "Memory", group: "Hardware", blurb: "Installed modules, their speeds, timings and XMP/EXPO profiles." },
  { id: "graphics", label: "Graphics", group: "Hardware", blurb: "GPUs, VRAM, driver, PCIe link speed." },
  { id: "storage", label: "Storage", group: "Hardware", blurb: "Drives, their health (SMART), wear, partitions and link speed." },
  { id: "displays", label: "Displays", group: "Hardware", blurb: "Connected monitors and what they support (EDID)." },
  { id: "network", label: "Network", group: "Hardware", blurb: "Ethernet and Wi-Fi adapters." },
  { id: "devices", label: "Devices", group: "Hardware", blurb: "Every PCI and USB device, with names." },
  { id: "power", label: "Power and battery", group: "Hardware", blurb: "Battery health, wear and charge state." },
  { id: "sensors", label: "Sensors", group: "Tests", blurb: "Live temperatures, voltages, fans and clocks with graphs." },
  { id: "benchmarks", label: "Benchmarks", group: "Tests", blurb: "Memory, cache, processor, drive and graphics speed, saved for comparison." },
  { id: "stability", label: "Stability test", group: "Tests", blurb: "Full load on processor, memory, graphics card and drives, with checked results and heat limits." },
  { id: "reports", label: "Reports", group: "Reports", only: "stick", blurb: "One-click full checkup, and saved reports as HTML, PDF and JSON." },
  { id: "drives", label: "Drives", group: "Tools", only: "stick", blurb: "This PC's drives and partitions: open them read-only or with changes allowed, unlock BitLocker." },
  { id: "terminal", label: "Terminal", group: "Tools", only: "stick", blurb: "A shell with full rights over this PC's drives." },
  { id: "security", label: "Security", group: "Tools", blurb: "Lock Fathom with a Google Authenticator code or a PIN." },
  { id: "hivewright", label: "Hivewright", group: "Tools", blurb: "Scan, clean, tweak and edit Windows' registry, with every change backed up and undoable." },
];

/** Pages that work without the hardware snapshot (the stick's tools). */
export const TOOL_PAGES: PageId[] = ["drives", "terminal", "hivewright", "security"];

/** Pages for this build: Fathom for Windows has no tests to run. */
export const pagesFor = (viewer: boolean): Page[] => PAGES.filter((p) => !p.only || p.only === (viewer ? "viewer" : "stick"));

export const pageById = (id: PageId): Page => PAGES.find((p) => p.id === id)!;
