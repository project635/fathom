// Plain-English checks on what the hardware reports. Each returns the
// problems worth telling a person about; an empty list means nothing found.
// Phase 2's insights engine collects these in one place.

import type { DriveInfo } from "../types/generated/DriveInfo";
import type { MemoryModule } from "../types/generated/MemoryModule";
import type { PciLink } from "../types/generated/PciLink";
import type { UsbDevice } from "../types/generated/UsbDevice";
import type { BatteryInfo } from "../types/generated/BatteryInfo";

export type Level = "good" | "watch" | "risk" | "unknown";

export interface Reason {
  level: "watch" | "risk";
  text: string;
}

export interface Health {
  level: Level;
  label: string;
  /** Most serious first. */
  reasons: Reason[];
}

const LABELS: Record<Level, string> = {
  good: "Healthy",
  watch: "Keep an eye on it",
  risk: "At risk",
  unknown: "Health not reported",
};

/** Drive health from SMART. Thresholds follow common practice: any pending
 *  or uncorrectable sector, media error or failed self-assessment is a risk;
 *  reallocated sectors, heavy wear or low spare is worth watching. */
export function driveHealth(d: DriveInfo): Health {
  const s = d.smart;
  if (!s) return { level: "unknown", label: LABELS.unknown, reasons: [] };
  const risk: string[] = [];
  const watch: string[] = [];
  if (s.passed === false) risk.push("The drive's own health check reports a failure. Back up its data now.");
  if ((s.media_errors ?? 0) > 0) risk.push(`${s.media_errors} media errors recorded: the drive could not read or write some data.`);
  if ((s.pending_sectors ?? 0) > 0) risk.push(`${s.pending_sectors} sectors are waiting to be replaced because they could not be read.`);
  if ((s.uncorrectable_sectors ?? 0) > 0) risk.push(`${s.uncorrectable_sectors} sectors could not be recovered.`);
  if ((s.reallocated_sectors ?? 0) > 0) watch.push(`${s.reallocated_sectors} worn sectors have been swapped for spares. Fine if the number stays put; a rising count means trouble.`);
  if ((s.percent_used ?? 0) >= 80) watch.push(`${s.percent_used}% of the rated write endurance is used.`);
  // NVMe critical-warning bits are the drive's own verdict; trust them over
  // fixed thresholds (some drives, and virtual ones, report spare 0 / threshold 0).
  const cw = s.critical_warning ?? 0;
  if (cw & 0b0100) risk.push("The drive reports its reliability is degraded. Back up its data now.");
  if (cw & 0b1000) risk.push("The drive has switched itself to read-only mode, which drives do at the end of their life.");
  if (cw & 0b0001) {
    watch.push(`Spare blocks (${s.available_spare ?? "?"}%) have fallen below the drive's own safety threshold.`);
  } else if (s.available_spare != null && (s.spare_threshold ?? 0) > 0 && s.available_spare <= (s.spare_threshold ?? 0) + 10) {
    watch.push(`Spare blocks are down to ${s.available_spare}%, close to the drive's ${s.spare_threshold}% alarm level.`);
  }
  if (cw & 0b0010) watch.push("The drive reports it has gone past its temperature limit.");
  const hot = d.media === "HDD" ? 50 : 70;
  if ((s.temperature_c ?? 0) >= hot) watch.push(`Running hot at ${s.temperature_c} °C. Check airflow around it.`);
  const level: Level = risk.length ? "risk" : watch.length ? "watch" : "good";
  const reasons: Reason[] = [
    ...risk.map((text) => ({ level: "risk" as const, text })),
    ...watch.map((text) => ({ level: "watch" as const, text })),
  ];
  return { level, label: LABELS[level], reasons };
}

/** Fastest XMP/EXPO profile on the module, if any. */
export function bestProfile(m: MemoryModule) {
  const ps = m.spd?.profiles ?? [];
  return ps.length ? ps.reduce((a, b) => (b.mts > a.mts ? b : a)) : null;
}

/** RAM running below what it is rated for. */
export function memorySpeedIssue(mods: MemoryModule[]): string | null {
  const running = Math.max(0, ...mods.map((m) => m.configured_mts ?? 0));
  if (!running) return null;
  const best = mods.map(bestProfile).filter((p) => p != null);
  if (best.length) {
    const top = best.reduce((a, b) => (b!.mts > a!.mts ? b : a))!;
    if (top.mts > running) {
      const kind = top.name.startsWith("EXPO") ? "EXPO" : "XMP";
      return `Your memory is rated for ${top.mts} MT/s with ${kind}, but it is running at ${running} MT/s. Turning on ${kind} (AMD boards may call it EXPO or DOCP; Intel boards XMP) in the BIOS uses the rated speed. If the system becomes unstable afterwards, set it back.`;
    }
    return null;
  }
  const rated = Math.max(0, ...mods.map((m) => m.rated_mts ?? 0));
  if (rated > running) return `The memory reports a rated speed of ${rated} MT/s but is running at ${running} MT/s.`;
  return null;
}

/** PCIe link narrower or slower than the device supports. GPUs lower their
 *  link speed when idle, so for them only a narrower width is reported. */
export function linkIssue(l: PciLink | null | undefined, kind: "gpu" | "nvme"): string | null {
  if (!l) return null;
  if (l.width != null && l.max_width != null && l.width < l.max_width) {
    return kind === "gpu"
      ? `Running on ${l.width} of its ${l.max_width} PCIe lanes. Check that it is in the top full-length slot and fully seated; some boards also share lanes with M.2 slots.`
      : `Linked on ${l.width} of ${l.max_width} PCIe lanes, which limits its speed. The slot may share lanes with another device.`;
  }
  if (kind === "nvme" && l.gen != null && l.max_gen != null && l.gen < l.max_gen) {
    return `Linked at PCIe ${l.gen}.0 but supports ${l.max_gen}.0. The slot or the board's chipset limits it, so it will not reach its full speed.`;
  }
  return null;
}

/** USB 3 device negotiated at USB 2 (or slower). */
export function usbIssue(u: UsbDevice): string | null {
  const v = parseFloat(u.version ?? "");
  if (v >= 3 && u.speed_mbps != null && u.speed_mbps <= 480 && u.class !== "Hub") {
    return "This USB 3 device is running at USB 2 speed. Try a USB 3 port (often blue or marked SS) or a different cable.";
  }
  return null;
}

export function batteryIssue(b: BatteryInfo): string | null {
  if (b.health_percent != null && b.health_percent < 80) {
    return `The battery holds ${b.health_percent}% of its original charge. Below 80% is usually the point to consider replacing it.`;
  }
  return null;
}
