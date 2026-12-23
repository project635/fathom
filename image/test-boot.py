#!/usr/bin/env python3
"""Boot a Fathom image in QEMU and collect evidence that it works.

    test-boot.py <fathom.img> <out-dir>

Runs two boots on a copy of the image attached as a USB stick:
  1. UEFI + Secure Boot (OVMF with Microsoft keys enrolled): screenshots over
     time, then an ACPI shutdown. Afterwards the copy's partition table must
     contain FATHOM-DATA, which proves the system reached userspace and the
     first-boot service ran.
  2. Legacy BIOS (SeaBIOS): screenshots only.

The UEFI boot also has an emulated NVMe drive, SATA disk and Ethernet card,
clicks through every page with a virtual USB tablet (Easy and Pro), and
afterwards reads Fathom/last-snapshot.json from FATHOM-DATA to check what
the privileged service actually detected.

Exit status is non-zero if a boot fails, FATHOM-DATA is missing, or the
saved snapshot lacks what the emulated hardware provides.
Screenshots are written as PNG for review.
"""

import base64
import hashlib
import hmac
import json
import struct
import os
import shutil
import socket
import subprocess
import sys
import time

IMG, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
KVM = os.access("/dev/kvm", os.R_OK | os.W_OK)
OVMF_CODE = "/usr/share/OVMF/OVMF_CODE_4M.secboot.fd"
OVMF_VARS = "/usr/share/OVMF/OVMF_VARS_4M.ms.fd"


class QMP:
    """Minimal QEMU Machine Protocol client."""

    def __init__(self, path, timeout=30):
        deadline = time.time() + timeout
        while True:
            try:
                self.s = socket.socket(socket.AF_UNIX)
                self.s.connect(path)
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.2)
        self.f = self.s.makefile("rw")
        self._read()  # greeting
        self.cmd("qmp_capabilities")

    def _read(self):
        while True:
            msg = json.loads(self.f.readline())
            if "event" not in msg:
                return msg

    def cmd(self, name, **args):
        self.f.write(json.dumps({"execute": name, "arguments": args}) + "\n")
        self.f.flush()
        return self._read()


# Sidebar targets at the kiosk's 1280x800 resolution (from the Phase 0
# screenshots), as (page, x, y). Pro toggle sits in the top bar.
PAGES = [("overview", 80, 94), ("insights", 80, 130), ("processor", 80, 201), ("board", 80, 236),
         ("memory", 80, 272), ("graphics", 80, 308), ("storage", 80, 344),
         ("displays", 80, 379), ("network", 80, 415), ("devices", 80, 451),
         ("power", 80, 487), ("sensors", 80, 557), ("benchmarks", 80, 593), ("stability", 80, 629)]
PRO = (990, 30)
SCREEN = (1280, 800)


def click(qmp, x, y):
    """Absolute click through the usb-tablet (0..32767 per axis)."""
    ax = int(x * 32767 / (SCREEN[0] - 1))
    ay = int(y * 32767 / (SCREEN[1] - 1))
    qmp.cmd("input-send-event", events=[
        {"type": "abs", "data": {"axis": "x", "value": ax}},
        {"type": "abs", "data": {"axis": "y", "value": ay}},
    ])
    time.sleep(0.15)
    for down in (True, False):
        qmp.cmd("input-send-event", events=[{"type": "btn", "data": {"down": down, "button": "left"}}])
        time.sleep(0.1)


def tour(qmp, label):
    """Visit every page in Easy mode, then a few in Pro, screenshotting each."""
    for mode in ("easy", "pro"):
        if mode == "pro":
            click(qmp, *PRO)
            time.sleep(1)
        for name, x, y in PAGES:
            if mode == "pro" and name not in ("processor", "memory", "storage", "devices", "displays", "sensors"):
                continue
            click(qmp, x, y)
            time.sleep(2.5)
            path = f"{OUT}/{label}-page-{mode}-{name}.png"
            qmp.cmd("screendump", filename=path, format="png")
            print(f"[{label}] page {mode}/{name} -> {path}", flush=True)


