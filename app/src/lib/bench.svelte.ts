// Benchmark state for the Benchmarks page: the saved history, the run in
// progress (polled while it runs), and how each result compares with what
// the hardware allows and with this PC's previous run.

import { benchCancel, benchHistory, benchStart, benchStatus } from "./api";
import type { BenchRun } from "../types/generated/BenchRun";
import type { BenchResult } from "../types/generated/BenchResult";
import type { BenchStatus } from "../types/generated/BenchStatus";

export const bench = $state({
  history: [] as BenchRun[],
  status: null as BenchStatus | null,
  loaded: false,
  error: null as string | null,
});

let timer: ReturnType<typeof setTimeout> | null = null;

export async function loadBench(): Promise<void> {
  try {
    bench.history = await benchHistory();
    bench.status = await benchStatus();
    bench.error = null;
    if (bench.status.running) poll();
  } catch (e) {
    bench.error = e instanceof Error ? e.message : String(e);
  }
  bench.loaded = true;
}

/** Poll twice a second while a run is going; reload history when it ends. */
function poll() {
  if (timer) clearTimeout(timer);
  timer = setTimeout(async () => {
    try {
      bench.status = await benchStatus();
    } catch (e) {
      bench.error = e instanceof Error ? e.message : String(e);
    }
    if (bench.status?.running) poll();
    else {
      timer = null;
      bench.history = await benchHistory().catch(() => bench.history);
    }
  }, 500);
}

export async function startBench(tests: string[]): Promise<void> {
  bench.error = null;
  try {
    await benchStart(tests);
    bench.status = await benchStatus();
    poll();
  } catch (e) {
    bench.error = e instanceof Error ? e.message : String(e);
  }
}

export async function stopBench(): Promise<void> {
  await benchCancel().catch(() => {});
  bench.status = await benchStatus().catch(() => bench.status);
}

/** This PC's saved runs, newest first. */
export function runsFor(key: string | null | undefined): BenchRun[] {
  return key ? bench.history.filter((r) => r.machine.key === key) : [];
}

/** Newest value of each test on this PC: results of the current/last run
 *  in this session first, then saved runs. Each entry also carries the
 *  measurement before it, for "since last time". */
export interface Latest {
  result: BenchResult;
  at: string;
  previous: { value: number; at: string } | null;
}

export function latestFor(key: string | null | undefined, live: BenchRun | null): Map<string, Latest> {
  const runs = [...(live ? [live] : []), ...runsFor(key)];
  const out = new Map<string, Latest>();
  for (const run of runs) {
    for (const r of run.results) {
      const seen = out.get(r.id);
      if (!seen) out.set(r.id, { result: r, at: run.started_at, previous: null });
      else if (!seen.previous && run.started_at !== seen.at) seen.previous = { value: r.value, at: run.started_at };
    }
  }
  return out;
}

export type Tone = "good" | "watch" | "neutral";

/** One plain sentence about a result, and how much it matters. */
export function verdict(l: Latest): { text: string; tone: Tone } {
  const r = l.result;
  if (r.theoretical && r.id === "memory.read" && r.value / r.theoretical < 0.5) {
    return { text: "Lower than this memory should reach. Check that the modules run in dual channel and at their rated speed (Memory page).", tone: "watch" };
  }
  if (!l.previous) return { text: "First run on this PC.", tone: "neutral" };
  const change = (r.higher_is_better ? r.value / l.previous.value - 1 : l.previous.value / r.value - 1) * 100;
  const when = shortDate(l.previous.at);
  if (Math.abs(change) <= 5) return { text: `About the same as on ${when}.`, tone: "good" };
  if (change > 0) return { text: `${change.toFixed(0)}% better than on ${when}.`, tone: "good" };
  return { text: `${(-change).toFixed(0)}% worse than on ${when}. Heat or background work can cause this; run it again to check.`, tone: "watch" };
}

export function shortDate(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

/** Numbers to 3 significant digits, with thousands separators. */
export function fmtScore(v: number): string {
  const a = Math.abs(v);
  const digits = a >= 100 ? 0 : a >= 10 ? 1 : 2;
  return v.toLocaleString(undefined, { minimumFractionDigits: digits, maximumFractionDigits: digits });
}

/** Group of a test id that runs together with its siblings: "cpu.aes.one" -> "cpu.aes". */
export function runTarget(id: string): string {
  return id.startsWith("cpu.") ? id.split(".").slice(0, 2).join(".") : id;
}
