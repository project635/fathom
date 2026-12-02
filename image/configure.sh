#!/bin/bash
# Runs inside the image chroot after packages are installed: users, services,
# branding, cleanup. Called by build.sh; not meant to be run on a real system.
set -euo pipefail
VERSION=${1:?version}

# Unprivileged kiosk user. No password: the image has no network services
# and is used by whoever is physically at the machine.
id fathom >/dev/null 2>&1 || useradd -m -s /bin/bash -G video,render,input fathom
passwd -d fathom >/dev/null
passwd -l root >/dev/null

echo fathom >/etc/hostname
printf '127.0.0.1\tlocalhost\n127.0.1.1\tfathom\n' >/etc/hosts

# Branding: the app reads PRETTY_NAME for the "Running" field.
rm -f /etc/os-release
cat >/etc/os-release <<EOF
PRETTY_NAME="Fathom ${VERSION} (Debian GNU/Linux 13)"
NAME="Fathom"
VERSION="${VERSION}"
ID=fathom
ID_LIKE=debian
HOME_URL="https://github.com/project635/fathom"
EOF
echo "${VERSION}" >/etc/fathom-version

chmod 0755 /usr/lib/fathom/*.sh /usr/lib/fathom/root-shell
# sudo refuses sudoers files that are not 0440 root:root.
chown root:root /etc/sudoers.d/fathom
chmod 0440 /etc/sudoers.d/fathom
visudo -c -f /etc/sudoers.d/fathom
systemctl enable fathom-data.service fathom-drivers.service fathomd.service fathom-kiosk.service fathom-selftest.service
# No login prompt on tty1 either: the kiosk or the text session owns it. The
# kiosk user has no password, so a login would bypass the app and its lock.
systemctl mask getty@tty1.service
systemctl set-default graphical.target
# Nothing to sync, nothing to talk to: keep boot fast and quiet.
systemctl mask apt-daily.timer apt-daily-upgrade.timer e2scrub_reap.service \
  systemd-timesyncd.service >/dev/null 2>&1 || true

# Logs live in RAM; the stick stays read-only apart from FATHOM-DATA.
mkdir -p /etc/systemd/journald.conf.d
printf '[Journal]\nStorage=volatile\nRuntimeMaxUse=64M\n' \
  >/etc/systemd/journald.conf.d/fathom.conf

mkdir -p /var/lib/fathom/data

# Rebuild the initramfs now that live-boot and the kernel are both present.
update-initramfs -u -k all

apt-get clean
rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /tmp/* /var/log/*.log
