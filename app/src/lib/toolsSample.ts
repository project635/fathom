// Browser preview of the stick's tools: a made-up PC with a Windows drive,
// a BitLocker drive and a data drive. Labelled as a preview in the pages.
// Nothing here runs on the stick.

import type { Disk } from "../types/generated/Disk";
import type { Partition } from "../types/generated/Partition";
import type { ScanReport } from "../types/generated/ScanReport";
import type { Finding } from "../types/generated/Finding";
import type { CleanResult } from "../types/generated/CleanResult";
import type { Tweak } from "../types/generated/Tweak";
import type { TweakView } from "../types/generated/TweakView";
import type { TweakAction } from "../types/generated/TweakAction";
import type { EditorRoot } from "../types/generated/EditorRoot";
import type { KeyView } from "../types/generated/KeyView";
import type { AdminAccount } from "../types/generated/AdminAccount";
import type { EditorChange } from "../types/generated/EditorChange";
import type { RegLoc } from "../types/generated/RegLoc";
import type { UndoSummary } from "../types/generated/UndoSummary";
import type { WinInfo } from "../types/generated/WinInfo";
import type { Risk } from "../types/generated/Risk";
import type { OpenWindows, TweakList } from "./tools";

const wait = (ms = 400) => new Promise((r) => setTimeout(r, ms));
const GB = 1e9;

const part = (p: Partial<Partition> & { name: string }): Partition => ({
  path: `/dev/${p.name}`,
  size: 0,
  fstype: null,
  label: null,
  uuid: null,
  part_label: null,
  role: null,
  mount: null,
  writable: false,
  unlocked_as: null,
  windows: null,
  win_state: null,
  ...p,
});

let disks: Disk[] = [
  {
    name: "nvme0n1",
    path: "/dev/nvme0n1",
    model: "Samsung SSD 990 PRO 1TB",
    size: 1000 * GB,
    transport: "nvme",
    removable: false,
    is_stick: false,
    partitions: [
      part({ name: "nvme0n1p1", size: 0.1 * GB, fstype: "vfat", role: "EFI System", uuid: "A1B2-C3D4" }),
      part({ name: "nvme0n1p2", size: 0.016 * GB, role: "Microsoft reserved" }),
      part({ name: "nvme0n1p3", size: 998 * GB, fstype: "ntfs", role: "Basic data", uuid: "01D9C0FFEE", windows: "Windows 11 Pro", win_state: "Ready" }),
      part({ name: "nvme0n1p4", size: 0.8 * GB, fstype: "ntfs", role: "Windows recovery", uuid: "02AB", win_state: "Ready" }),
    ],
  },
  {
    name: "sda",
    path: "/dev/sda",
    model: "ST2000DM008",
    size: 2000 * GB,
    transport: "sata",
    removable: false,
    is_stick: false,
    partitions: [part({ name: "sda1", size: 2000 * GB, fstype: "BitLocker", label: null, role: "Basic data", win_state: "Locked" })],
  },
  {
    name: "sdb",
    path: "/dev/sdb",
    model: "SanDisk Ultra",
    size: 64 * GB,
    transport: "usb",
    removable: true,
    is_stick: true,
    partitions: [part({ name: "sdb1", size: 4 * GB, fstype: "iso9660", label: "FATHOM" }), part({ name: "sdb3", size: 60 * GB, fstype: "exfat", label: "FATHOM-DATA" })],
  },
];

const find = (name: string) => disks.flatMap((d) => d.partitions).find((p) => p.name === name)!;

export async function drives(): Promise<Disk[]> {
  await wait();
  return structuredClone(disks);
}
export async function mount(name: string, write: boolean): Promise<string> {
  await wait();
  const p = find(name);
  if (p.win_state === "Hibernated" && write) throw new Error("Windows on this drive is hibernated or was shut down with Fast Startup, so changes are blocked.");
  p.mount = `/run/fathom-drives/mnt/${name}`;
  p.writable = write;
  return p.mount;
}
export async function unmount(name: string): Promise<void> {
  await wait();
  const p = find(name);
  p.mount = null;
  p.writable = false;
}
export async function unlock(name: string, key: string): Promise<void> {
  await wait(900);
  if (key.replace(/\D/g, "").length !== 48) throw new Error("That recovery key or password did not unlock the drive.");
  const p = find(name);
  p.unlocked_as = `/dev/mapper/fathom-${name}`;
  p.fstype = "BitLocker (ntfs)";
  p.label = "Backup";
  p.win_state = "Hibernated";
  p.windows = null;
}
export async function lock(name: string): Promise<void> {
  await wait();
  const p = find(name);
  Object.assign(p, { unlocked_as: null, mount: null, writable: false, fstype: "BitLocker", label: null, win_state: "Locked" });
}

