// The stick's tools: Drives, Terminal and Hivewright (offline registry).
// In a plain browser (npm run dev) everything is simulated from a small
// made-up PC, so the pages can be designed without the stick.

import type { Disk } from "../types/generated/Disk";
import type { WinInfo } from "../types/generated/WinInfo";
import type { ScanReport } from "../types/generated/ScanReport";
import type { Finding } from "../types/generated/Finding";
import type { CleanResult } from "../types/generated/CleanResult";
import type { TweakView } from "../types/generated/TweakView";
import type { TweakAction } from "../types/generated/TweakAction";
import type { EditorRoot } from "../types/generated/EditorRoot";
import type { KeyView } from "../types/generated/KeyView";
import type { EditorChange } from "../types/generated/EditorChange";
import type { AdminAccount } from "../types/generated/AdminAccount";
import type { RegLoc } from "../types/generated/RegLoc";
import type { UndoSummary } from "../types/generated/UndoSummary";
import { inTauri } from "./api";
import * as sim from "./toolsSample";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export interface OpenWindows {
  partition: string;
  mount: string;
  writable: boolean;
  info: WinInfo;
}

export interface TweakList {
  tweaks: TweakView[];
  categories: string[];
}

// --- Drives ---------------------------------------------------------------------------

export const drivesList = (): Promise<Disk[]> => (inTauri() ? call("drives_list") : sim.drives());
export const driveMount = (name: string, write: boolean): Promise<string> =>
  inTauri() ? call("drive_mount", { name, write }) : sim.mount(name, write);
export const driveUnmount = (name: string): Promise<void> => (inTauri() ? call("drive_unmount", { name }) : sim.unmount(name));
export const driveUnlock = (name: string, key: string): Promise<void> =>
  inTauri() ? call("drive_unlock", { name, key }) : sim.unlock(name, key);
export const driveLock = (name: string): Promise<void> => (inTauri() ? call("drive_lock", { name }) : sim.lock(name));

// --- Terminal -------------------------------------------------------------------------

export const termOpen = (cwd: string | null): Promise<number> => (inTauri() ? call("term_open", { cwd }) : sim.termOpen(cwd));
export const termWrite = (id: number, data: string): Promise<void> => (inTauri() ? call("term_write", { id, data }) : sim.termWrite(id, data));
export const termResize = (id: number, cols: number, rows: number): Promise<void> =>
  inTauri() ? call("term_resize", { id, cols, rows }) : Promise.resolve();
export const termClose = (id: number): Promise<void> => (inTauri() ? call("term_close", { id }) : Promise.resolve());

/** Terminal output and exit events (base64 bytes). Returns an unsubscribe function. */
export async function onTerm(
  output: (id: number, bytes: Uint8Array) => void,
  exit: (id: number) => void,
): Promise<() => void> {
  if (!inTauri()) return sim.onTerm(output, exit);
  const { listen } = await import("@tauri-apps/api/event");
  const decode = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
  const a = await listen<{ id: number; data: string }>("term-output", (e) => output(e.payload.id, decode(e.payload.data)));
  const b = await listen<{ id: number }>("term-exit", (e) => exit(e.payload.id));
  return () => {
    a();
    b();
  };
}

// --- Hivewright -----------------------------------------------------------------------

export const hwOpen = (partition: string): Promise<OpenWindows> => (inTauri() ? call("hw_open", { partition }) : sim.hwOpen(partition));
export const hwClose = (): Promise<void> => (inTauri() ? call("hw_close") : sim.hwClose());
export const hwCurrent = (): Promise<OpenWindows | null> => (inTauri() ? call("hw_current") : sim.hwCurrent());
export const hwScan = (expert: boolean): Promise<ScanReport> => (inTauri() ? call("hw_scan", { expert }) : sim.hwScan(expert));
export const hwClean = (findings: Finding[]): Promise<CleanResult> => (inTauri() ? call("hw_clean", { findings }) : sim.hwClean(findings));
export const hwTweaks = (user: string | null): Promise<TweakList> => (inTauri() ? call("hw_tweaks", { user }) : sim.hwTweaks(user));
export const hwTweakApply = (id: string, action: TweakAction, users: string[]): Promise<string | null> =>
  inTauri() ? call("hw_tweak_apply", { id, action, users }) : sim.hwTweakApply(id, action, users);

export const hwAdminStatus = (): Promise<AdminAccount> => (inTauri() ? call("hw_admin_status") : sim.hwAdminStatus());
export const hwAdminSet = (enable: boolean): Promise<string | null> =>
  inTauri() ? call("hw_admin_set", { enable }) : sim.hwAdminSet(enable);
export const hwEditorRoots = (): Promise<EditorRoot[]> => (inTauri() ? call("hw_editor_roots") : sim.hwEditorRoots());
export const hwEditorKey = (loc: RegLoc, user: string | null): Promise<KeyView> =>
  inTauri() ? call("hw_editor_key", { loc, user }) : sim.hwEditorKey(loc, user);
export const hwEditorChange = (loc: RegLoc, user: string | null, change: EditorChange): Promise<string | null> =>
  inTauri() ? call("hw_editor_change", { loc, user, change }) : sim.hwEditorChange(loc, user, change);
export const hwUndoList = (): Promise<UndoSummary[]> => (inTauri() ? call("hw_undo_list") : sim.hwUndoList());
export const hwUndo = (id: string, index: number | null): Promise<UndoSummary> =>
  inTauri() ? call("hw_undo", { id, index }) : sim.hwUndo(id, index);

/** Error text from a rejected command. */
export const errText = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** "1.0 TB", "512 GB"… (decimal, as drive makers label them). */
export function size(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1000 && i < units.length - 1) {
    v /= 1000;
    i++;
  }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

export type { AdminAccount } from "../types/generated/AdminAccount";