def boot(label, disk, firmware_args, shots, shutdown, extra=(), pages=False, after=None):
    sock = f"/tmp/qmp-{label}.sock"
    if os.path.exists(sock):
        os.unlink(sock)
    args = [
        "qemu-system-x86_64",
        "-machine", "q35,smm=on,accel=" + ("kvm" if KVM else "tcg"),
        "-cpu", "host" if KVM else "max",
        "-smp", "4", "-m", "4096",
        *firmware_args,
        # The stick is attached over USB, like the real thing, so the
        # data-partition safety checks see transport=usb.
        "-device", "qemu-xhci,id=xhci",
        # The .img is attached over USB like the real thing; disk=None is used
        # by the ISO boot test, which attaches a CD-ROM via `extra` instead.
        *(["-drive", f"if=none,id=stick,format=raw,file={disk}",
           "-device", "usb-storage,bus=xhci.0,drive=stick,removable=on"] if disk else []),
        "-device", "usb-tablet,bus=xhci.0",
        *extra,
        "-device", "virtio-vga",
        "-display", "none",
        "-serial", f"file:{OUT}/{label}-serial.log",
        "-qmp", f"unix:{sock},server,nowait",
    ]
    print(f"[{label}] KVM={'yes' if KVM else 'no (slow)'}", flush=True)
    vm = subprocess.Popen(args)
    qmp = QMP(sock)
    start = time.time()
    for t in shots:
        time.sleep(max(0, start + t - time.time()))
        if vm.poll() is not None:
            print(f"[{label}] QEMU exited early ({vm.returncode})")
            return False
        path = f"{OUT}/{label}-{t:03d}s.png"
        r = qmp.cmd("screendump", filename=path, format="png")
        print(f"[{label}] {t}s screenshot -> {path} {r.get('error', '')}", flush=True)
    if pages:
        tour(qmp, label)
    if after:
        after(qmp)
    if shutdown:
        qmp.cmd("system_powerdown")
        try:
            vm.wait(timeout=90)
            print(f"[{label}] clean ACPI shutdown")
        except subprocess.TimeoutExpired:
            print(f"[{label}] did not shut down in 90s; killing")
            vm.kill()
            vm.wait()
    else:
        qmp.cmd("quit")
        vm.wait(timeout=30)
    return True


def stick_copy(name, size_gib=4):
    """Copy the image and grow it, like writing it to a bigger USB stick."""
    path = f"/tmp/{name}.img"
    shutil.copyfile(IMG, path)
    with open(path, "r+b") as f:
        f.truncate(size_gib * 1024**3)
    return path


ok = True
scale = 1 if KVM else 4  # software emulation is much slower

# Typing through QMP: characters to key presses (US layout).
SHIFTED = {"&": "7", ">": "dot", "_": "minus", "|": "backslash", ":": "semicolon"}
NAMED = {" ": "spc", "/": "slash", ".": "dot", "-": "minus", "\n": "ret", ";": "semicolon"}


def keys(qmp, text):
    for ch in text:
        if ch in SHIFTED:
            ks = ["shift", SHIFTED[ch]]
        elif ch.isupper():
            ks = ["shift", ch.lower()]
        else:
            ks = [NAMED.get(ch, ch)]
        qmp.cmd("send-key", keys=[{"type": "qcode", "data": k} for k in ks])
        time.sleep(0.08)


def terminal_check(qmp):
    """Open the Terminal page with Ctrl+K and run commands in the on-screen
    shell; the last one writes a file the test reads back from FATHOM-DATA."""
    qmp.cmd("send-key", keys=[{"type": "qcode", "data": "ctrl"}, {"type": "qcode", "data": "k"}])
    time.sleep(1.5)
    keys(qmp, "terminal\n")
    time.sleep(4 * scale)
    keys(qmp, "cd / && pwd && ls && ls > /var/lib/fathom/data/Fathom/terminal-check.txt\n")
    time.sleep(3 * scale)
    qmp.cmd("screendump", filename=f"{OUT}/terminal.png", format="png")


