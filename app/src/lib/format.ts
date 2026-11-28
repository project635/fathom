// Display formatting. Binary units for memory (what the OS reports), decimal
// GHz for clocks (what spec sheets use).

export function bytes(n: number | null | undefined): string | null {
  if (n == null) return null;
  const gib = n / 1024 ** 3;
  if (gib >= 1) return `${gib >= 100 ? gib.toFixed(0) : gib.toFixed(1)} GiB`;
  return `${(n / 1024 ** 2).toFixed(0)} MiB`;
}

/** Installed memory is sold in round sizes; the OS sees a little less. */
export function installedGuess(total: number | null | undefined): string | null {
  if (total == null) return null;
  const gib = total / 1024 ** 3;
  const sizes = [2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024];
  const fit = sizes.find((s) => s >= gib && s - gib < s * 0.08);
  return fit ? `${fit} GB` : null;
}

export function ghz(mhz: number | null | undefined): string | null {
  return mhz == null ? null : `${(mhz / 1000).toFixed(2)} GHz`;
}

export function cacheSize(kib: number): string {
  return kib >= 1024 ? `${+(kib / 1024).toFixed(1)} MiB` : `${kib} KiB`;
}

export function duration(secs: number | null | undefined): string | null {
  if (secs == null) return null;
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = Math.floor(secs % 60);
  return h ? `${h}h ${m}m` : m ? `${m}m ${s}s` : `${s}s`;
}

/** Drives are sold in decimal units: 2_000_398_934_016 → "2 TB". */
export function driveSize(n: number): string {
  const tb = n / 1e12;
  if (tb >= 1) return `${+tb.toFixed(tb >= 10 ? 0 : 1)} TB`;
  const gb = n / 1e9;
  if (gb < 1) return `${Math.round(n / 1e6)} MB`;
  return `${+gb.toFixed(gb >= 100 ? 0 : 1)} GB`;
}

/** Memory is sold in binary sizes labelled GB: 34359738368 → "32 GB". */
export function memSize(n: number | null | undefined): string | null {
  if (n == null) return null;
  const gib = n / 1024 ** 3;
  return Number.isInteger(gib) ? `${gib} GB` : bytes(n);
}

export function count(n: number | null | undefined): string | null {
  return n == null ? null : n.toLocaleString("en-US");
}

/** 4211 → "4,211 hours (about 6 months of use)". */
export function powerOnHours(h: number | null | undefined): string | null {
  if (h == null) return null;
  if (h < 24) return `${h} hour${h === 1 ? "" : "s"}`;
  const days = h / 24;
  const span =
    days >= 365 ? `${(days / 365).toFixed(1)} years` : days >= 30 ? `${Math.round(days / 30)} months` : `${Math.round(days)} days`;
  return `${count(h)} hours (about ${span} switched on)`;
}

export function pcie(gen: number | null | undefined, width: number | null | undefined): string | null {
  if (gen == null && width == null) return null;
  const g = gen != null ? `PCIe ${gen}.0` : "PCIe";
  return width != null ? `${g} x${width}` : g;
}

export function usbSpeed(mbps: number | null | undefined): string | null {
  if (mbps == null) return null;
  if (mbps <= 1.5) return "1.5 Mb/s (USB 1 low speed)";
  if (mbps <= 12) return "12 Mb/s (USB 1)";
  if (mbps <= 480) return "480 Mb/s (USB 2)";
  return `${mbps / 1000} Gb/s (USB 3)`;
}

export function mts(n: number | null | undefined): string | null {
  return n == null ? null : `${n} MT/s`;
}
