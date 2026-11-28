#!/usr/bin/env python3
"""Boot a Fathom image in QEMU and collect evidence that it works.

    test-boot.py <fathom.img> <out-dir>

Runs two boots on a copy of the image attached as a USB stick:
  1. UEFI + Secure Boot (OVMF with Microsoft keys enrolled): screenshots over
     time, then an ACPI shutdown. Afterwards the copy's partition table must
     contain FATHOM-DATA, which proves the system reached userspace and the
     first-boot service ran.
  2. Legacy BIOS (SeaBIOS): screenshots only.

Exit status is non-zero if a boot fails to start or FATHOM-DATA is missing.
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


def boot(label, disk, firmware_args, shots, shutdown):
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
ok &= boot("uefi-secureboot", uefi_disk, uefi_fw,
           [s * scale for s in (8, 30, 60, 100, 140)], shutdown=True)

table = subprocess.run(["sgdisk", "-p", uefi_disk], capture_output=True, text=True).stdout
print(table)
if "FATHOM-DATA" in table:
    print("PASS: first boot created FATHOM-DATA")
else:
    print("FAIL: FATHOM-DATA was not created on first boot")
    ok = False

# 2. Legacy BIOS
bios_disk = stick_copy("bios")
ok &= boot("legacy-bios", bios_disk, [], [s * scale for s in (5, 40, 90)], shutdown=False)

sys.exit(0 if ok else 1)