// --- Terminal: an echo so the page can be designed -----------------------------------

type Out = (id: number, b: Uint8Array) => void;
let outFn: Out | null = null;
const enc = new TextEncoder();
export async function termOpen(cwd: string | null): Promise<number> {
  const id = Math.floor(Math.random() * 1e6);
  setTimeout(() => outFn?.(id, enc.encode(`Preview: no shell runs in the browser.\r\n\x1b[1;31mroot\x1b[0m@fathom:${cwd ?? "/root"}# `)), 50);
  return id;
}
export async function termWrite(id: number, data: string): Promise<void> {
  outFn?.(id, enc.encode(data.replace(/\r/g, "\r\n")));
}
export function onTerm(output: Out, _exit: (id: number) => void): () => void {
  outFn = output;
  return () => (outFn = null);
}

// --- Hivewright -------------------------------------------------------------------------

const info: WinInfo = {
  product: "Windows 11 Pro",
  display_version: "24H2",
  build: 26100,
  edition_id: "Professional",
  system_drive: "C",
  users: [
    { sid: "S-1-5-21-1-2-3-1001", name: "Sam", profile: "C:\\Users\\Sam", has_hive: true },
    { sid: "S-1-5-21-1-2-3-1002", name: "Alex", profile: "C:\\Users\\Alex", has_hive: true },
  ],
};
let open: OpenWindows | null = null;

export async function hwOpen(partition: string): Promise<OpenWindows> {
  await wait();
  const p = find(partition);
  if (!p.mount) throw new Error("Mount the partition first.");
  open = { partition, mount: p.mount, writable: p.writable, info };
  return open;
}
export async function hwClose() {
  open = null;
}
export async function hwCurrent(): Promise<OpenWindows | null> {
  if (open) open.writable = find(open.partition).writable;
  return open;
}

const loc = (root: "HKLM" | "HKCU", path: string): RegLoc => ({ root, path, view32: false });
const F = (f: Partial<Finding> & Pick<Finding, "id" | "category" | "category_name" | "title" | "reason">): Finding => ({
  risk: "Safe",
  fix: "DeleteValue",
  loc: loc("HKLM", "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run"),
  user: null,
  user_name: null,
  value: null,
  extra_values: [],
  startup: false,
  ...f,
});
let findings: Finding[] = [
  F({ id: "s1", category: "startup", category_name: "Startup entries", title: 'Startup item "OldSync"', reason: "Starts C:\\Program Files\\OldSync\\sync.exe, which no longer exists.", value: "OldSync", startup: true }),
  F({ id: "s2", category: "startup", category_name: "Startup entries", title: 'Startup item "Updater"', reason: "Starts C:\\Users\\Sam\\AppData\\Local\\Updater\\up.exe, which no longer exists.", loc: loc("HKCU", "Software\\Microsoft\\Windows\\CurrentVersion\\Run"), user: info.users[0].sid, user_name: "Sam", value: "Updater", startup: true }),
  F({ id: "a1", category: "apppaths", category_name: "App Paths", title: 'App Path "oldsync.exe"', reason: "Points to C:\\Program Files\\OldSync\\sync.exe, which no longer exists.", fix: "DeleteKey", loc: loc("HKLM", "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\oldsync.exe") }),
  F({ id: "m1", category: "muicache", category_name: "Program name cache", title: "Cached name for game.exe", reason: "Refers to C:\\Games\\Old\\game.exe, which no longer exists.", loc: loc("HKCU", "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache"), user: info.users[1].sid, user_name: "Alex", value: "C:\\Games\\Old\\game.exe.FriendlyAppName", extra_values: ["C:\\Games\\Old\\game.exe.ApplicationCompany"] }),
  F({ id: "u1", category: "uninstall", category_name: "Leftover program entries", title: '"OldSync 3.2"', reason: "Its uninstaller C:\\Program Files\\OldSync\\uninst.exe and install folder are gone, so it cannot be removed normally.", risk: "Review", fix: "DeleteKey", loc: loc("HKLM", "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OldSync") }),
  F({ id: "c1", category: "com", category_name: "COM / ActiveX classes", title: "COM class OldSync Shell Extension", reason: "Its InprocServer32 file C:\\Program Files\\OldSync\\shell.dll no longer exists.", risk: "Expert", fix: "DeleteKey", loc: loc("HKLM", "SOFTWARE\\Classes\\CLSID\\{1111}") }),
];

