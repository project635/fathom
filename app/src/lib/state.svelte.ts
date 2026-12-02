// App-wide state (Svelte 5 runes). One object so components share it.

import type { Snapshot } from "../types/generated/Snapshot";
import type { Item } from "../types/generated/Item";
import type { Space } from "../types/generated/Space";
import { getAppInfo, getSnapshot, librarySnapshot, stickSpace, type AppInfo } from "./api";
import { live } from "./live.svelte";
import { lockNow, lockStatus } from "./lock";
import type { LockStatus } from "../types/generated/LockStatus";
import type { PageId } from "./pages";

export type Mode = "easy" | "pro";
export type Theme = "dark" | "light";

const THEME_KEY = "fathom.theme";
const MODE_KEY = "fathom.mode";

function stored<T extends string>(key: string, allowed: T[]): T | null {
  try {
    const v = localStorage.getItem(key) as T | null;
    return v && allowed.includes(v) ? v : null;
  } catch {
    return null;
  }
}

function save(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage can be unavailable; the choice just will not persist */
  }
}

class AppState {
  snapshot = $state<Snapshot | null>(null);
  info = $state<AppInfo | null>(null);
  error = $state<string | null>(null);
  page = $state<PageId>("overview");
  mode = $state<Mode>(stored(MODE_KEY, ["easy", "pro"]) ?? "easy");
  theme = $state<Theme>("dark");
  searchOpen = $state(false);
  /** The lock: null until checked; Fathom shows nothing else while locked. */
  lock = $state<LockStatus | null>(null);
  /** One line shown after unlocking (e.g. "recovery code used, 9 left"). */
  lockNote = $state<string | null>(null);
  /** Drives panel → Terminal ("Open in terminal") and → Hivewright: what to open. */
  openTerminalAt = $state<string | null>(null);
  openWindowsOn = $state<string | null>(null);
  /** Viewer mode: the saved hardware record on screen (null = newest). */
  record = $state<Item | null>(null);
  /** Viewer mode: no hardware record exists yet. */
  noRecord = $state(false);
  /** Viewer mode: the benchmark PC and stability run opened from Saved results. */
  focusKey = $state<string | null>(null);
  stabilityId = $state<string | null>(null);
  /** On the stick: FATHOM-DATA space, checked every minute for the "nearly full" banner. */
  space = $state<Space | null>(null);

  /** Under 10% (or 1 GB) free, a stability test or report may not fit. */
  get spaceLow(): boolean {
    const sp = this.space;
    return sp != null && (sp.free < sp.total * 0.1 || sp.free < 1024 ** 3);
  }

  /** Fathom for Windows (no tests; saved results). */
  get viewer(): boolean {
    return this.info?.viewer ?? false;
  }

  /** Fathom for Windows reading this PC live (the default there when available). */
  get live(): boolean {
    return this.info?.live ?? false;
  }

  get locked(): boolean {
    return this.lock == null || (this.lock.enabled && !this.lock.unlocked);
  }

  /** Start: check the lock first; load only once unlocked. */
  async start() {
    try {
      this.lock = await lockStatus();
    } catch {
      this.lock = { enabled: false, unlocked: true, wait_secs: 0, damaged: false, recovery_left: 0, location: null };
    }
    if (!this.locked) await this.load();
    else {
      // The lock screen follows the theme and offers the kiosk's power buttons.
      this.info = await getAppInfo().catch(() => null);
      this.theme = stored(THEME_KEY, ["dark", "light"]) ?? this.defaultTheme();
    }
  }

  async unlocked(note: string | null) {
    this.lockNote = note;
    this.lock = await lockStatus();
    await this.load();
  }

  /** Lock now: forget what is on screen until the next unlock. */
  async lockNow() {
    await lockNow();
    live.stop();
    this.snapshot = null;
    this.record = null;
    this.lock = await lockStatus();
  }

  async refreshLock() {
    this.lock = await lockStatus();
  }

  async load() {
    try {
      this.info = await getAppInfo();
      this.theme = stored(THEME_KEY, ["dark", "light"]) ?? this.defaultTheme();
      if (this.viewer && this.live) {
        // Fathom for Windows: this PC, live. Saved records open from Saved results.
        await this.showLive();
      } else if (this.viewer) {
        // A saved record has no live sensors: show its readings instead.
        live.stop();
        if (this.page === "overview") this.page = "results";
        try {
          this.snapshot = await getSnapshot();
          this.noRecord = false;
          live.frame = this.snapshot.sensors;
        } catch {
          this.snapshot = null;
          this.noRecord = true;
        }
      } else {
        this.snapshot = await getSnapshot();
        live.start();
        const check = () => stickSpace().then((sp) => (this.space = sp)).catch(() => {});
        void check();
        setInterval(check, 60_000);
      }
      this.error = null;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    }
  }

  /** Fathom for Windows: read this PC now, with live sensors. */
  async showLive() {
    this.record = null;
    this.noRecord = false;
    live.frame = null;
    live.stats = {};
    this.snapshot = await getSnapshot();
    live.start();
  }

  /** Viewer mode: show a saved hardware record on every hardware page. */
  async openRecord(item: Item) {
    live.stop();
    this.snapshot = await librarySnapshot(item.id);
    this.record = item;
    this.noRecord = false;
    live.frame = this.snapshot.sensors;
    live.stats = {};
    this.go("overview");
  }

  /** The kiosk has no OS theme to follow, so it starts dark. Elsewhere,
   *  follow the OS setting. */
  private defaultTheme(): Theme {
    if (this.info?.kiosk) return "dark";
    return matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }

  setMode(m: Mode) {
    this.mode = m;
    save(MODE_KEY, m);
  }

  toggleTheme() {
    this.theme = this.theme === "dark" ? "light" : "dark";
    save(THEME_KEY, this.theme);
  }

  go(p: PageId) {
    this.page = p;
    this.searchOpen = false;
  }
}

export const app = new AppState();
