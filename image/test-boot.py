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

import json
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
         ("power", 80, 487), ("sensors", 80, 557)]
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


def boot(label, disk, firmware_args, shots, shutdown, extra=(), pages=False):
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
        "-drive", f"if=none,id=stick,format=raw,file={disk}",
        "-device", "usb-storage,bus=xhci.0,drive=stick,removable=on",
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
hardware = [
    "-drive", "if=none,id=nvm,format=raw,file=/tmp/nvme.img",
    "-device", "nvme,serial=FATHOMNVME01,drive=nvm",
    "-drive", "if=none,id=sata0,format=raw,file=/tmp/sata.img",
    "-device", "ide-hd,drive=sata0,bus=ide.0,model=FATHOM-SATA-TEST",
    "-nic", "user,model=e1000e",
]
ok &= boot("uefi-secureboot", uefi_disk, uefi_fw,
           [s * scale for s in (8, 30, 60)], shutdown=True, extra=hardware, pages=True)

table = subprocess.run(["sgdisk", "-p", uefi_disk], capture_output=True, text=True).stdout
print(table)
if "FATHOM-DATA" in table:
    print("PASS: first boot created FATHOM-DATA")
else:
    print("FAIL: FATHOM-DATA was not created on first boot")
    ok = False

# The privileged service saves a snapshot to FATHOM-DATA at boot. Mount the
# stick copy's data partition and check what was detected.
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

# 2. Legacy BIOS
bios_disk = stick_copy("bios")
ok &= boot("legacy-bios", bios_disk, [], [s * scale for s in (5, 40, 90)], shutdown=False)

sys.exit(0 if ok else 1)