export async function hwScan(expert: boolean): Promise<ScanReport> {
  await wait(1200);
  const list = findings.filter((f) => expert || f.risk !== "Expert");
  const cats = [
    ["startup", "Startup entries", "Programs set to start with Windows that are no longer installed.", "Safe"],
    ["apppaths", "App Paths", "Shortcuts Windows uses to launch programs by name (Win+R) that point to missing files.", "Safe"],
    ["shareddlls", "Shared DLL records", "Reference counts for shared files that have already been removed.", "Safe"],
    ["muicache", "Program name cache", "Cached program names for apps that are no longer on this PC.", "Safe"],
    ["fonts", "Font registrations", "Fonts listed in the registry whose files were deleted.", "Safe"],
    ["installerfolders", "Installer folder records", "Folders Windows Installer remembers that no longer exist.", "Review"],
    ["uninstall", "Leftover program entries", "Programs listed in Settings > Apps whose uninstaller and folder are both gone.", "Review"],
    ["fileassoc", "Broken file types", "File extensions linked to a program type that was removed.", "Review"],
    ...(expert ? [["com", "COM / ActiveX classes", "Component registrations whose program file is missing. For experienced users.", "Expert"]] : []),
  ] as const;
  const score = list.length ? 96 : 100;
  return {
    findings: list,
    categories: cats.map(([id, name, description, risk]) => ({ id, name, description, risk: risk as Risk, count: list.filter((f) => f.category === id).length, error: null })),
    startup_items: 9,
    score,
    grade: "A",
    verdict: list.length ? `The registry is in good shape. ${list.filter((f) => f.risk === "Safe").length} safe items can be cleaned now.` : "The registry is in great shape. Nothing needs attention.",
    hive_sizes: [["SOFTWARE", 98_566_144], ["SYSTEM", 18_874_368], ["Sam (NTUSER.DAT)", 4_194_304]],
  };
}

const sessions: UndoSummary[] = [];
function record(label: string, n: number): string {
  const id = new Date().toISOString().replace(/\D/g, "").slice(0, 14);
  sessions.unshift({
    id,
    label,
    created: Math.floor(Date.now() / 1000),
    windows: "Windows 11 Pro (24H2)",
    windows_uuid: "01D9C0FFEE",
    fully_undone: false,
    changes: Array.from({ length: n }, (_, i) => ({ index: i, kind: "ValueChanged", what: "Value deleted", place: `Change ${i + 1}`, description: label, undone: false })),
  });
  return id;
}

export async function hwClean(chosen: Finding[]): Promise<CleanResult> {
  await wait(800);
  if (!open?.writable) throw new Error("Windows is mounted read-only. In Drives, choose Allow changes for this partition first.");
  findings = findings.filter((f) => !chosen.some((c) => c.id === f.id));
  return { cleaned: chosen.map((c) => c.id), failed: [], session: record(`Clean ${chosen.length} items`, chosen.length) };
}

