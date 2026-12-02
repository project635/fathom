#!/bin/bash
# Boot test: a 1 GiB disk image with two made-up Windows installations on
# NTFS, for the stick's offline tools self-check (fathom.autotools):
#   partition 1: Windows shut down fully, with leftovers to clean
#   partition 2: the same, but hibernated (changes must be refused)
# Needs root (loop devices), sgdisk, mkntfs (ntfs-3g) and libhivex.
#   sudo image/make-test-windows.sh <output.img> <fake-windows binary>
set -euo pipefail
out=$1 fake=$2
rm -f "$out"
truncate -s 1G "$out"
sgdisk -o -n 1:2048:+400M -t 1:0700 -c 1:"Basic data partition" \
          -n 2:0:+400M -t 2:0700 -c 2:"Basic data partition" "$out" >/dev/null
loop=$(losetup -fP --show "$out")
trap 'umount /tmp/fw-mnt 2>/dev/null || true; losetup -d "$loop"' EXIT
mkdir -p /tmp/fw-mnt
for n in 1 2; do
  mkntfs -q -f -L "TESTWIN$n" "${loop}p$n"
  mount -t ntfs-3g "${loop}p$n" /tmp/fw-mnt
  if [[ $n == 2 ]]; then "$fake" /tmp/fw-mnt --hibernated; else "$fake" /tmp/fw-mnt; fi
  umount /tmp/fw-mnt
done
sgdisk -p "$out"
