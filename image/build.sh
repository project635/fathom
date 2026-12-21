#!/bin/bash
# Build the Fathom USB image.
#
#   image/build.sh <fathom_*.deb> <version> [out-dir]
#
# DRIVERS=<fathom-drivers.tar> (from drivers.sh) adds NVIDIA's driver and the
# extra sensor drivers; without it the image uses only in-kernel drivers.
# HIVEWRIGHT_EXE=<Hivewright.exe> adds Hivewright next to it (opened from Fathom
# for Windows).
# WINDOWS_EXE=<Fathom.exe> adds Fathom for Windows; the stick copies it to
# FATHOM-DATA on boot (Windows does not show the boot partition).
#
# Runs as root on Debian 13 (CI uses a privileged debian:trixie container).
# Produces, in out-dir:
#   fathom-<version>.img        raw GPT disk image (write with Rufus "DD" or Etcher)
#   fathom-<version>.img.xz     the same, compressed for download
#   fathom-<version>.iso        bootable isohybrid ISO (for Ventoy; also DD-able)
#   fathom-<version>.sha256     checksums
#   fathom-<version>.packages   every Debian package and version inside (licensing)
#
# Disk layout (first boot adds partition 2 in the remaining space):
#   p1  FATHOM       FAT32 ESP: shim+GRUB (UEFI, Secure Boot), syslinux (BIOS),
#                    kernel, initrd, squashfs root, Memtest86+
#   p2  FATHOM-DATA  exFAT, created by fathom-data.service on first boot
set -euo pipefail

DEB=$(realpath "${1:?usage: build.sh <fathom.deb> <version> [out-dir]}")
VERSION=${2:?version}
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$(realpath -m "${3:-$HERE/out}")
WORK=$HERE/work
ROOT=$WORK/rootfs
ESP=$WORK/esp
NAME=fathom-$VERSION
DRIVERS=${DRIVERS:+$(realpath "$DRIVERS")}

COMPONENTS="main contrib non-free non-free-firmware"
MIRROR=http://deb.debian.org/debian
SECURITY=http://security.debian.org/debian-security

step() { printf '\n==> %s\n' "$*"; }
need() { [[ -e "$1" ]] || { echo "missing: $1" >&2; exit 1; }; }

[[ $EUID -eq 0 ]] || { echo "build.sh must run as root" >&2; exit 1; }
rm -rf "$WORK"
mkdir -p "$WORK" "$OUT" "$ESP"/{live,EFI/BOOT,EFI/debian,syslinux}

# Signed drivers go in after the overlay, before configure.sh rebuilds the initramfs.
DRIVER_HOOK=()
[[ -n $DRIVERS ]] && DRIVER_HOOK=(--customize-hook="$HERE/install-drivers.sh \"\$1\" $DRIVERS")

PKGS=$(grep -Ev '^\s*(#|$)' "$HERE/packages.txt" | paste -sd, -)

# --- 1. Root filesystem -------------------------------------------------------
step "Building root filesystem (Debian 13 + Fathom $VERSION)"
mmdebstrap \
  --mode=root \
  --variant=minbase \
  --components="$COMPONENTS" \
  --aptopt='APT::Install-Recommends "false"' \
  --include="$PKGS" \
  --customize-hook='chroot "$1" apt-get install -y -t trixie-backports linux-image-amd64 || chroot "$1" apt-get install -y linux-image-amd64' \
  --customize-hook="copy-in $DEB /tmp/" \
  --customize-hook='chroot "$1" sh -c "apt-get install -y /tmp/*.deb && rm -f /tmp/*.deb"' \
  --customize-hook="sync-in $HERE/rootfs /" \
  --customize-hook="cd '$HERE/rootfs' && find . -mindepth 1 -printf '/%P\\n' | chroot \"\$1\" xargs -d '\\n' chown -h root:root" \
  "${DRIVER_HOOK[@]}" \
  --customize-hook="copy-in $HERE/configure.sh /tmp/" \
  --customize-hook="chroot \"\$1\" bash /tmp/configure.sh $VERSION" \
  --customize-hook="chroot \"\$1\" dpkg-query -W -f='\${Package}\t\${Version}\n' > $OUT/$NAME.packages" \
  trixie "$ROOT" \
  "deb $MIRROR trixie $COMPONENTS" \
  "deb $MIRROR trixie-updates $COMPONENTS" \
  "deb $SECURITY trixie-security $COMPONENTS" \
  "deb $MIRROR trixie-backports $COMPONENTS"