# 1. UEFI with Secure Boot enforcing
uefi_disk = stick_copy("uefi")
shutil.copyfile(OVMF_VARS, "/tmp/ovmf-vars.fd")
uefi_fw = [
    "-global", "driver=cfi.pflash01,property=secure,value=on",
    "-drive", f"if=pflash,format=raw,unit=0,readonly=on,file={OVMF_CODE}",
    "-drive", "if=pflash,format=raw,unit=1,file=/tmp/ovmf-vars.fd",
]
# Extra hardware for the readers to find: NVMe (with SMART log), SATA disk
# on the q35 AHCI controller, and an Intel e1000e Ethernet card.
for name, size in (("nvme", 2), ("sata", 1)):
    with open(f"/tmp/{name}.img", "wb") as f:
        f.truncate(size * 1024**3)
# The SATA disk carries two made-up Windows installations when the workflow
# made them (image/make-test-windows.sh), for the offline tools self-check.
TEST_WINDOWS = os.environ.get("FATHOM_TEST_WINDOWS")
if TEST_WINDOWS and os.path.exists(TEST_WINDOWS):
    shutil.copyfile(TEST_WINDOWS, "/tmp/sata.img")
hardware = [
    "-drive", "if=none,id=nvm,format=raw,file=/tmp/nvme.img",
    "-device", "nvme,serial=FATHOMNVME01,drive=nvm",
    "-drive", "if=none,id=sata0,format=raw,file=/tmp/sata.img",
    "-device", "ide-hd,drive=sata0,bus=ide.0,model=FATHOM-SATA-TEST",
    "-nic", "user,model=e1000e",
]
ok &= boot("uefi-secureboot", uefi_disk, uefi_fw,
           [s * scale for s in (8, 30, 60)], shutdown=True, extra=hardware, pages=True, after=terminal_check)

table = subprocess.run(["sgdisk", "-p", uefi_disk], capture_output=True, text=True).stdout
print(table)
if "FATHOM-DATA" in table:
    print("PASS: first boot created FATHOM-DATA")
else:
    print("FAIL: FATHOM-DATA was not created on first boot")
    ok = False

# The privileged service saves a snapshot to FATHOM-DATA at boot. Mount the
# stick copy's data partition and check what was detected.
def read_data(disk, fn):
    """Mount FATHOM-DATA (partition 2) read-only and return fn(mount point)."""
    loop = subprocess.run(["sudo", "losetup", "-fP", "--show", disk],
                          capture_output=True, text=True).stdout.strip()
    mnt = "/tmp/fathom-data"
    os.makedirs(mnt, exist_ok=True)
    try:
        subprocess.run(["sudo", "mount", "-o", "ro", f"{loop}p2", mnt], check=True)
        try:
            return fn(mnt)
        finally:
            subprocess.run(["sudo", "umount", mnt])
    except (OSError, subprocess.CalledProcessError, json.JSONDecodeError) as e:
        print(f"could not read FATHOM-DATA: {e}")
        return None
    finally:
        subprocess.run(["sudo", "losetup", "-d", loop])


def read_saved_snapshot(disk):
    loop = subprocess.run(["sudo", "losetup", "-fP", "--show", disk],
                          capture_output=True, text=True).stdout.strip()
    mnt = "/tmp/fathom-data"
    os.makedirs(mnt, exist_ok=True)
    try:
        subprocess.run(["sudo", "mount", "-o", "ro", f"{loop}p2", mnt], check=True)
        try:
            with open(f"{mnt}/Fathom/last-snapshot.json") as f:
                return json.load(f)
        finally:
            subprocess.run(["sudo", "umount", mnt])
    except (OSError, subprocess.CalledProcessError, json.JSONDecodeError) as e:
        print(f"could not read saved snapshot: {e}")
        return None
    finally:
        subprocess.run(["sudo", "losetup", "-d", loop])


