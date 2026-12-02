#!/bin/bash
# Fathom text session (tty1). Shows the summary, then a root shell for
# diagnostics. Runs only on the live image, which has no persistent state
# and no network, so a root shell here exposes nothing beyond the machine
# the operator is already sitting at.
clear
# The lock (if set up on FATHOM-DATA): nothing shows until it is unlocked.
/usr/bin/fathom-probe --unlock
clear
/usr/bin/fathom-probe --text
echo
if systemctl is-failed --quiet fathom-kiosk.service; then
  echo "The graphical session could not start. Try the 'safe graphics' boot entry."
  echo "Details: journalctl -u fathom-kiosk"
  echo
fi
echo "Commands: fathom-probe --pretty | lspci | lsusb | smartctl -a /dev/sdX | sensors"
echo "Type 'poweroff' or 'reboot' when finished."
echo
exec /bin/bash --login
