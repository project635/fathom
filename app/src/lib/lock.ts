// The lock (Security page and unlock screen). In a plain browser, ?lock
// previews a locked Fathom: PIN 482913 unlocks it, and setup can be walked
// through (any 6 digits confirm the code there).

import type { LockStatus } from "../types/generated/LockStatus";
import type { UnlockResult } from "../types/generated/UnlockResult";
import type { Pairing } from "../types/generated/Pairing";
import { inTauri } from "./api";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

const preview = typeof location !== "undefined" && new URLSearchParams(location.search).has("lock");
const sim = { enabled: preview, unlocked: !preview, failures: 0, recovery: 10 };
const status = (): LockStatus => ({
  enabled: sim.enabled,
  unlocked: sim.unlocked,
  wait_secs: 0,
  damaged: false,
  recovery_left: sim.recovery,
  location: "E:\\Fathom\\lock.json (preview)",
});
const codes = () => Array.from({ length: 10 }, (_, i) => `AB${i}C-D${i}EF`);

export const lockStatus = (): Promise<LockStatus> => (inTauri() ? call("lock_status") : Promise.resolve(status()));

export async function lockUnlock(input: string): Promise<UnlockResult> {
  if (inTauri()) return call("lock_unlock", { input });
  const ok = input.replace(/\s/g, "") === "482913";
  sim.unlocked ||= ok;
  return { ok, method: ok ? "Pin" : null, wait_secs: 0, message: ok ? null : "That is not right. Try again." };
}
export const lockNow = (): Promise<void> => (inTauri() ? call("lock_now") : Promise.resolve(void (sim.unlocked = false)));
export const lockPairStart = (): Promise<Pairing> =>
  inTauri()
    ? call("lock_pair_start")
    : Promise.resolve({
        secret: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
        uri: "otpauth://totp/Fathom:Fathom%20stick?secret=JBSWY3DPEHPK3PXP&issuer=Fathom",
        qr_svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 21 21" width="240" height="240"><rect width="21" height="21" fill="#fff"/><path d="M1 1h7v7H1zM13 1h7v7h-7zM1 13h7v7H1z" fill="none" stroke="#000"/><text x="10.5" y="12" font-size="2" text-anchor="middle">preview</text></svg>`,
      });
export async function lockPairFinish(code: string, pin: string): Promise<string[]> {
  if (inTauri()) return call("lock_pair_finish", { code, pin });
  if (!/^\d{6}$/.test(code.trim())) throw new Error("Enter the 6-digit code the app shows.");
  if (!/^\d{6,12}$/.test(pin)) throw new Error("The PIN must be 6 to 12 digits.");
  Object.assign(sim, { enabled: true, unlocked: true, recovery: 10 });
  return codes();
}
export const lockChangePin = (pin: string): Promise<void> => (inTauri() ? call("lock_change_pin", { pin }) : Promise.resolve());
export const lockNewRecovery = (): Promise<string[]> =>
  inTauri() ? call("lock_new_recovery") : Promise.resolve(void (sim.recovery = 10)).then(codes);
export async function lockDisable(input: string): Promise<void> {
  if (inTauri()) return call("lock_disable", { input });
  if (input.replace(/\s/g, "") !== "482913") throw new Error("That is not right.");
  Object.assign(sim, { enabled: false, unlocked: true });
}
