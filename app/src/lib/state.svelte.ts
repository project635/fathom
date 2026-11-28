// App-wide state (Svelte 5 runes). One object so components share it.

import type { Snapshot } from "../types/generated/Snapshot";
import { getAppInfo, getSnapshot, type AppInfo } from "./api";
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

  async load() {
    try {
      this.info = await getAppInfo();
      this.theme = stored(THEME_KEY, ["dark", "light"]) ?? this.defaultTheme();
      this.snapshot = await getSnapshot();
      this.error = null;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    }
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
