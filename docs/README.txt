Fathom

Bootable hardware diagnostics on a USB stick. Fathom boots any PC straight into
a full-screen app that identifies the hardware, watches its sensors, benchmarks
it and stress-tests it, whether or not the installed operating system works.

It is a personal take on AIDA64 Extreme, with a different goal for the
interface: tell you what is wrong, not just list values.

  Status: Phase 2 (live sensors and insights). The image boots into the app and
  reads the processor, board and firmware, memory modules with XMP/EXPO
  profiles, graphics, displays, drives with SMART health, network adapters,
  every PCI and USB device, and batteries. Sensors update every second with
  graphs, and the Insights page lists everything worth acting on. NVIDIA’s own
  driver and newer motherboard sensor drivers are included. Pages still to come
  are marked “P3” to “P5” in the app.

Using it

1.  Download fathom-<version>.img.xz from Releases.
2.  Write it to a USB stick (4 GB or larger; everything on the stick is erased):
    -   Rufus: select the .img.xz, and if asked, choose DD image mode.
    -   balenaEtcher: select the .img.xz and the stick, then Flash.
3.  Boot the PC from the stick (usually F12, F11, F8 or Esc at power-on).

Secure Boot can stay on. The boot menu offers:

  -------------------------------------------------------------------------------
  Entry                                   Use it when
  --------------------------------------- ---------------------------------------
  Fathom                                  Normal start.

  Fathom (safe graphics)                  The screen stays black or garbled. Also
                                          skips NVIDIA’s driver.

  Fathom (load into memory)               You want to remove the stick, or test
                                          USB ports.

  Fathom (text summary only)              You only need the basics, or graphics
                                          will not start.

  Memtest86+                              Full RAM test. Turn Secure Boot off
                                          first.

  UEFI firmware settings                  Jump straight into the BIOS setup.
  -------------------------------------------------------------------------------

On first boot Fathom creates a FATHOM-DATA partition in the rest of the stick.
Windows can open it. Every boot saves Fathom\last-snapshot.json there: a full
record of the machine, readable on any computer. Reports and benchmark history
will be saved there too.

If the PC skips the stick

If you have to pick the stick from the boot menu (F11/F12) every time even
though USB is first in the boot order, turn off Fast Boot in the BIOS. With it
on, many boards skip USB devices during startup. Also check that Boot Option #1
is the exact UEFI: <stick name> entry.

NVIDIA cards and Secure Boot (one time per PC)

Fathom includes NVIDIA’s driver (open kernel modules, GTX 16 / RTX 20 series and
newer), plus newer sensor drivers for ITE (Gigabyte, many ASRock) and Nuvoton
NCT6687 (most MSI) boards. These are signed with the Fathom key. With Secure
Boot on, a PC only runs them once it trusts that key; until then Fathom uses the
standard open-source drivers, and the screen always works.

If the key would help on this PC, the Graphics page shows Set up the key. This
requires a restart.

1.  Choose Set up the key, then Restart now.
2.  A blue screen appears before Fathom starts. Press any key when it says Press
    any key to perform MOK management (it waits 10 seconds).
3.  Choose Enroll MOK, Continue, Yes, type the password fathom (nothing shows
    while typing), then Reboot.

The key stays on that PC until you remove it, and covers every future Fathom
version. Nothing on the PC’s drives is changed. With Secure Boot off, no setup
is needed. Older NVIDIA cards (GTX 10 series and before) keep the open-source
driver.

To remove the key later from a Linux system:
sudo mokutil --delete fathom-mok.der (the certificate is in
image/rootfs/usr/share/fathom/ in this repo), then confirm on the blue screen
after restarting.

What it tells you

Where the hardware itself shows a problem, the page says so in plain words:

-   Memory running below its XMP/EXPO rating, or a single module in
    single-channel mode
-   A graphics card on fewer PCIe lanes than it supports; an NVMe drive on a
    slower link
-   A USB 3 device stuck at USB 2 speed
-   Drive health problems reported by the drive (failed self-check, pending or
    uncorrectable sectors, media errors), plus wear and temperature worth
    watching
-   Battery capacity below 80% of new
-   Hot or throttling processor, fans that report 0 RPM, hardware errors in the
    kernel log (machine checks, PCIe errors, disk I/O errors)

The Insights page collects every finding, most serious first, and the Sensors
page shows each reading live with its lowest and highest value since Fathom
started.

Easy mode explains each value; Pro mode shows every field, timing tables, IDs
and the read notes (what could not be read on this machine, and why).

