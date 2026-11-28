// Helpers over the Rust insights engine's output (snapshot.insights). Pages
// show the findings for their own devices; the Insights page shows them all.

import type { Snapshot } from "../types/generated/Snapshot";
import type { Insight } from "../types/generated/Insight";

export function forPage(s: Snapshot, page: string, subject?: string | null): Insight[] {
  return s.insights.filter((i) => i.page === page && (subject === undefined || i.subject === subject));
}

export type Status = "good" | "watch" | "risk" | "unknown";

/** Overall status of one device from its findings. */
export function statusOf(found: Insight[], hasData: boolean): { level: Status; label: string } {
  if (found.some((i) => i.severity === "risk")) return { level: "risk", label: "At risk" };
  if (found.some((i) => i.severity === "watch")) return { level: "watch", label: "Keep an eye on it" };
  return hasData ? { level: "good", label: "Healthy" } : { level: "unknown", label: "Health not reported" };
}

export function counts(s: Snapshot) {
  return {
    risk: s.insights.filter((i) => i.severity === "risk").length,
    watch: s.insights.filter((i) => i.severity === "watch").length,
    info: s.insights.filter((i) => i.severity === "info").length,
  };
}