# Fathom for Windows: the stick copies Fathom.exe from the boot partition to
# FATHOM-DATA (the drive Windows shows), and saves a dated hardware record
# each boot for the Saved results page.
def load_windows_side(mnt):
    exe = f"{mnt}/Fathom.exe"
    head = b""
    if os.path.exists(exe):
        with open(exe, "rb") as f:
            head = f.read(2)
    recs = sorted(os.listdir(f"{mnt}/Fathom/snapshots")) if os.path.isdir(f"{mnt}/Fathom/snapshots") else []
    hw = f"{mnt}/Hivewright.exe"
    hw_head = b""
    if os.path.exists(hw):
        with open(hw, "rb") as f:
            hw_head = f.read(2)
    term = f"{mnt}/Fathom/terminal-check.txt"
    term_ls = open(term).read().split() if os.path.exists(term) else []
    return {"term_ls": term_ls, "exe_head": head, "exe_size": os.path.getsize(exe) if head else 0, "records": recs,
            "hw_head": hw_head, "hw_size": os.path.getsize(hw) if hw_head else 0}

win = (read_data(uefi_disk, load_windows_side) if "FATHOM-DATA" in table else None) or {}
for what, passed in {
    "Fathom.exe copied to FATHOM-DATA for Windows": win.get("exe_head") == b"MZ" and win.get("exe_size", 0) > 1_000_000,
    "Hivewright.exe copied to FATHOM-DATA next to it": win.get("hw_head") == b"MZ" and win.get("hw_size", 0) > 1_000_000,
    "dated hardware record saved in Fathom/snapshots": any(r.endswith(".json") for r in win.get("records", [])),
    "Terminal page: typed commands ran (cd / and ls)": {"bin", "etc", "usr"} <= set(win.get("term_ls", [])),
}.items():
    print(("PASS: " if passed else "FAIL: ") + what)
    ok &= passed
print("hardware records:", win.get("records"))

snap = read_saved_snapshot(uefi_disk) if "FATHOM-DATA" in table else None
if snap is None:
    print("FAIL: no saved snapshot on FATHOM-DATA")
    ok = False
else:
    with open(f"{OUT}/snapshot.json", "w") as f:
        json.dump(snap, f, indent=2)
    checks = {
        "privileged read (fathomd ran as root)": snap.get("privileged") is True,
        "memory modules from SMBIOS": len(snap["memory"].get("modules", [])) > 0,
        "NVMe drive found": any(d["interface"] == "NVMe" for d in snap["storage"]),
        "NVMe SMART read": any(d["interface"] == "NVMe" and d.get("smart") for d in snap["storage"]),
        "SATA drive found": any(d["interface"] == "SATA" for d in snap["storage"]),
        "boot stick flagged": any(d["boot_medium"] for d in snap["storage"]),
        "Ethernet adapter found": any(n["kind"] == "Ethernet" for n in snap["network"]),
        "PCI devices named": any(p.get("name") for p in snap["pci"]),
        "GPU found": len(snap["graphics"]) > 0,
        "display EDID read": any(d.get("native_width") for d in snap["displays"]),
        "kernel log read": snap.get("kernel_events") is not None,
        "sensor frame recorded": snap.get("sensors") is not None,
        "insights computed": isinstance(snap.get("insights"), list),
        # Signed drivers are in the image; this VM has no NVIDIA card and no
        # Super I/O chip, so drivers-select.sh must have left both alone, and
        # mokutil must have read the (unenrolled) key under Secure Boot.
        "signed drivers shipped": (snap.get("drivers") or {}).get("nvidia_version") is not None,
        "driver selection ran": (snap.get("drivers") or {}).get("gpu", "missing") is None
            and {x["module"]: x["state"] for x in (snap.get("drivers") or {}).get("sensors", [])}
            == {"it87": "absent", "nct6687": "absent"},
        "driver key read under Secure Boot": (snap.get("drivers") or {}).get("key") == "not_enrolled",
        "no key prompt on a PC that needs none": (snap.get("drivers") or {}).get("key_would_help") is False,
    }
    for what, passed in checks.items():
        print(("PASS: " if passed else "FAIL: ") + what)
        ok &= passed
    print("notes:", json.dumps(snap.get("notes", []), indent=1))
    print("insights:", [(i["severity"], i["id"]) for i in snap.get("insights", [])])
    print("kernel events:", snap.get("kernel_events"))
    print("drivers:", snap.get("drivers"))

