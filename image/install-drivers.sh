#!/bin/bash
# mmdebstrap customize hook: put the signed drivers from drivers.sh into the
# image root, plus NVIDIA's userspace at exactly the same version.
#
#   install-drivers.sh <image-root> <fathom-drivers.tar>
#
# Only what Fathom uses is installed, not the 1.2 GB nvidia-open metapackage
# (CUDA, OptiX, NGX, OpenCL):
#   GSP firmware + kernel support   needed by the open kernel modules
#   NVML                            temperatures, clocks and power (nvidia-smi)
#   EGL / GBM / GLES                hardware rendering for the cage kiosk
set -euo pipefail
ROOT=${1:?usage: install-drivers.sh <root> <drivers.tar>}
TAR=${2:?drivers tar}

# Keep the image's merged-/usr symlinks (/lib -> usr/lib) and existing
# directory permissions intact.
tar -C "$ROOT" --no-same-owner --keep-directory-symlink --no-overwrite-dir -xf "$TAR"
# shellcheck disable=SC1091  # written by drivers.sh
. "$ROOT/usr/share/fathom/drivers.env"

# The modules only load on the exact kernel they were built for.
[[ -d $ROOT/usr/lib/modules/$FATHOM_KVER/kernel ]] || {
  echo "drivers were built for $FATHOM_KVER, but the image has: $(ls "$ROOT/usr/lib/modules")" >&2
  exit 1
}

chroot "$ROOT" apt-get update -qq
pkgs=()
for p in nvidia-kernel-support nvidia-modprobe firmware-nvidia-gsp libnvidia-ml1 \
         libegl-nvidia0 nvidia-egl-icd libnvidia-egl-gbm1 libnvidia-egl-wayland21 libgles-nvidia2; do
  # Pin NVIDIA's own packages to the module version; the EGL platform
  # libraries (gbm, wayland) are versioned separately.
  # Capture first: `| grep -q` under pipefail fails when apt-cache gets SIGPIPE.
  versions=$(chroot "$ROOT" apt-cache madison "$p")
  if grep -q " $FATHOM_NVIDIA_VERSION " <<<"$versions"; then
    pkgs+=("$p=$FATHOM_NVIDIA_VERSION")
  else
    pkgs+=("$p")
  fi
done
echo "Installing NVIDIA userspace: ${pkgs[*]}"
chroot "$ROOT" env DEBIAN_FRONTEND=noninteractive \
  apt-get install -y --no-install-recommends "${pkgs[@]}"
chroot "$ROOT" depmod "$FATHOM_KVER"