Roadmap

  -------------------------------------------------------------------------------
  Phase                                   Delivers
  --------------------------------------- ---------------------------------------
  0                                       Image, kiosk, CI, boot test; processor,
                                          board, firmware, memory totals ✔

  1                                       Privileged reader; memory modules (SPD,
                                          XMP/EXPO), GPU, storage and SMART,
                                          displays (EDID), network, PCI/USB
                                          devices, battery ✔

  2                                       Live sensors with graphs; insights
                                          engine; signed NVIDIA and sensor
                                          drivers ✔

  3                                       Benchmarks: memory and cache, CPU
                                          integer/float/crypto, GPU (Vulkan),
                                          disk; saved history

  4                                       Stability test with temperature
                                          cut-offs and result verification

  5                                       One-click full checkup; HTML, JSON and
                                          PDF reports; v1.0
  -------------------------------------------------------------------------------

How it is built

    crates/fathom-core   Rust hardware engine (reads /proc, /sys, SMBIOS, SPD, EDID, SMART),
                         fathom-probe CLI and fathomd (privileged reader service)
    app/                 Tauri 2 shell + Svelte 5 UI
    image/               Debian 13 live image recipe, boot menus, first-boot services
    .github/workflows    CI: tests, .deb, signed drivers, image, QEMU boot test, release

-   System: Debian 13 with the newest backports kernel, booting through Debian’s
    Microsoft-signed shim and GRUB (UEFI, Secure Boot) or syslinux (legacy
    BIOS).
-   Session: the cage Wayland kiosk runs the app on tty1 as an unprivileged
    user. If graphics fail, a text summary takes over.
-   Privileged reads: fathomd runs as root. It reads what only root may (SMBIOS
    tables, SPD chips, SMART, serial numbers, the kernel log) and answers the
    app over a socket only the kiosk user can open. Without it the app still
    works, with “Limited” access shown in the status bar. It writes in exactly
    two places: one snapshot per boot on FATHOM-DATA, and the driver key request
    (mokutil   --import), which does nothing until a person confirms it on the
    blue screen.
-   Signed drivers: the CI job drivers builds NVIDIA’s open kernel modules (from
    NVIDIA’s Debian 13 repository), it87 and nct6687 for the image’s kernel in a
    throwaway container, and signs them with the Fathom key. The image receives
    only the signed modules plus NVIDIA’s runtime libraries (GSP firmware, NVML
    for nvidia-smi, EGL/GBM for the display), not the CUDA stack, the compiler
    or the key. At boot, fathom-drivers.service tries NVIDIA’s driver and falls
    back to nouveau; sensor drivers fall back to the kernel’s own.
-   Testing: every build boots in QEMU with Secure Boot enforced (with an
    emulated NVMe drive, SATA disk and Ethernet card) and again with legacy
    BIOS. It clicks through every page, saves screenshots to the
    boot-screenshots branch, checks that FATHOM-DATA was created, and verifies
    the hardware snapshot the image saved there.

Development

Requirements: Rust (stable), Node 22. The UI runs on any OS with sample data.

    # Hardware engine
    cargo test -p fathom-core
    cargo run -p fathom-core --bin fathom-probe -- --text     # read this machine

    # UI in a browser, with the labelled sample machine
    cd app
    npm install
    npm run sample        # regenerate public/sample/snapshot.json
    npm run dev           # http://localhost:1420

    # Desktop window (Windows shows sample data; Linux reads real hardware)
    npx tauri dev

After changing crates/fathom-core/src/model.rs, run npm run types in app/ to
regenerate the TypeScript types, and commit them (CI checks they match).

Building the image needs root on Debian 13; CI does it in a privileged
debian:trixie container:

    sudo image/build.sh target/release/bundle/deb/fathom_0.1.0_amd64.deb 0.1.0

Driver signing key

The private key lives only in the repository secret FATHOM_MOK_KEY (Settings →
Secrets and variables → Actions). The public certificate is committed at
image/rootfs/usr/share/fathom/fathom-mok.der (CN “Fathom driver signing key”,
SHA-256 65:2C:25:F4:…:71:59:B6). The build checks that the two match. Replacing
the key means every PC has to enroll the new one.

Release: on GitHub open Actions → build → Run workflow, enter a version such as
0.2.0, and run it. CI builds, boot-tests, then creates the tag and the release
with the image attached. Pushing a v* tag does the same.

Licensing note

The image bundles Debian packages under their own licenses (GPL and others).
Each release includes fathom-<version>.packages, listing every package and
version; matching sources are available from Debian’s archive
(snapshot.debian.org).

The NVIDIA components are redistributed unmodified under NVIDIA’s license (the
open kernel modules are MIT/GPLv2; each runtime package’s license is in
/usr/share/doc/<package>/copyright on the image). it87 and nct6687 are GPLv2;
the exact source commits are listed at the end of the .packages file and in
/usr/share/fathom/drivers.env on the image.