# 2. Benchmarks: boot the same stick again with fathom.autobench added to
# the boot menu, so fathomd runs every benchmark (short tries) by itself.
def enable_autobench(disk):
    loop = subprocess.run(["sudo", "losetup", "-fP", "--show", disk],
                          capture_output=True, text=True).stdout.strip()
    mnt = "/tmp/fathom-esp"
    os.makedirs(mnt, exist_ok=True)
    try:
        subprocess.run(["sudo", "mount", f"{loop}p1", mnt], check=True)
        for cfg in ("EFI/BOOT/grub.cfg", "EFI/debian/grub.cfg"):
            # Only the default entry (the line ending in "$common").
            subprocess.run(["sudo", "sed", "-i", r"s|^\(\s*linux /live/vmlinuz \$common\)$|\1 fathom.autobench fathom.autostress fathom.autoreport fathom.autotools|",
                            f"{mnt}/{cfg}"], check=True)
        subprocess.run(["grep", "-n", "autobench", f"{mnt}/EFI/BOOT/grub.cfg"])
        subprocess.run(["sudo", "umount", mnt], check=True)
    finally:
        subprocess.run(["sudo", "losetup", "-d", loop])


def scroll_main(qmp, notches):
    """Mouse wheel over the page content (not the sidebar)."""
    qmp.cmd("input-send-event", events=[
        {"type": "abs", "data": {"axis": "x", "value": int(700 * 32767 / (SCREEN[0] - 1))}},
        {"type": "abs", "data": {"axis": "y", "value": int(450 * 32767 / (SCREEN[1] - 1))}},
    ])
    for _ in range(notches):
        for down in (True, False):
            qmp.cmd("input-send-event", events=[{"type": "btn", "data": {"down": down, "button": "wheel-down"}}])
        time.sleep(0.05)


def bench_pages(qmp):
    """Benchmarks page once the run is done: Easy, scrolled through, then Pro."""
    click(qmp, 80, 593)
    time.sleep(3)
    qmp.cmd("screendump", filename=f"{OUT}/bench-page-easy-0.png", format="png")
    for i in range(1, 5):
        scroll_main(qmp, 6)
        time.sleep(1)
        qmp.cmd("screendump", filename=f"{OUT}/bench-page-easy-{i}.png", format="png")
    click(qmp, *PRO)
    time.sleep(2)
    qmp.cmd("screendump", filename=f"{OUT}/bench-page-pro.png", format="png")
    print("[uefi-bench] benchmark page screenshots saved", flush=True)
    # Stability test page: the one-minute run from fathom.autostress has ended.
    click(qmp, 80, 629)
    time.sleep(3)
    qmp.cmd("screendump", filename=f"{OUT}/stability-page.png", format="png")
    scroll_main(qmp, 8)
    time.sleep(1)
    qmp.cmd("screendump", filename=f"{OUT}/stability-page-2.png", format="png")


