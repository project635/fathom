Fathom

Bootable hardware diagnostics on a USB stick. Fathom boots any PC straight into
a full-screen app that identifies the hardware, watches its sensors, benchmarks
it and stress-tests it, whether or not the installed operating system works.

It is a personal take on AIDA64 Extreme, with a different goal for the
interface: tell you what is wrong, not just list values.

  Status: Phase 0 (foundation). The image boots into the app and reads the
  processor, board, firmware, memory totals and boot security. Everything else
  on the roadmap below is planned, and the app shows those pages as “Phase N”.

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

  Fathom (safe graphics)                  The screen stays black or garbled.

  Fathom (load into memory)               You want to remove the stick, or test
                                          USB ports.

  Fathom (text summary only)              You only need the basics, or graphics
                                          will not start.

  Memtest86+                              Full RAM test. Turn Secure Boot off
                                          first.

  UEFI firmware settings                  Jump straight into the BIOS setup.
  -------------------------------------------------------------------------------

On first boot Fathom creates a FATHOM-DATA partition in the rest of the stick.
Windows can open it; reports and benchmark history are saved there.

Roadmap

  -------------------------------------------------------------------------------
  Phase                                   Delivers
  --------------------------------------- ---------------------------------------
  0                                       Image, kiosk, CI, boot test; processor,
                                          board, firmware, memory totals ✔

  1                                       Privileged reader; memory modules (SPD,
                                          XMP/EXPO), GPU, storage and SMART,
                                          displays (EDID), network, PCI/USB
                                          devices, battery

  2                                       Live sensors with graphs; insights
                                          engine (slow RAM, PCIe link downgrades,
                                          throttling, drive wear, hardware
                                          errors)

  3                                       Benchmarks: memory and cache, CPU
                                          integer/float/crypto, GPU (Vulkan),
                                          disk; saved history

  4                                       Stability test with temperature
                                          cut-offs and result verification

  5                                       One-click full checkup; HTML, JSON and
                                          PDF reports; v1.0
  -------------------------------------------------------------------------------

How it is built

    crates/fathom-core   Rust hardware engine (reads /proc and /sys), plus fathom-probe CLI
    app/                 Tauri 2 shell + Svelte 5 UI
    image/               Debian 13 live image recipe, boot menus, first-boot services
    .github/workflows    CI: tests, .deb, image, QEMU boot test, release on tags

-   System: Debian 13 with the newest backports kernel, booting through Debian’s
    Microsoft-signed shim and GRUB (UEFI, Secure Boot) or syslinux (legacy
    BIOS).
-   Session: the cage Wayland kiosk runs the app on tty1 as an unprivileged
    user. If graphics fail, a text summary takes over.
-   Testing: every build boots in QEMU with Secure Boot enforced and again with
    legacy BIOS, saves screenshots, and checks that the first boot created
    FATHOM-DATA.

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

Release: push a tag such as v0.1.0. CI builds, boot-tests and publishes the
image.

Licensing note

The image bundles Debian packages under their own licenses (GPL and others).
Each release includes fathom-<version>.packages, listing every package and
version; matching sources are available from Debian’s archive
(snapshot.debian.org).