need "$ROOT/usr/bin/fathom"
need "$ROOT/usr/bin/fathom-probe"
need "$ROOT/usr/bin/fathom-drives"
need "$ROOT/usr/bin/ntfs-3g"
need "$ROOT/usr/sbin/cryptsetup"
need "$ROOT/usr/bin/sudo"
need "$ROOT/etc/sudoers.d/fathom"
need "$ROOT/usr/lib/fathom/root-shell"
ls "$ROOT"/usr/lib/x86_64-linux-gnu/libhivex.so.0* >/dev/null || { echo "libhivex missing" >&2; exit 1; }
need "$ROOT/usr/bin/cage"
if [[ -n $DRIVERS ]]; then
  need "$ROOT/usr/bin/nvidia-smi"
  ls "$ROOT"/lib/modules/*/updates/fathom/
  # Not dpkg-managed, so list them alongside the packages for licensing.
  sed -n 's/^FATHOM_\(.*\)=\(.*\)/fathom-drivers:\1\t\2/p' "$ROOT/usr/share/fathom/drivers.env" >>"$OUT/$NAME.packages"
else
  echo "No DRIVERS tar: building without NVIDIA's driver and the extra sensor drivers"
fi

# --- 2. Kernel, initrd, squashfs ---------------------------------------------
KVER=$(ls "$ROOT/lib/modules" | sort -V | tail -n1)
step "Kernel $KVER"
cp "$ROOT/boot/vmlinuz-$KVER" "$ESP/live/vmlinuz"
cp "$ROOT/boot/initrd.img-$KVER" "$ESP/live/initrd.img"
# Without live-boot in the initramfs the stick cannot find its own root.
# Capture the full listing rather than piping into `grep -q`: grep -q exits
# at the first match, lsinitramfs then dies of SIGPIPE, and under pipefail
# that reads as a failed check even when live-boot is present.
LIVE_HITS=$(chroot "$ROOT" lsinitramfs "/boot/initrd.img-$KVER" 2>/dev/null | grep -E '(^|/)scripts/live$' || true)
echo "initramfs live-boot entries: ${LIVE_HITS:-none}"
if [[ -z "$LIVE_HITS" ]]; then
  echo "initramfs check failed; diagnostics:" >&2
  ls -l "$ROOT/boot/initrd.img-$KVER" >&2
  od -An -c -N8 "$ROOT/boot/initrd.img-$KVER" >&2
  chroot "$ROOT" sh -c 'for t in cpio zstd gzip; do command -v $t || echo "no $t"; done' >&2
  chroot "$ROOT" lsinitramfs "/boot/initrd.img-$KVER" 2>&1 | grep -E 'scripts|^[^/]+$' | head -n 20 >&2
  exit 1
fi

step "Compressing root filesystem"
mksquashfs "$ROOT" "$ESP/live/filesystem.squashfs" \
  -comp zstd -Xcompression-level 19 -b 1M -noappend -quiet \
  -wildcards -e boot 'proc/*' 'sys/*' 'dev/*' 'run/*' 'tmp/*'

# --- 3. Boot loaders (taken from the signed Debian packages) -----------------
step "Fetching signed boot loaders"
BOOT=$WORK/bootdebs
mkdir -p "$BOOT/x"
apt-get update -qq
(cd "$BOOT" && apt-get download -qq shim-signed shim-helpers-amd64-signed grub-efi-amd64-signed memtest86+)
for d in "$BOOT"/*.deb; do dpkg-deb -x "$d" "$BOOT/x"; done
find1() { local f; f=$(find "$BOOT/x" -name "$1" | head -n1); need "$f"; echo "$f"; }

# UEFI: shim (Microsoft-signed) -> GRUB (Debian-signed) -> Debian-signed kernel
cp "$(find1 shimx64.efi.signed)" "$ESP/EFI/BOOT/BOOTX64.EFI"
cp "$(find1 grubx64.efi.signed)" "$ESP/EFI/BOOT/grubx64.efi"
cp "$(find1 mmx64.efi.signed)"   "$ESP/EFI/BOOT/mmx64.efi"
cp "$(find1 'memtest86+x64.efi')" "$ESP/live/memtest86+x64.efi"
cp "$(find1 'memtest86+x64.bin')" "$ESP/live/memtest86+x64.bin"
# Debian's signed GRUB reads its config from /EFI/debian on the boot partition.
sed "s/@VERSION@/$VERSION/g" "$HERE/boot/grub.cfg" >"$ESP/EFI/debian/grub.cfg"
cp "$ESP/EFI/debian/grub.cfg" "$ESP/EFI/BOOT/grub.cfg"

# Legacy BIOS: syslinux menu
SYSLINUX_MODS=/usr/lib/syslinux/modules/bios
for m in menu.c32 libutil.c32 libcom32.c32 reboot.c32 poweroff.c32; do
  cp "$SYSLINUX_MODS/$m" "$ESP/syslinux/"
done
sed "s/@VERSION@/$VERSION/g" "$HERE/boot/syslinux.cfg" >"$ESP/syslinux/syslinux.cfg"

WINDOWS_EXE=${WINDOWS_EXE:+$(realpath "$WINDOWS_EXE")}
if [[ -n $WINDOWS_EXE ]]; then
  mkdir -p "$ESP/windows"
  cp "$WINDOWS_EXE" "$ESP/windows/Fathom.exe"
else
  echo "No WINDOWS_EXE: building without Fathom for Windows"
fi
HIVEWRIGHT_EXE=${HIVEWRIGHT_EXE:+$(realpath "$HIVEWRIGHT_EXE")}
if [[ -n $HIVEWRIGHT_EXE ]]; then
  mkdir -p "$ESP/windows"
  cp "$HIVEWRIGHT_EXE" "$ESP/windows/Hivewright.exe"
else
  echo "No HIVEWRIGHT_EXE: building without Hivewright.exe"
fi

cat >"$ESP/README.txt" <<EOF
Fathom $VERSION - bootable hardware diagnostics
https://github.com/project635/fathom

Boot this stick (UEFI with Secure Boot, or legacy BIOS).
Reports are saved to the FATHOM-DATA drive, created on first boot.
To see and move results in Windows, open Fathom.exe on the FATHOM-DATA drive.
Hivewright.exe (registry cleanup, tweaks and editor) is next to it.
EOF

# --- 4. Assemble the disk image ----------------------------------------------
step "Assembling $NAME.img"
SIZE_KB=$(du -sk --apparent-size "$ESP" | cut -f1)
ESP_MB=$(( SIZE_KB * 108 / 100 / 1024 + 48 ))   # 8% + 48 MiB headroom for FAT
DISK_MB=$(( ESP_MB + 2 ))                         # 1 MiB GPT front + backup
IMG=$OUT/$NAME.img
ESP_IMG=$WORK/esp.img
rm -f "$IMG" "$ESP_IMG"

# The FAT filesystem is built as a file with mtools: no loop devices needed.
# -h 2048: hidden sectors = partition start, required by the BIOS boot path.
truncate -s "${ESP_MB}M" "$ESP_IMG"
mkfs.vfat -F 32 -h 2048 -n FATHOM "$ESP_IMG" >/dev/null
export MTOOLS_SKIP_CHECK=1
mcopy -s -i "$ESP_IMG" "$ESP"/* ::/

truncate -s "${DISK_MB}M" "$IMG"
sgdisk -o \
  -n 1:2048:+"${ESP_MB}M" -t 1:EF00 -c 1:FATHOM \
  -A 1:set:2 \
  "$IMG" >/dev/null                               # bit 2 = legacy BIOS bootable
dd if="$ESP_IMG" of="$IMG" bs=1M seek=1 conv=notrunc status=none
# BIOS: GPT-aware MBR code + syslinux in the ESP's boot sector.
dd if=/usr/lib/syslinux/mbr/gptmbr.bin of="$IMG" bs=440 count=1 conv=notrunc status=none
syslinux --install --offset $((2048 * 512)) --directory /syslinux "$IMG"
sgdisk -v "$IMG"

# --- 4b. Assemble the bootable ISO -------------------------------------------
# Same live payload and the same signed shim -> GRUB -> kernel chain as the
# .img, repacked as an isohybrid: BIOS boots via isolinux (El Torito), UEFI
# (Secure Boot) via an El Torito EFI image. This is the Debian-live ISO shape,
# which Ventoy boots natively -- the raw GPT .img stalls under Ventoy because
# live-boot cannot locate its media through the loopback. search --label FATHOM
# in grub.cfg resolves to this ISO because its volume id is set to FATHOM.
step "Assembling $NAME.iso"
ISODIR=$WORK/iso
ISO=$OUT/$NAME.iso
ISOLINUX_LIB=/usr/lib/ISOLINUX
rm -rf "$ISODIR"
mkdir -p "$ISODIR"/{live,isolinux,EFI/BOOT,EFI/debian}

# Live payload + signed EFI binaries come straight from the ESP tree above.
cp "$ESP"/live/* "$ISODIR/live/"
cp "$ESP"/EFI/BOOT/* "$ISODIR/EFI/BOOT/"
cp "$ESP/EFI/debian/grub.cfg" "$ISODIR/EFI/debian/grub.cfg"
cp "$ESP/README.txt" "$ISODIR/README.txt"
[[ -d "$ESP/windows" ]] && cp -r "$ESP/windows" "$ISODIR/windows"

# BIOS: isolinux reuses the exact menu from the stick's syslinux.cfg.
cp "$ISOLINUX_LIB/isolinux.bin" "$ISODIR/isolinux/"
for m in ldlinux.c32 menu.c32 libutil.c32 libcom32.c32 reboot.c32 poweroff.c32; do
  cp "$SYSLINUX_MODS/$m" "$ISODIR/isolinux/"
done
cp "$ESP/syslinux/syslinux.cfg" "$ISODIR/isolinux/isolinux.cfg"

# UEFI: the El Torito EFI image is a FAT holding the signed EFI tree. Built as a
# file with mtools (no loop devices), the same way the ESP is built above.
EFI_MB=$(( $(du -sk "$ISODIR/EFI" | cut -f1) * 120 / 100 / 1024 + 2 ))
EFIIMG=$ISODIR/isolinux/efiboot.img
truncate -s "${EFI_MB}M" "$EFIIMG"
mkfs.vfat -n FATHOMEFI "$EFIIMG" >/dev/null
mmd   -i "$EFIIMG" ::/EFI ::/EFI/BOOT ::/EFI/debian
mcopy -i "$EFIIMG" "$ISODIR"/EFI/BOOT/* ::/EFI/BOOT/
mcopy -i "$EFIIMG" "$ISODIR/EFI/debian/grub.cfg" ::/EFI/debian/

xorriso -as mkisofs \
  -iso-level 3 -full-iso9660-filenames -r -J -joliet-long \
  -V FATHOM \
  -isohybrid-mbr "$ISOLINUX_LIB/isohdpfx.bin" \
  -b isolinux/isolinux.bin -c isolinux/boot.cat \
    -no-emul-boot -boot-load-size 4 -boot-info-table \
  -eltorito-alt-boot \
    -e isolinux/efiboot.img -no-emul-boot -isohybrid-gpt-basdat \
  -o "$ISO" "$ISODIR"

# --- 5. Compress and checksum ------------------------------------------------
step "Compressing"
xz -T0 -6 -k -f "$IMG"
(cd "$OUT" && sha256sum "$NAME.img" "$NAME.img.xz" "$NAME.iso" >"$NAME.sha256")

step "Done"
ls -lh "$OUT"
echo "Kernel: $KVER"
