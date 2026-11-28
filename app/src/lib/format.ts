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
