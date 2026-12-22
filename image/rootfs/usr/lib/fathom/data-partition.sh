#!/bin/bash
# FATHOM-DATA partition: reports and benchmark history live here, readable
# from Windows (exFAT, "Microsoft basic data" type).
#
# First boot: the image only contains the boot partition, so the rest of the
# stick is unallocated. We extend the GPT to the real end of the stick and
# create FATHOM-DATA in the free space.
#
# Safety rules (this script edits a partition table):
#   * Only the disk that holds the running live medium is ever touched.
#   * That disk must be USB or removable, and GPT-partitioned.
#   * Existing partitions are never modified or deleted.
set -u
log() { echo "fathom-data: $*"; }
MOUNT=/var/lib/fathom/data
mkdir -p "$MOUNT"

# Fathom for Windows: the image carries Fathom.exe (and Hivewright.exe) on the
# boot partition, which Windows does not show (it is an EFI system
# partition). Put copies at the top of FATHOM-DATA, the drive Windows does
# show, and refresh them when the image carries a different version.
install_windows_app() {
  local name src dst
  for name in Fathom.exe Hivewright.exe; do
    src=/run/live/medium/windows/$name dst=$MOUNT/$name
    [[ -f "$src" ]] || continue
    cmp -s "$src" "$dst" && continue
    if cp "$src" "$dst.tmp" && mv -f "$dst.tmp" "$dst"; then
      log "copied $name to FATHOM-DATA for Windows"
    else
      rm -f "$dst.tmp"
      log "could not copy $name to FATHOM-DATA"
    fi
  done
}

mount_data() {
  local dev=$1
  local uid gid
  uid=$(id -u fathom) gid=$(id -g fathom)
  if mount -t exfat -o "uid=$uid,gid=$gid,umask=022" "$dev" "$MOUNT"; then
    log "mounted $dev at $MOUNT"
    install_windows_app
  else
    log "could not mount $dev; reports will stay in memory this session"
  fi
}

# Fallback when no dedicated FATHOM-DATA partition can be created or mounted --
# chiefly when Fathom is booted from an ISO via Ventoy: the live medium is
# read-only and there is no free space to add a partition. Reports are saved
# onto an existing writable partition instead, in a FATHOM-DATA folder; this
# never formats or repartitions anything. $1 (optional) is the disk behind the
# live medium: a writable partition on it wins (the Ventoy data partition).
fallback_writable() {
  local pref=${1:-} dev fstype ro rm tran pk cand="" cand_fs=""
  while read -r dev fstype ro rm tran pk; do
    [[ "$ro" == "0" ]] || continue
    case "$fstype" in exfat|vfat|ntfs|ntfs3|ext2|ext3|ext4) ;; *) continue ;; esac
    [[ "$dev" == "${MEDIUM:-}" ]] && continue            # never the live medium
    [[ "$tran" == "usb" || "$rm" == "1" ]] || continue   # removable / USB only
    if [[ -n "$pref" && "/dev/$pk" == "$pref" ]]; then
      cand=$dev cand_fs=$fstype; break                   # same disk as medium wins
    fi
    [[ -z "$cand" ]] && { cand=$dev cand_fs=$fstype; }    # else first writable removable
  done < <(lsblk -lnpo NAME,FSTYPE,RO,RM,TRAN,PKNAME 2>/dev/null)

  [[ -n "$cand" ]] || { log "no writable partition for a reports fallback; reports stay in memory"; return 1; }

  local uid gid tgt="" base=/run/fathom-fallback
  uid=$(id -u fathom) gid=$(id -g fathom)
  tgt=$(findmnt -nfo TARGET "$cand" 2>/dev/null | head -n1)    # reuse an existing mount
  if [[ -z "$tgt" ]]; then
    mkdir -p "$base"
    case "$cand_fs" in
      exfat|vfat) mount -t "$cand_fs" -o "uid=$uid,gid=$gid,umask=022" "$cand" "$base" ;;
      ntfs|ntfs3) mount -t ntfs-3g -o "uid=$uid,gid=$gid,umask=022" "$cand" "$base" 2>/dev/null \
                    || mount "$cand" "$base" ;;
      *)          mount "$cand" "$base" ;;
    esac || { log "could not mount $cand for fallback; reports stay in memory"; return 1; }
    tgt=$base
  fi

  local dest="$tgt/FATHOM-DATA"
  if ! mkdir -p "$dest" 2>/dev/null; then
    log "$cand is not writable in practice; reports stay in memory"
    [[ "$tgt" == "$base" ]] && umount "$base" 2>/dev/null
    return 1
  fi
  chown "$uid:$gid" "$dest" 2>/dev/null || true
  mount --bind "$dest" "$MOUNT"
  log "reports fallback: saving to FATHOM-DATA on $cand"
  install_windows_app
  return 0
}

