// Live sensor stream: polls once a second, keeps five minutes of history per
// sensor and min/max since Fathom started. One instance for the whole app.

import type { SensorFrame } from "../types/generated/SensorFrame";
import { getSensors } from "./api";

const HISTORY = 300; // samples (5 minutes at 1 Hz)

export interface Stat {
  min: number;
  max: number;
  history: number[];
}

class Live {
  frame = $state<SensorFrame | null>(null);
  /** Per sensor id, plus "cpu.usage", "cpu.mhz" and "cpu.power". */
  stats = $state<Record<string, Stat>>({});
  error = $state<string | null>(null);
  private timer: ReturnType<typeof setInterval> | undefined;
  private busy = false;

  start() {
    if (this.timer) return;
    void this.tick();
    this.timer = setInterval(() => void this.tick(), 1000);
  }

  stop() {
    clearInterval(this.timer);
    this.timer = undefined;
  }

  private async tick() {
    if (this.busy) return; // never stack requests if the service is slow
    this.busy = true;
    try {
      const f = await getSensors();
      this.frame = f;
      this.error = null;
      const next = { ...this.stats };
      const record = (id: string, v: number | null | undefined) => {
        if (v == null || !Number.isFinite(v)) return;
        const s = next[id] ?? { min: v, max: v, history: [] };
        const history = [...s.history, v].slice(-HISTORY);
        next[id] = { min: Math.min(s.min, v), max: Math.max(s.max, v), history };
      };
      for (const s of f.sensors) record(s.id, s.value);
      record("cpu.usage", f.cpu_usage);
      record("cpu.mhz", f.cpu_mhz);
      record("cpu.power", f.cpu_power_w);
      this.stats = next;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.busy = false;
    }
  }
}

export const live = new Live();

/** Hottest CPU temperature in a frame. */
export function cpuTemp(f: SensorFrame | null): number | null {
  const t = f?.sensors.filter((s) => s.device === "CPU" && s.kind === "temperature").map((s) => s.value) ?? [];
  return t.length ? Math.max(...t) : null;
}

/** First GPU temperature in a frame. */
export function gpuTemp(f: SensorFrame | null): number | null {
  return f?.sensors.find((s) => s.device.startsWith("GPU") && s.kind === "temperature")?.value ?? null;
}

export const UNITS: Record<string, string> = {
  temperature: "°C",
  fan: "RPM",
  voltage: "V",
  power: "W",
  current: "A",
  percent: "%",
  clock: "MHz",
};

export function fmtValue(kind: string, v: number | null | undefined): string {
  if (v == null) return "—";
  const digits = kind === "voltage" ? 3 : kind === "fan" || kind === "clock" ? 0 : 1;
  return `${v.toFixed(digits)} ${UNITS[kind] ?? ""}`.trim();
}
