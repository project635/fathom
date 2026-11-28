#!/bin/bash
# Load the drivers Fathom builds itself (signed with the Fathom key), with a
# safe fallback for each. Runs once at boot, before the kiosk and fathomd.
#
#   NVIDIA cards  NVIDIA's driver (nvidia-drm, modeset=1) when the card is
#                 supported and the kernel accepts the module; otherwise the
#                 open-source nouveau driver, so the screen always works.
#   Sensors       it87 (ITE) and nct6687 (Nuvoton/MSI) for fan and voltage
#                 readings; the kernel's own drivers if ours are refused.
#
# Ours can be refused under Secure Boot until the Fathom key is enrolled
# (Graphics page, one time per PC). Results go to /run/fathom-drivers/ for
# fathomd to report:
#   gpu      none | nvidia | disabled | key | unsupported | failed
#   sensors  one "<module> <loaded|absent|kernel-driver|refused>" line each
# Boot option fathom.nvidia=0 (the "safe graphics" entry) skips NVIDIA's driver.
set -u
STATE=/run/fathom-drivers
mkdir -p "$STATE"
KVER=$(uname -r)
log() { echo "fathom-drivers: $*"; }

# Devices must be enumerated before we look at them.
udevadm settle -t 15 || true

# --- Graphics ----------------------------------------------------------------
# NVIDIA display controllers (PCI vendor 10de, class 03xxxx).
nvidia_gpus=()
for d in /sys/bus/pci/devices/*; do
  [[ $(cat "$d/vendor" 2>/dev/null) == 0x10de && $(cat "$d/class" 2>/dev/null) == 0x03* ]] && nvidia_gpus+=("$d")
done
driver_of() { local l; l=$(readlink -f "$1/driver" 2>/dev/null) && basename "$l"; }

gpu=none
if ((${#nvidia_gpus[@]})); then
  if [[ " $(cat /proc/cmdline) " == *" fathom.nvidia=0 "* ]]; then
    gpu=disabled
  else
    # modeset=1 comes from /etc/modprobe.d/fathom-nvidia.conf.
    err=$(modprobe nvidia-drm 2>&1); rc=$?
    printf '%s\n' "$err" >"$STATE/gpu.log"
    bound=0
    for d in "${nvidia_gpus[@]}"; do [[ $(driver_of "$d") == nvidia ]] && bound=1; done
    if ((bound)); then gpu=nvidia
    elif [[ $err == *"Key was rejected"* ]]; then gpu=key
    elif ((rc == 0)); then gpu=unsupported   # module loaded, but no card it supports
    else gpu=failed
    fi
  fi
  if [[ $gpu != nvidia ]]; then
    # Unload anything half-loaded, then hand every NVIDIA card to nouveau.
    modprobe -r nvidia-drm nvidia-modeset nvidia-uvm nvidia 2>/dev/null
    modprobe nouveau || log "nouveau failed to load"
  else
    # A second, older card the NVIDIA driver does not support still gets a driver.
    for d in "${nvidia_gpus[@]}"; do
      [[ -z $(driver_of "$d") ]] && { modprobe nouveau; break; }
    done
  fi
fi
echo "$gpu" >"$STATE/gpu"
log "graphics: $gpu"

# --- Motherboard sensors -----------------------------------------------------
# Each driver checks for its chip and refuses to load when it is not there.
: >"$STATE/sensors"
load_sensor() {  # <ours> <kernel's own driver, or "">
  local m=$1 alt=$2 err f
  if err=$(modprobe "$m" 2>&1); then
    echo "$m loaded" >>"$STATE/sensors"
  elif [[ $err == *"Key was rejected"* ]]; then
    # Ours is refused before it could look for the chip. Fall back to the
    # kernel's own signed driver, which also tells us whether the chip exists.
    if [[ $alt == "$m" ]]; then
      # Same module name: ours shadows it in modprobe, so load the file.
      # insmod does not resolve dependencies; load the in-tree ones first.
      [[ $m == it87 ]] && modprobe -q hwmon-vid
      f=$(find "/lib/modules/$KVER/kernel" -name "$m.ko*" -print -quit)
      if [[ -n $f ]]; then err=$(insmod "$f" 2>&1); else err="not found"; fi
    elif [[ -n $alt ]]; then
      err=$(modprobe "$alt" 2>&1)
    else
      err="no fallback"
    fi
    if [[ -z $err ]]; then echo "$m kernel-driver" >>"$STATE/sensors"
    elif [[ $err == *"No such device"* ]]; then echo "$m absent" >>"$STATE/sensors"
    else echo "$m refused" >>"$STATE/sensors"
    fi
  else
    echo "$m absent" >>"$STATE/sensors"
  fi
}
load_sensor it87 it87
load_sensor nct6687 nct6683
log "sensors: $(paste -sd' ' "$STATE/sensors")"
exit 0