MEDIUM=$(findmnt -no SOURCE /run/live/medium 2>/dev/null || true)
if [[ -z "$MEDIUM" ]]; then
  # Loaded into memory: the stick is still attached at boot, so find
  # FATHOM-DATA by its partition name (it also holds the lock settings).
  BY_NAME=$(lsblk -lnpo NAME,PARTLABEL 2>/dev/null | awk '$2=="FATHOM-DATA"{print $1; exit}')
  if [[ -n "$BY_NAME" ]]; then
    mount_data "$BY_NAME"
  else
    log "no live medium mounted and no FATHOM-DATA partition found"
    fallback_writable
  fi
  exit 0
fi

DISK_NAME=$(lsblk -no PKNAME "$MEDIUM" 2>/dev/null | head -n1)
if [[ -z "$DISK_NAME" ]]; then
  log "cannot find the disk behind $MEDIUM (read-only or mapped medium, e.g. Ventoy)"
  fallback_writable
  exit 0
fi
DISK=/dev/$DISK_NAME

# Already there? Mount and finish.
EXISTING=$(lsblk -lnpo NAME,PARTLABEL "$DISK" | awk '$2=="FATHOM-DATA"{print $1; exit}')
if [[ -n "$EXISTING" ]]; then
  mount_data "$EXISTING"
  exit 0
fi

TRAN=$(lsblk -dno TRAN "$DISK" | tr -d ' ')
RM=$(lsblk -dno RM "$DISK" | tr -d ' ')
PTTYPE=$(lsblk -dno PTTYPE "$DISK" | tr -d ' ')
if [[ "$TRAN" != "usb" && "$RM" != "1" ]]; then
  log "$DISK is not a USB/removable disk (tran=$TRAN rm=$RM); not repartitioning"
  fallback_writable "$DISK"
  exit 0
fi
if [[ "$PTTYPE" != "gpt" ]]; then
  log "$DISK is not GPT (found '$PTTYPE'); not repartitioning"
  fallback_writable "$DISK"
  exit 0
fi

# Move the backup GPT header to the true end of the stick, then measure the
# largest free block. 256 MiB minimum keeps us from creating a useless sliver.
sgdisk -e "$DISK" >/dev/null 2>&1 || { log "sgdisk -e failed"; exit 0; }
FREE_SECTORS=$(sgdisk -p "$DISK" 2>/dev/null | awk '/Total free space is/{print $5; exit}')
SECTOR=$(blockdev --getss "$DISK")
FREE_MIB=$(( ${FREE_SECTORS:-0} * ${SECTOR:-512} / 1048576 ))
if (( FREE_MIB < 256 )); then
  log "only ${FREE_MIB} MiB free on $DISK; not creating FATHOM-DATA"
  fallback_writable "$DISK"
  exit 0
fi

log "creating FATHOM-DATA (${FREE_MIB} MiB) on $DISK"
if ! sgdisk -n 0:0:0 -t 0:0700 -c 0:FATHOM-DATA "$DISK" >/dev/null; then
  log "sgdisk could not add the partition"
  exit 0
fi
# The boot partition is in use, so a full re-read fails; add the new one only.
partx -a "$DISK" 2>/dev/null || partx -u "$DISK" 2>/dev/null || true
udevadm settle --timeout=10

NEW=$(lsblk -lnpo NAME,PARTLABEL "$DISK" | awk '$2=="FATHOM-DATA"{print $1; exit}')
if [[ -z "$NEW" ]]; then
  log "partition created but its device node did not appear; it will be formatted next boot"
  exit 0
fi
if mkfs.exfat -L FATHOM-DATA "$NEW" >/dev/null; then
  mount_data "$NEW"
else
  log "mkfs.exfat failed on $NEW"
fi
exit 0
