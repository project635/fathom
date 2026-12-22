#!/bin/bash
# Build and sign the out-of-tree kernel drivers Fathom ships, for the kernel
# the image will run, and pack them for build.sh:
#   nvidia-open  NVIDIA's open kernel modules (GTX 16 / RTX 20 and newer)
#   it87         ITE Super I/O sensors (Gigabyte, many ASRock boards)
#   nct6687      Nuvoton NCT6687 sensors (most MSI boards)
#
#   FATHOM_MOK_KEY=<private key PEM> drivers.sh <out-dir>
#
# Runs as root in a throwaway debian:trixie container (CI job "drivers").
# The private key and every build tool stay in that container: the image only
# receives the signed modules, so it carries no compiler and no key.
#
# Output: <out-dir>/fathom-drivers.tar with
#   usr/lib/modules/<kver>/updates/fathom/*.ko.xz  signed modules
#   usr/bin/nvidia-smi                             (from nvidia-driver-cuda)
#   usr/share/keyrings/, etc/apt/sources.list.d/   NVIDIA repository, so the
#                                                  image installs the matching
#                                                  userspace at the same version
#   usr/share/fathom/drivers.env                   versions and source commits
set -euo pipefail
OUT=$(realpath -m "${1:?usage: drivers.sh <out-dir>}")
HERE=$(cd "$(dirname "$0")" && pwd)
SIGNER="Fathom driver signing key"
CERT_SRC=$HERE/rootfs/usr/share/fathom/fathom-mok.der

# NVIDIA's Debian 13 repository: Debian's own 550 driver does not build on
# kernels 6.16 and newer, and the image runs the backports kernel.
NVIDIA_REPO=https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64
NVIDIA_KEYRING=cuda-keyring_1.1-1_all.deb

# Sensor driver sources. Override the refs to pin a reviewed commit.
IT87_GIT=https://github.com/frankcrawford/it87.git
IT87_REF=${IT87_REF:-master}
NCT6687_GIT=https://github.com/Fred78290/nct6687d.git
NCT6687_REF=${NCT6687_REF:-main}

step() { printf '\n==> %s\n' "$*"; }
export DEBIAN_FRONTEND=noninteractive LC_ALL=C
APT="apt-get install -y -qq --no-install-recommends"

# --- 0. Signing key ------------------------------------------------------------
step "Signing key"
[[ -n ${FATHOM_MOK_KEY:-} ]] || { echo "FATHOM_MOK_KEY is not set" >&2; exit 1; }
mkdir -p /var/lib/dkms
# DKMS signs every module it builds with this pair.
install -m 600 /dev/stdin /var/lib/dkms/mok.key <<<"$FATHOM_MOK_KEY"
cp "$CERT_SRC" /var/lib/dkms/mok.pub
trap 'rm -f /var/lib/dkms/mok.key' EXIT

# --- 1. Same kernel the image installs (trixie-backports), with headers ---------
step "Kernel headers"
cat >/etc/apt/sources.list.d/debian.sources <<EOF
Types: deb
URIs: http://deb.debian.org/debian
Suites: trixie trixie-updates trixie-backports
Components: main contrib non-free non-free-firmware
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg

Types: deb
URIs: http://security.debian.org/debian-security
Suites: trixie-security
Components: main contrib non-free non-free-firmware
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg
EOF
# trixie-security is required: the debian:trixie base image ships a libc6 from
# the security pocket, so without it build-essential's libc6-dev cannot resolve
# to the matching libc6 and apt fails ("held broken packages").
apt-get update -qq
$APT ca-certificates openssl wget xz-utils kmod git dkms build-essential >/dev/null
# The private key must match the committed certificate, or every PC that
# enrolled the certificate would reject these modules.
key_mod=$(openssl rsa -in /var/lib/dkms/mok.key -noout -modulus | sha256sum)
cert_mod=$(openssl x509 -inform DER -in "$CERT_SRC" -noout -modulus | sha256sum)
[[ $key_mod == "$cert_mod" ]] || { echo "FATHOM_MOK_KEY does not match fathom-mok.der" >&2; exit 1; }
$APT -t trixie-backports linux-headers-amd64 >/dev/null
KVER=$(ls -d /usr/src/linux-headers-*-amd64 | sed 's|.*/linux-headers-||' | sort -V | tail -n1)
echo "  kernel $KVER"