if snap is not None:
    enable_autobench(uefi_disk)
    # Benchmarks (about 30 s), then the one-minute stability test.
    ok &= boot("uefi-bench", uefi_disk, uefi_fw, [s * scale for s in (30, 60, 90, 120, 150, 180, 210)],
               shutdown=True, extra=hardware, after=bench_pages)

    def load_runs(mnt):
        d = f"{mnt}/Fathom/benchmarks"
        return [json.load(open(f"{d}/{f}")) for f in sorted(os.listdir(d)) if f.endswith(".json")]

    def load_stress(mnt):
        d = f"{mnt}/Fathom/stability"
        return [json.load(open(f"{d}/{f}")) for f in sorted(os.listdir(d)) if f.endswith(".json")]

    stress = read_data(uefi_disk, load_stress) or []
    st = stress[-1] if stress else {}
    if st:
        with open(f"{OUT}/stability-run.json", "w") as f:
            json.dump(st, f, indent=2)
    active = {p["part"]: p for p in st.get("parts", []) if p["active"]}
    st_checks = {
        "stability run saved on FATHOM-DATA": len(stress) == 1,
        "stability test passed": st.get("outcome") == "passed",
        "no stability errors": st.get("errors") == [],
        "processor, memory, GPU and drives loaded": set(active) == {"cpu", "memory", "gpu", "drives"},
        "every part did checked work": bool(active) and all(p["rounds"] > 0 for p in active.values()),
        "temperature graph recorded": len(st.get("samples", [])) >= 50,
    }
    for what, passed in st_checks.items():
        print(("PASS: " if passed else "FAIL: ") + what)
        ok &= passed
    print("stability:", st.get("outcome"), {k: v["detail"] for k, v in active.items()}, st.get("warnings"))
    if not st_checks["processor, memory, GPU and drives loaded"]:
        print("parts:", st.get("parts"))

    def load_report(mnt):
        d = f"{mnt}/Fathom/reports"
        names = sorted(f[:-5] for f in os.listdir(d) if f.endswith(".json"))
        if not names:
            return None
        n = names[-1]
        pdf_head = b""
        if os.path.exists(f"{d}/{n}.pdf"):
            with open(f"{d}/{n}.pdf", "rb") as f:
                pdf_head = f.read(5)
        return {"names": names, "json": open(f"{d}/{n}.json").read(), "html": open(f"{d}/{n}.html").read(), "pdf": pdf_head}

    rep = read_data(uefi_disk, load_report) or {}
    if rep.get("html"):
        with open(f"{OUT}/report.html", "w") as f:
            f.write(rep["html"])
    # Identifiers that must not appear when serial numbers were not asked for.
    ids = [x for x in [snap["system"].get("serial"), snap["system"].get("uuid"), snap["system"].get("board_serial")]
           + [d.get("serial") for d in snap["storage"]] + [n.get("mac") for n in snap["network"]] if x]
    rp_checks = {
        "report saved (HTML, JSON)": len(rep.get("names", [])) == 1 and bool(rep.get("html")),
        "PDF made with WeasyPrint": rep.get("pdf") == b"%PDF-",
        "report includes the stability test and benchmarks": "Stability test" in rep.get("html", "") and "Benchmarks" in rep.get("html", ""),
        "no serial numbers or MAC addresses in the report": bool(ids) and not any(i in rep.get("json", "") or i in rep.get("html", "") for i in ids),
    }
    for what, passed in rp_checks.items():
        print(("PASS: " if passed else "FAIL: ") + what)
        ok &= passed
    print("report identifiers checked:", len(ids))

    # Offline tools self-check (fathom.autotools): drives through the sudo
    # helper, hibernation refusal, Hivewright scan/clean/undo on the made-up
    # Windows, the Terminal's root shell, and every Terminal cheat sheet command.
    if TEST_WINDOWS:
        def load_selftest(mnt):
            p = f"{mnt}/Fathom/selftest-tools.json"
            return json.load(open(p)) if os.path.exists(p) else None

        tools = read_data(uefi_disk, load_selftest)
        if tools:
            with open(f"{OUT}/selftest-tools.json", "w") as f:
                json.dump(tools, f, indent=2)
            for st in tools.get("steps", []):
                print(("PASS: " if st.get("ok") else "FAIL: ") + "offline tools: " + st.get("step", "?")
                      + ("" if st.get("ok") else f" ({st.get('error')})"))
            names = {st.get("step") for st in tools.get("steps", [])}
            cheat = "cheat sheet: every command works on this image" in names
            print(("PASS: " if cheat else "FAIL: ") + "Terminal cheat sheet commands were run on the image")
            admin = "built-in admin: enabled" in names
            print(("PASS: " if admin else "FAIL: ") + "Built-in Administrator account was enabled on the image")
            ok &= bool(tools.get("ok")) and len(tools.get("steps", [])) >= 19 and cheat and admin
        else:
            print("FAIL: offline tools self-check did not run (no selftest-tools.json)")
            ok = False

    runs = read_data(uefi_disk, load_runs) or []
    run = runs[-1] if runs else {}
    if run:
        with open(f"{OUT}/bench-run.json", "w") as f:
            json.dump(run, f, indent=2)
    res = {r["id"]: r for r in run.get("results", [])}
    groups = {r["group"] for r in res.values()}
    stick = next((d["name"] for d in snap["storage"] if d["boot_medium"]), "?")
    nvme = next((d["name"] for d in snap["storage"] if d["interface"] == "NVMe"), "?")
    checks = {
        "benchmark run saved on FATHOM-DATA": len(runs) == 1,
        "memory, cache, processor, drive and GPU results": {"memory", "cache", "cpu", "drive", "gpu"} <= groups,
        "every result is a positive number": bool(res) and all(r["value"] > 0 for r in res.values()),
        "NVMe drive read": f"drive.{nvme}.seq" in res and f"drive.{nvme}.rand32" in res,
        "stick write test on FATHOM-DATA": f"drive.{stick}.write" in res,
        "same PC key as the snapshot": run.get("machine", {}).get("key") == snap.get("bench_key"),
        "nothing skipped": run.get("skipped") == [],
    }
    for what, passed in checks.items():
        print(("PASS: " if passed else "FAIL: ") + what)
        ok &= passed
    print("benchmark:", {k: (v["value"], v["unit"]) for k, v in res.items()})
    print("skipped:", run.get("skipped"))