let catalog: { tweaks: Tweak[]; categoryOrder: string[] } | null = null;
const state = new Map<string, boolean>();
export async function hwTweaks(user: string | null): Promise<TweakList> {
  if (!catalog) {
    // The catalog leaves out empty lists and defaults; the stick's Rust side fills them in.
    const raw = await (await fetch("/sample/tweaks.json")).json();
    catalog = {
      categoryOrder: raw.categoryOrder,
      tweaks: raw.tweaks.map((t: Partial<Tweak>) => ({
        kind: "toggle", restart: "none", risk: "low", common: false, minBuild: 0, maxBuild: 0, skipBuilds: null, minEdition: null,
        details: null, source: null, confirm: null, on: [], off: [], variables: [], apply: [], reset: [], ...t,
      })),
    };
  }
  const c = catalog!;
  const tweaks: TweakView[] = c.tweaks.map((t) => {
    const touchesUser = [...t.on, ...t.off, ...t.apply, ...t.reset].some((o) => o.root === "HKCU");
    const touchesMachine = [...t.on, ...t.off, ...t.apply, ...t.reset].some((o) => o.root !== "HKCU");
    const key = `${t.id}|${touchesUser ? user : ""}`;
    return {
      tweak: t,
      supported: t.minEdition !== "enterprise",
      edition_note: t.minEdition === "pro" ? "Pro, Enterprise and Education only" : t.minEdition === "enterprise" ? "Enterprise and Education only" : null,
      confirm_text: t.confirm ?? (t.risk === "high" ? `"${t.name}" is marked high risk: it can weaken security or stop some software or devices from working. Every change is backed up and can be undone from the Undo Center.` : null),
      touches_user: touchesUser,
      touches_machine: touchesMachine,
      on: t.kind === "toggle" && (!touchesUser || user) ? state.get(key) ?? false : null,
      values: Object.fromEntries(t.variables.map((v) => [v.id, v.default])),
    };
  });
  return { tweaks, categories: c.categoryOrder };
}
export async function hwTweakApply(id: string, action: TweakAction, users: string[]): Promise<string | null> {
  await wait(500);
  if (!open?.writable) throw new Error("Windows is mounted read-only. In Drives, choose Allow changes for this partition first.");
  for (const u of users.length ? users : [""]) state.set(`${id}|${u}`, action === "On");
  state.set(`${id}|`, action === "On");
  return record(`Tweak: ${id} (${typeof action === "string" ? action.toLowerCase() : "set"})`, Math.max(1, users.length));
}

// The built-in Administrator starts disabled, like a stock Windows.
let adminEnabled = false;
export async function hwAdminStatus(): Promise<AdminAccount> {
  return { present: true, enabled: adminEnabled, name: "Administrator" };
}
export async function hwAdminSet(enable: boolean): Promise<string | null> {
  await wait(400);
  if (!open?.writable) throw new Error("Windows is mounted read-only. In Drives, choose Allow changes for this partition first.");
  if (adminEnabled === enable) return null;
  adminEnabled = enable;
  return record(`Built-in Administrator: ${enable ? "enabled" : "disabled"}`, 1);
}

export async function hwEditorRoots(): Promise<EditorRoot[]> {
  return [
    { label: "HKEY_LOCAL_MACHINE\\SOFTWARE", loc: loc("HKLM", "SOFTWARE"), user: null },
    { label: "HKEY_LOCAL_MACHINE\\SYSTEM", loc: loc("HKLM", "SYSTEM"), user: null },
    { label: "HKEY_USERS\\.DEFAULT", loc: { root: "HKU", path: ".DEFAULT", view32: false }, user: null },
    ...info.users.map((u) => ({ label: `HKEY_CURRENT_USER for ${u.name}`, loc: loc("HKCU", ""), user: u.sid })),
  ];
}
export async function hwEditorKey(l: RegLoc, _user: string | null): Promise<KeyView> {
  await wait(150);
  const depth = l.path.split("\\").filter(Boolean).length;
  return {
    exists: true,
    modified: Math.floor(Date.now() / 1000) - 86400,
    subkeys: depth < 4 ? ["Microsoft", "Policies", "Classes", "Wow6432Node"].map((name, i) => ({ name, has_children: i < 3 })) : [],
    values: [
      { name: "", type_name: "REG_SZ", kind: 1, display: "(value not set)", edit: "", size: 0 },
      { name: "InstallDir", type_name: "REG_EXPAND_SZ", kind: 2, display: "%ProgramFiles%\\Example", edit: "%ProgramFiles%\\Example", size: 46 },
      { name: "Enabled", type_name: "REG_DWORD", kind: 4, display: "0x00000001 (1)", edit: "1", size: 4 },
      { name: "Blob", type_name: "REG_BINARY", kind: 3, display: "01 00 ff a0", edit: "01 00 ff a0", size: 4 },
    ],
  };
}
export async function hwEditorChange(_l: RegLoc, _u: string | null, c: EditorChange): Promise<string | null> {
  await wait(300);
  if (!open?.writable) throw new Error("Windows is mounted read-only. In Drives, choose Allow changes for this partition first.");
  return record(`Editor: ${typeof c === "string" ? c : Object.keys(c)[0]}`, 1);
}
export async function hwUndoList(): Promise<UndoSummary[]> {
  await wait(200);
  return structuredClone(sessions);
}
export async function hwUndo(id: string, index: number | null): Promise<UndoSummary> {
  await wait(500);
  const s = sessions.find((x) => x.id === id)!;
  for (const c of s.changes) if (index == null || c.index === index) c.undone = true;
  s.fully_undone = s.changes.every((c) => c.undone);
  return structuredClone(s);
}