# --- 2. NVIDIA ---------------------------------------------------------------------
step "NVIDIA open kernel modules"
tmp=$(mktemp -d)
wget -q -O "$tmp/$NVIDIA_KEYRING" "$NVIDIA_REPO/$NVIDIA_KEYRING"
dpkg -i "$tmp/$NVIDIA_KEYRING" >/dev/null
apt-get update -qq
# Only the module source here; the image installs the userspace itself.
$APT nvidia-kernel-open-dkms >/dev/null
NVVER=$(dpkg-query -W -f='${Version}' nvidia-kernel-open-dkms)
echo "  NVIDIA $NVVER"
dkms autoinstall -k "$KVER"

# nvidia-smi ships in nvidia-driver-cuda, whose dependencies pull in the whole
# CUDA stack. The binary itself only needs libnvidia-ml, which the image
# installs, so take just the binary from the same driver version.
chmod 755 "$tmp"   # apt's download user must be able to write here
(cd "$tmp" && apt-get download -qq "nvidia-driver-cuda=$NVVER")
dpkg-deb -x "$tmp"/nvidia-driver-cuda_*.deb "$tmp/cuda"

# --- 3. Motherboard sensor drivers ------------------------------------------------
step "Sensor drivers"
declare -A COMMIT
dkms_from_git() {  # <url> <ref>: each repo carries its own dkms.conf
  local url=$1 ref=$2 src name ver
  src=$(mktemp -d)
  git clone -q "$url" "$src"
  git -C "$src" checkout -q "$ref"
  name=$(sed -n 's/^PACKAGE_NAME="\?\([^"]*\)"\?/\1/p' "$src/dkms.conf")
  ver=$(sed -n 's/^PACKAGE_VERSION="\?\([^"]*\)"\?/\1/p' "$src/dkms.conf")
  # Some dkms.conf files compute the version at install time; use the commit.
  [[ $ver =~ ^[A-Za-z0-9._+-]+$ ]] || ver=$(git -C "$src" rev-parse --short HEAD)
  COMMIT[$name]=$(git -C "$src" rev-parse HEAD)
  echo "  $name $ver (${COMMIT[$name]:0:7})"
  rm -rf "$src/.git" "/usr/src/$name-$ver"
  mv "$src" "/usr/src/$name-$ver"
  dkms add -m "$name" -v "$ver" >/dev/null
  dkms install -m "$name" -v "$ver" -k "$KVER"
}
dkms_from_git "$IT87_GIT" "$IT87_REF"
dkms_from_git "$NCT6687_GIT" "$NCT6687_REF"

# --- 4. Pack, verifying every module is signed by the Fathom key ------------------
step "Packing"
STAGE=$tmp/stage
# usr/lib, not lib: Debian 13 is merged-/usr, where /lib is a symlink.
MODDIR=$STAGE/usr/lib/modules/$KVER/updates/fathom
mkdir -p "$MODDIR" "$STAGE/usr/bin" "$STAGE/usr/share/fathom" "$STAGE/usr/share/keyrings" "$STAGE/etc/apt/sources.list.d"
for m in nvidia nvidia-modeset nvidia-drm nvidia-uvm it87 nct6687; do
  f=$(find "/lib/modules/$KVER/updates" -name "$m.ko*" -print -quit)
  [[ -n $f ]] || { echo "$m was not built" >&2; exit 1; }
  s=$(modinfo -F signer "$f")
  printf '  %-15s %s\n' "$m" "${s:-UNSIGNED}"
  [[ $s == "$SIGNER" ]] || { echo "$m is not signed by $SIGNER" >&2; exit 1; }
  cp "$f" "$MODDIR/"
done
install -m 0755 "$tmp/cuda/usr/bin/nvidia-smi" "$STAGE/usr/bin/nvidia-smi"
cp /usr/share/keyrings/cuda-archive-keyring.gpg "$STAGE/usr/share/keyrings/"
cp /etc/apt/sources.list.d/cuda-*.list "$STAGE/etc/apt/sources.list.d/"
cat >"$STAGE/usr/share/fathom/drivers.env" <<EOF
# Drivers built for this Fathom image (see image/drivers.sh).
FATHOM_KVER=$KVER
FATHOM_NVIDIA_VERSION=$NVVER
FATHOM_NVIDIA_SOURCE=$NVIDIA_REPO
FATHOM_IT87_SOURCE=$IT87_GIT@${COMMIT[it87]}
FATHOM_NCT6687_SOURCE=$NCT6687_GIT@${COMMIT[nct6687d]:-${COMMIT[nct6687]:-unknown}}
EOF
cat "$STAGE/usr/share/fathom/drivers.env"
mkdir -p "$OUT"
tar -C "$STAGE" --owner=0 --group=0 -cf "$OUT/fathom-drivers.tar" .
rm -rf "$tmp"
ls -lh "$OUT/fathom-drivers.tar"