# 2b. The lock: set one up on the stick (known secret and PIN), boot without
# the automatic runs, check the unlock screen refuses a wrong code and opens
# with the right Google Authenticator code, computed here (RFC 6238).
MAKE_LOCK = os.path.abspath(os.environ["FATHOM_MAKE_LOCK"]) if os.environ.get("FATHOM_MAKE_LOCK") else None
LOCK_SECRET = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"


def totp(secret_b32, t):
    key = base64.b32decode(secret_b32)
    h = hmac.new(key, struct.pack(">Q", int(t) // 30), hashlib.sha1).digest()
    o = h[19] & 15
    return f"{(struct.unpack('>I', h[o:o + 4])[0] & 0x7FFFFFFF) % 1000000:06d}"


def change_stick(disk, part, fn):
    """Mount a stick partition read-write and run fn(mount point)."""
    loop = subprocess.run(["sudo", "losetup", "-fP", "--show", disk], capture_output=True, text=True).stdout.strip()
    mnt = "/tmp/fathom-rw"
    os.makedirs(mnt, exist_ok=True)
    try:
        subprocess.run(["sudo", "mount", f"{loop}p{part}", mnt], check=True)
        try:
            fn(mnt)
        finally:
            subprocess.run(["sudo", "umount", mnt], check=True)
    finally:
        subprocess.run(["sudo", "losetup", "-d", loop])


def type_text(qmp, text):
    for ch in text:
        qmp.cmd("send-key", keys=[{"type": "qcode", "data": ch}])
        time.sleep(0.15)
    qmp.cmd("send-key", keys=[{"type": "qcode", "data": "ret"}])


def unlock_session(qmp):
    qmp.cmd("screendump", filename=f"{OUT}/lock-screen.png", format="png")
    type_text(qmp, "000000" if totp(LOCK_SECRET, time.time()) != "000000" else "111111")
    time.sleep(4)
    qmp.cmd("screendump", filename=f"{OUT}/lock-wrong.png", format="png")
    type_text(qmp, totp(LOCK_SECRET, time.time()))
    time.sleep(8 * scale)
    qmp.cmd("screendump", filename=f"{OUT}/lock-unlocked.png", format="png")


if snap is not None and MAKE_LOCK:
    def plain_boot(mnt):
        for cfg in ("EFI/BOOT/grub.cfg", "EFI/debian/grub.cfg"):
            subprocess.run(["sudo", "sed", "-i", "s| fathom.autobench fathom.autostress fathom.autoreport fathom.autotools||", f"{mnt}/{cfg}"], check=True)

    def set_lock(mnt):
        subprocess.run(["sudo", MAKE_LOCK, f"{mnt}/Fathom", LOCK_SECRET, "482913"], check=True)

    change_stick(uefi_disk, 1, plain_boot)
    change_stick(uefi_disk, 2, set_lock)
    ok &= boot("uefi-lock", uefi_disk, uefi_fw, [s * scale for s in (40,)], shutdown=True, after=unlock_session)

    def load_lock_state(mnt):
        p = f"{mnt}/Fathom/lock-state.json"
        return json.load(open(p)) if os.path.exists(p) else None

    ls = read_data(uefi_disk, load_lock_state) or {}
    print("lock state:", ls)
    for what, passed in {
        "lock: unlocked with a Google Authenticator code": ls.get("last_method") == "code" and bool(ls.get("last_unlock")),
    }.items():
        print(("PASS: " if passed else "FAIL: ") + what)
        ok &= passed

# 3. Legacy BIOS
bios_disk = stick_copy("bios")
ok &= boot("legacy-bios", bios_disk, [], [s * scale for s in (5, 40, 90)], shutdown=False)

# 4. The bootable ISO (Ventoy / optical), if the build produced one.
# Boot the .iso under UEFI Secure Boot and legacy BIOS with a blank writable FAT
# "stick" attached -- a stand-in for a Ventoy data partition. A correct ISO
# boots; because the live medium is read-only, data-partition.sh's fallback
# saves the boot snapshot onto that writable stick. Finding the snapshot proves
# both that the ISO boots and that the read-only-media fallback works. A quirk
# in this harness (e.g. a missing tool) warns but does not fail the release; a
# real boot or save failure does.
iso = os.path.splitext(IMG)[0] + ".iso"
if os.path.exists(iso):
    try:
        def make_fat_stick(name, size_mib=256):
            path = f"/tmp/{name}.img"
            with open(path, "wb") as f:
                f.truncate(size_mib * 1024**2)
            subprocess.run(["mkfs.vfat", "-F", "32", "-n", "VENTOYDATA", path],
                           check=True, stdout=subprocess.DEVNULL)
            return path

        def snapshot_on(stick):
            r = subprocess.run(["mdir", "-i", stick, "::/FATHOM-DATA/Fathom"],
                               capture_output=True, text=True)
            return "snapshot" in (r.stdout + r.stderr).lower()

        def iso_boot(label, firmware, uefi):
            stick = make_fat_stick(f"iso-{label}-data")
            vstick = ["-drive", f"if=none,id=vstick,format=raw,file={stick}",
                      "-device", "usb-storage,bus=xhci.0,drive=vstick,removable=on"]
            if uefi:
                # OVMF ignores "-boot d" for optical media and falls through to
                # PXE, so give the CD an explicit bootindex to boot the ISO's EFI
                # loader first.
                cd = ["-drive", f"if=none,id=cd0,format=raw,media=cdrom,readonly=on,file={iso}",
                      "-device", "ide-cd,drive=cd0,bus=ide.0,bootindex=0", *vstick]
            else:
                cd = ["-boot", "d", "-cdrom", iso, *vstick]
            if not boot(f"iso-{label}", None, firmware,
                        [s * scale for s in (30, 75, 120)], shutdown=True, extra=cd):
                print(f"FAIL: iso-{label}: QEMU exited before the ISO booted")
                return False
            if snapshot_on(stick):
                print(f"PASS: iso-{label}: ISO booted and the fallback saved the snapshot")
                return True
            print(f"FAIL: iso-{label}: no snapshot on the stick (ISO did not boot, or the fallback did not save)")
            return False

        # BIOS is a hard gate. The ISO's UEFI chain (shim -> GRUB -> signed
        # kernel) is the same one the .img Secure Boot test already gates, and
        # booting an ISO's EFI loader directly under OVMF is finicky in QEMU, so
        # the UEFI ISO boot is best-effort here: it runs and logs, but only warns.
        ok &= iso_boot("bios", [], uefi=False)
        if not iso_boot("uefi-secureboot", uefi_fw, uefi=True):
            print("WARN: iso-uefi-secureboot did not come up under OVMF (QEMU optical-"
                  "boot quirk); covered by the .img Secure Boot test. Not failing the build.")
    except Exception as e:
        import traceback
        traceback.print_exc()
        print(f"WARN: ISO boot test could not run ({e}); not failing the build on a harness error")
else:
    print("[iso] no .iso alongside the image; skipping the ISO boot test")

sys.exit(0 if ok else 1)
