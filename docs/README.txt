Fathom

Bootable hardware diagnostics on a USB stick. Fathom boots any PC
straight into a full-screen app that identifies the hardware, watches
its sensors, benchmarks it and stress-tests it, whether or not the
installed operating system works.

It is a personal take on AIDA64 Extreme, with a different goal for the
interface: tell you what is wrong, not just list values.

  Status: 1.6. The image boots into the app and reads the processor,
  board and firmware, memory modules with XMP/EXPO profiles, graphics,
  displays, drives with SMART health, network adapters, every PCI and
  USB device, and batteries. Sensors update every second with graphs,
  the Insights page lists everything worth acting on, the Benchmarks
  page measures memory, cache, processor, drives and the graphics card,
  the Stability test puts them all under checked full load, and one
  click runs a full checkup that saves a report as HTML, PDF and JSON.
  NVIDIA’s own driver and newer motherboard sensor drivers are included,
  and motherboard voltages are named and checked against spec. Fathom
  for Windows reads the PC it runs on live, opens the stick’s saved
  results inside Windows and moves them to the PC to free space. On the
  stick, Drives, a Terminal with a cheat sheet and Hivewright work on
  the PC’s own drives and on an installed Windows’ registry while
  Windows is not running. An optional lock asks for a Google
  Authenticator code or a PIN first.

Using it

1.  Download fathom-<version>.img.xz from Releases.
2.  Write it to a USB stick (4 GB or larger; everything on the stick is
    erased):
    -   Rufus: select the .img.xz, and if asked, choose DD image mode.
    -   balenaEtcher: select the .img.xz and the stick, then Flash.
3.  Boot the PC from the stick (usually F12, F11, F8 or Esc at
    power-on).

Secure Boot can stay on. The boot menu offers:

  -----------------------------------------------------------------------
  Entry                               Use it when
  ----------------------------------- -----------------------------------
  Fathom                              Normal start.

  Fathom (safe graphics)              The screen stays black or garbled.
                                      Also skips NVIDIA’s driver.

  Fathom (load into memory)           You want to remove the stick, or
                                      test USB ports.

  Fathom (text summary only)          You only need the basics, or
                                      graphics will not start.

  Memtest86+                          Full RAM test. Turn Secure Boot off
                                      first.

  UEFI firmware settings              Jump straight into the BIOS setup.
  -----------------------------------------------------------------------

On first boot Fathom creates a FATHOM-DATA partition in the rest of the
stick. Windows can open it. Every boot saves Fathom\last-snapshot.json
there: a full record of the machine, readable on any computer. Reports
and benchmark history will be saved there too.

If the PC skips the stick

If you have to pick the stick from the boot menu (F11/F12) every time
even though USB is first in the boot order, turn off Fast Boot in the
BIOS. With it on, many boards skip USB devices during startup. Also
check that Boot Option #1 is the exact UEFI: <stick name> entry.

NVIDIA cards and Secure Boot (one time per PC)

Fathom includes NVIDIA’s driver (open kernel modules, GTX 16 / RTX 20
series and newer), plus newer sensor drivers for ITE (Gigabyte, many
ASRock) and Nuvoton NCT6687 (most MSI) boards. These are signed with the
Fathom key. With Secure Boot on, a PC only runs them once it trusts that
key; until then Fathom uses the standard open-source drivers, and the
screen always works.

If the key would help on this PC, the Graphics page shows Set up the
key. This requires a restart.

1.  Choose Set up the key, then Restart now.
2.  A blue screen appears before Fathom starts. Press any key when it
    says Press any key to perform MOK management (it waits 10 seconds).
3.  Choose Enroll MOK, Continue, Yes, type the password fathom (nothing
    shows while typing), then Reboot.

The key stays on that PC until you remove it, and covers every future
Fathom version. Nothing on the PC’s drives is changed. With Secure Boot
off, no setup is needed. Older NVIDIA cards (GTX 10 series and before)
keep the open-source driver.

To remove the key later from a Linux system:
sudo mokutil --delete fathom-mok.der (the certificate is in
image/rootfs/usr/share/fathom/ in this repo), then confirm on the blue
screen after restarting.

What it tells you

Where the hardware itself shows a problem, the page says so in plain
words:

-   Memory running below its XMP/EXPO rating, or a single module in
    single-channel mode
-   A graphics card on fewer PCIe lanes than it supports; an NVMe drive
    on a slower link
-   A USB 3 device stuck at USB 2 speed
-   Drive health problems reported by the drive (failed self-check,
    pending or uncorrectable sectors, media errors), plus wear and
    temperature worth watching
-   Battery capacity below 80% of new
-   Hot or throttling processor, fans that report 0 RPM, hardware errors
    in the kernel log (machine checks, PCIe errors, disk I/O errors)
-   Power supply rails: +12V, +5V or +3.3V more than 5% from their rated
    value (the ATX limit; more than 10% is a risk), and a CMOS battery
    under 2.8 V

The Insights page collects every finding, most serious first, and the
Sensors page shows each reading live with its lowest and highest value
since Fathom started.

Motherboard voltages (on the Sensors page and in reports) show each rail
(CPU core, +12V, +5V, +3.3V, standby, DRAM, CMOS battery…) with its
expected value and whether it is within spec. The motherboard’s sensor
chip measures the 12 V and 5 V rails through resistor dividers, and
which input carries which rail is the board maker’s choice, so Fathom
needs to know the board:

-   99 boards (ASUS, ASRock and others with Nuvoton NCT6776–NCT6799
    chips) are named and scaled from LibreHardwareMonitor’s board
    tables.
-   On other boards with an NCT6779-or-newer chip, the rails the chip
    measures itself (+3.3V, +3.3V standby, AVCC, CMOS battery) are still
    named; the rest are shown as read and marked unscaled.
-   MSI boards (NCT6687) are named and scaled by their driver. Gigabyte
    boards (ITE chips) show unscaled inputs for now.
-   In Fathom for Windows, LibreHardwareMonitor reads the chip and
    Fathom applies the same tables, so a board shows the same rails on
    the stick and in Windows.

Easy mode explains each value; Pro mode shows every field, timing
tables, IDs and the read notes (what could not be read on this machine,
and why).

Benchmarks

Run all benchmarks takes about two minutes; each group, drive, graphics
card and single test also has its own Run button. Leave the PC alone
while it runs.

  -----------------------------------------------------------------------
  Group                               Tests
  ----------------------------------- -----------------------------------
  Memory                              Read, write and copy speed (GB/s),
                                      latency (ns)

  Cache                               The same for L1, L2 and L3 (all
                                      cores together)

  Processor                           Integer (Queens), floating point
                                      (single and double precision),
                                      AES-256, SHA-256, compression; one
                                      core and all cores

  Drives                              Sequential read, random 4K read 32
                                      at once and one at a time (MB/s);
                                      write speed on the stick’s
                                      FATHOM-DATA only

  Graphics                            Compute speed (single and double
                                      precision, GFLOPS) and video memory
                                      copy (GB/s), through Vulkan
  -----------------------------------------------------------------------

-   Context: each score is shown against what the hardware allows where
    that can be worked out (memory: channels × speed × 8 bytes; drives:
    the PCIe or SATA link) and against this PC’s previous run.
-   Safe for drives: drives are only read (opened read-only), never
    written. Drives that already report failing health are skipped, so a
    dying drive is not pushed harder.
-   Fair numbers: Fathom sets the processor to maximum performance for
    the run and back afterwards, warms it up first, and takes the best
    of three tries (drive and graphics tests run once, for longer). It
    notes when the processor throttled from heat or the PC was on
    battery.
-   History: every run is saved on FATHOM-DATA (Fathom/benchmarks/). In
    Pro mode, Compare PCs ranks every PC tested with the same stick,
    test by test.
-   Scores compare between Fathom runs and PCs, not with AIDA64 or other
    programs (different test code).

Stability test

Puts the processor, memory and cache, graphics card and drives under
full load at the same time and checks every result. Choose the parts
(all are ticked by default) and a length: 15 minutes, 1 hour, 4 hours,
or until you stop it.

  -----------------------------------------------------------------------
  Part                    Load                    How results are checked
  ----------------------- ----------------------- -----------------------
  Processor               Math on every core      Every answer must match
                          (floating point,        a reference worked out
                          integer, hashing)       at the start on two
                                                  different cores

  Memory and cache        About 70% of free       Patterns and their
                          memory, plus a          exact inverse are
                          cache-sized block       written and read back,
                                                  so every bit is tested
                                                  as 0 and 1

  Graphics card           Vulkan compute          The same work must give
                                                  bit-identical output
                                                  every round

  Drives                  Reads every drive end   Read errors fail the
                          to end; nothing is      test; some blocks are
                          written                 read twice and must
                                                  match
  -----------------------------------------------------------------------

The kernel log is watched at the same time for hardware errors (machine
checks, memory, PCIe and drive errors).

-   Stops at the first error, with what failed and when, plus advice
    (for example: turn off XMP/EXPO and test again, then Memtest86+ from
    the boot menu).
-   Stops when a part gets too hot: the processor at 95 °C, the graphics
    card at 90 °C (its core temperature). The result reads “Stopped:
    overheating”. The graphics heat limit needs a temperature reading
    from its driver; without one, the page says the graphics card ran
    without a heat limit.
-   Live view: elapsed time, temperatures with the stop limits on a
    graph, processor clock and power, and what each part has checked so
    far. Stop asks for a second click.
-   Results are saved on FATHOM-DATA (Fathom/stability/) and the last
    one is shown when you open the page.
-   It is not a formal proof: a fault that gives the same wrong answer
    on every core could pass. Memtest86+ on the boot menu remains the
    deep memory test.

Full checkup and reports

Run full checkup (on the Overview or Reports page) runs every benchmark,
then a stability test of every part, then saves a report. Pick the
length each time:

  -----------------------------------------------------------------------
  Checkup                 What runs               Time
  ----------------------- ----------------------- -----------------------
  Quick                   Benchmarks and a        About 5 minutes
                          3-minute stability test 

  Thorough                Benchmarks and a        About 20 minutes
                          15-minute stability     
                          test                    
  -----------------------------------------------------------------------

The page shows each step as it runs; you can look at other pages
meanwhile. Stop asks for a second click. Save a report now, without
tests saves one from the hardware alone (with your latest benchmark and
stability runs on this PC, if any).

-   Page 1 is for anyone: an overall result (Healthy, Needs attention or
    Problems found), the key hardware, what was found with what to do
    about each item, and a one-line summary of each test. Detail pages
    follow: processor, memory modules, graphics and displays, drives
    with SMART, network, battery, kernel log errors, every benchmark,
    the stability test with its temperature graph, and every device.
-   Serial numbers are left out by default: serials, UUIDs, MAC
    addresses, the host name and the PC’s comparison key are removed, so
    a report is safe to share. Tick Include serial numbers for warranty
    or inventory records.
-   Saved on the stick in FATHOM-DATA, Fathom\reports\, as three files
    with the same name (date, time and PC): .html opens in any browser,
    .pdf prints, .json holds every value for scripts. The PDF is made on
    the stick by WeasyPrint from the same HTML.
-   The Reports page lists saved reports, newest first, and opens them
    inside Fathom.

Drives, Terminal and Hivewright (on the stick)

The Tools group works on the PC’s own drives, for example to repair a
Windows that no longer starts.

-   Drives lists every disk and partition: size, file system, its role
    (EFI System, Windows recovery…), whether it holds Windows, and
    Windows’ state.
    -   Partitions open read-only unless you choose Allow changes (and
        confirm).
    -   A Windows that is hibernated or was shut down with Fast Startup
        stays read-only: Windows would overwrite changes, or be damaged,
        when it resumes. The page says how to fix it: start Windows and
        shut it down fully (hold Shift while choosing Shut down), or
        turn off Fast Startup.
    -   Fathom decides “hibernated” exactly as ntfs-3g does:
        hiberfil.sys starting with hibr/HIBR (or shorter than its 4 KB
        header). A Windows that resumed once and was later shut down
        fully (wake) opens for changes (fixed in 1.5.1; 1.5.0 wrongly
        kept it read-only).
    -   BitLocker drives unlock with their 48-digit recovery key (from
        aka.ms/myrecoverykey, or aka.ms/aadrecoverykey for work or
        school accounts) or password. The key opens the drive and is not
        stored.
    -   Open in terminal and Open in Hivewright start from a partition.
-   Terminal is a root shell with full rights over the PC’s drives.
    Shells keep running when you switch pages; open as many as you need.
    Lines are a little taller than the font (1.5.1), so underscores are
    never cut off at any screen scale.
    -   Cheat sheet (button, or F1) opens beside the terminal: commands
        for finding the PC’s drives, getting around, copying files
        between drives and onto FATHOM-DATA (cp, rsync with progress),
        finding files by name, type, size, date or text, looking inside
        files, disk space, archives and careful deletes, plus a filter
        box. Clicking a command types it at the prompt without running
        it; highlighted words (FILE, DESTINATION…) are yours to replace,
        then press Enter. Your drives lists the partitions open on the
        Drives page and FATHOM-DATA, one click to cd there.
    -   The stick includes rsync, nano (editor), tree, file, ncdu (disk
        usage browser) and unzip alongside the standard commands.
    -   FATHOM-DATA is exFAT, which cannot store Linux owners and
        permissions, so the sheet copies with
        cp -r --preserve=timestamps and rsync -rt, not cp -a or rsync -a
        (those report errors there).
-   Hivewright is the registry tool from Hivewright, working on an
    installed Windows that is not running:
    -   Scan and clean: the same nine checks and honesty rule as
        Hivewright on Windows (an entry is flagged only when it provably
        points at nothing), for the whole PC and every user at once;
        each finding names its user. Safe items start selected; startup
        programs ask before they are removed. COM classes are scanned in
        Pro mode.
    -   Tweaks: Hivewright’s whole catalog (Easy mode shows the common
        ones). Each is marked whole PC or per user; per-user tweaks
        apply to the user you pick, or to every user. High-risk tweaks
        ask first. Changes take effect when Windows next starts.
        -   Built-in Administrator account (1.6): an Accounts card at
            the top of Tweaks turns Windows’ built-in Administrator
            (RID 500) on or off — the offline equivalent of
            net user administrator /active:yes, done in the SAM hive. It
            is not part of Hivewright’s catalog; it is built into Fathom
            and works only from the stick. Enabling asks first and warns
            that a passwordless admin lets anyone who boots the PC sign
            in with full rights. Backed up to FATHOM-DATA and reversible
            from the Undo Center.
    -   Registry editor: browse the machine’s registry and each user’s;
        add, change, rename and delete values; add and delete keys.
    -   Undo Center: every clean, tweak and edit, newest first; undo one
        change or a whole session.
    -   Backups: before each change, the registry files it touches are
        copied to FATHOM-DATA (hivewright/undo/<session>) and the change
        is journaled there, so it can be undone later, even from another
        boot. Changes need FATHOM-DATA.

The lock (Security page)

Fathom can ask for a code before showing anything: on the stick
(including the text-summary boot entry) and in Fathom for Windows. It is
off until you set it up.

-   Setup (Security page): choose a PIN of 6 to 12 digits, scan the QR
    code with Google Authenticator (or any authenticator app) and enter
    the code it shows, then write down the 10 recovery codes, which are
    shown once.
-   Unlocking: a code from the app, the PIN, or a recovery code (each
    works once). The PIN works when a PC’s clock is wrong. Codes are
    accepted for whole-hour clock offsets too, because Windows keeps the
    PC’s clock in local time.
-   Wrong guesses: after three, each try waits longer (5 seconds,
    doubling, up to 15 minutes), and restarting does not reset the wait.
-   Lock in the top bar locks again; the Security page changes the PIN,
    sets up a new phone, makes new recovery codes, or turns the lock off
    (after one more code).
-   Fathom for Windows uses the plugged-in stick’s lock and keeps a copy
    on the PC, so it also asks when the stick is not plugged in.
-   What it is: a lock against people using Fathom without you, not
    encryption. The settings are in Fathom\lock.json on FATHOM-DATA (the
    PIN and recovery codes only as Argon2id hashes). Someone with the
    stick and another computer can read saved results or delete that
    file to remove the lock; that is also the way back in if the phone,
    PIN and recovery codes are all lost.
-   The stick also has no login prompts on other consoles
    (Ctrl+Alt+F2…), and “load into memory” still reads FATHOM-DATA, so
    neither skips the lock.

Fathom for Windows

Plug the stick into a Windows PC and open Fathom.exe on its FATHOM-DATA
drive. The stick puts it there the first time it starts a PC; it is also
on the release page as a portable .exe and as an installer.

-   This PC, live. Fathom for Windows opens on the PC it runs on: every
    hardware page (processor, board and firmware, memory modules,
    graphics, drives with health and wear, displays, network, PCI and
    USB devices, battery) and the Insights page, with sensors updating
    every second on the Sensors page and in the status bar. A saved
    record opened from Saved results replaces it until you choose Back
    to this PC.
-   Motherboard sensors need PawnIO. Windows only lets programs read the
    motherboard’s sensor chip (voltages, most fans, board temperatures)
    through a kernel driver. The Sensors page offers Install PawnIO:
    Fathom downloads PawnIO’s installer from its official release page,
    accepts it only with a valid digital signature, and installs it; the
    readings appear without reopening Fathom. If Windows does not start
    the driver straight away, Fathom says so: this requires a restart.
    PawnIO can be removed from Installed apps.
-   Saved results lists every report, benchmark run, stability test and
    hardware record (the stick saves one each time it starts a PC),
    whether it is still on the stick or already moved to this PC. Each
    one is marked On stick or On this PC, and opens inside Fathom:
    reports in a viewer, hardware records on the hardware pages,
    benchmark and stability runs on their own pages.
-   Move all to this PC (or tick some and Move selected) frees space on
    the stick. Each file is copied to the PC folder, flushed to disk,
    read back and compared byte for byte (SHA-256) with the original.
    Only when every file of a result matches is it deleted from the
    stick, so an unplugged stick or a full PC drive never loses a
    result. A file with the same name but different contents is kept,
    and the new one is saved as name-2.
-   The PC folder is Documents\Fathom unless you choose another with
    Change folder; it uses the same layout as the stick (reports,
    benchmarks, stability, snapshots), so the files are easy to find and
    back up.
-   When the stick is nearly full (under 10% or 1 GB free on
    FATHOM-DATA), Fathom on the stick shows a banner saying so.
-   Fathom for Windows asks for administrator rights when it opens. It
    is not code-signed yet, so the first time SmartScreen says “Windows
    protected your PC”: choose More info, then Run anyway.
-   Hivewright opens Hivewright.exe, which the stick carries next to
    Fathom.exe, to clean, tweak and edit the registry of the Windows it
    runs on.
-   Benchmarks and the stability test run only on the stick: inside
    Windows the numbers would measure Windows’ background work too.

Roadmap

  -----------------------------------------------------------------------
  Phase                               Delivers
  ----------------------------------- -----------------------------------
  0                                   Image, kiosk, CI, boot test;
                                      processor, board, firmware, memory
                                      totals ✔

  1                                   Privileged reader; memory modules
                                      (SPD, XMP/EXPO), GPU, storage and
                                      SMART, displays (EDID), network,
                                      PCI/USB devices, battery ✔

  2                                   Live sensors with graphs; insights
                                      engine; signed NVIDIA and sensor
                                      drivers ✔

  3                                   Benchmarks: memory and cache, CPU
                                      integer/float/crypto, GPU (Vulkan),
                                      drives; saved history and PC
                                      ranking ✔

  4                                   Stability test with temperature
                                      cut-offs and result verification ✔

  5                                   One-click full checkup; HTML, JSON
                                      and PDF reports; v1.0 ✔

  6                                   Fathom for Windows: saved results
                                      and verified move off the stick
                                      (1.1) ✔; this PC’s hardware live
                                      inside Windows, motherboard
                                      voltages (1.2) ✔

  7                                   Drives, Terminal and offline
                                      Hivewright on the stick;
                                      Hivewright.exe on the stick for
                                      Windows (1.3) ✔

  8                                   Lock with Google Authenticator
                                      codes or a PIN, on the stick and in
                                      Fathom for Windows (1.4) ✔

  9                                   Terminal cheat sheet, every command
                                      tested on the image (1.5) ✔
  -----------------------------------------------------------------------

How it is built

    crates/fathom-core   Rust hardware engine (reads /proc, /sys, SMBIOS, SPD, EDID, SMART),
                         benchmarks, stability test, results library (list, verified move),
                         fathom-probe CLI, fathomd (privileged service) and fathom-bench
                         (benchmark and stability runner)
    app/                 Tauri 2 shell + Svelte 5 UI (the stick's app and Fathom for Windows)
    windows/fathom-sensors  Fathom for Windows' sensor helper (C#, LibreHardwareMonitor)
    crates/fathom-core/src/offline  Drives, offline registry (libhivex), Hivewright's scan,
                         clean, tweaks, editor and undo journal; fathom-drives root helper
    image/               Debian 13 live image recipe, boot menus, first-boot services
    .github/workflows    CI: tests, .deb, signed drivers, image, QEMU boot test, release

-   System: Debian 13 with the newest backports kernel, booting through
    Debian’s Microsoft-signed shim and GRUB (UEFI, Secure Boot) or
    syslinux (legacy BIOS).
-   Session: the cage Wayland kiosk runs the app on tty1 as an
    unprivileged user. If graphics fail, a text summary takes over.
-   Privileged reads: fathomd runs as root. It reads what only root may
    (SMBIOS tables, SPD chips, SMART, serial numbers, the kernel log)
    and answers the app over a socket only the kiosk user can open.
    Without it the app still works, with “Limited” access shown in the
    status bar. It writes in exactly two places: FATHOM-DATA (a hardware
    record per boot, benchmark and stability runs, reports), and the
    driver key request (mokutil --import), which does nothing until a
    person confirms it on the blue screen.
-   Benchmarks: fathomd starts fathom-bench as a separate process, so
    the measurements stay out of the app and Stop is a clean kill.
    Memory reads use explicit AVX2/AVX-512 loads; GPU tests are Vulkan
    compute shaders (crates/fathom-core/src/bench/shaders/), on any
    vendor’s driver.
-   Fathom for Windows: the same app, built for Windows in CI, in viewer
    mode: no fathomd, no tests. The Linux-only parts of fathom-core
    (hardware readers, benchmark and stability runners, the fathomd
    client) are compiled only where the fathom_live flag is set (Linux);
    FATHOM_PORTABLE=1 checks the Windows subset on Linux. The image
    carries Fathom.exe on its boot partition, which Windows does not
    show, and fathom-data.service copies it to FATHOM-DATA.
    FATHOM_VIEWER=1 FATHOM_STICK=<folder> FATHOM_PC_FOLDER=<folder> runs
    viewer mode on Linux against test folders.
-   Reading Windows live: fathom-sensors.exe (built in CI from
    LibreHardwareMonitor at the commit the voltage tables came from)
    reports the raw SMBIOS table, display EDIDs, drives and their
    reliability counters, network adapters, PCI and USB devices,
    batteries and LibreHardwareMonitor’s sensor tree as JSON.
    fathom-core’s winlive module turns that into the same snapshot and
    sensor frames the stick produces, through the stick’s own SMBIOS,
    EDID and voltage code. The helper is embedded in Fathom.exe
    (FATHOM_SENSORS_EXE at build time), so the portable exe works on its
    own; it is written once to Fathom’s app-data folder and runs without
    a console window.
-   Offline Windows tools: mounting and BitLocker need root, so the app
    calls fathom-drives through sudo; /etc/sudoers.d/fathom lets the
    kiosk user run exactly that program and the Terminal’s
    /usr/lib/fathom/root-shell as root. fathom-drives acts only on the
    PC’s own partitions (never the stick), mounts them under
    /run/fathom-drives/mnt with ntfs-3g (owned by the kiosk user),
    refuses changes when hiberfil.sys says Windows will resume, and
    double-checks that a read-write mount really is read-write (ntfs-3g
    quietly falls back to read-only on an unclean Windows). BitLocker
    opens with cryptsetup (BITLK). Registry files are read and written
    with libhivex, loaded at run time. Hivewright’s rules and tweak
    catalog are ported from its C# source; the catalog file is the same
    one (CI checks it against the pinned Hivewright commit), and
    registry paths keep Windows’ names (HKLM\SOFTWARE\…, HKCU\…) and map
    to the hive files, including each user’s NTUSER.DAT and UsrClass.dat
    and the 32-bit views. Hivewright.exe is built in CI from its
    repository at a pinned commit and travels on the stick next to
    Fathom.exe.
-   Signed drivers: the CI job drivers builds NVIDIA’s open kernel
    modules (from NVIDIA’s Debian 13 repository), it87 and nct6687 for
    the image’s kernel in a throwaway container, and signs them with the
    Fathom key. The image receives only the signed modules plus NVIDIA’s
    runtime libraries (GSP firmware, NVML for nvidia-smi, EGL/GBM for
    the display), not the CUDA stack, the compiler or the key. At boot,
    fathom-drivers.service tries NVIDIA’s driver and falls back to
    nouveau; sensor drivers fall back to the kernel’s own.
-   Testing: every build boots in QEMU with Secure Boot enforced (with
    an emulated NVMe drive, SATA disk and Ethernet card) and again with
    legacy BIOS. It clicks through every page, saves screenshots to the
    boot-screenshots branch, checks that FATHOM-DATA was created, and
    verifies the hardware snapshot the image saved there. A third boot
    adds fathom.autobench fathom.autostress   fathom.autoreport, so the
    image runs every benchmark, a one-minute stability test and saves a
    report by itself; the test checks both saved runs and that the
    report has its HTML, JSON and a real PDF, with no serial numbers or
    MAC addresses. It also checks that Fathom.exe and Hivewright.exe
    reached FATHOM-DATA and a dated hardware record was saved. The
    emulated SATA disk holds two made-up Windows installations on NTFS
    (one hibernated; image/make-test-windows.sh), and in the third boot
    fathom.autotools runs the offline tools self-check as the kiosk
    user: drives through the sudo helper, read-only for the hibernated
    one and changes refused, a scan that finds the planted leftovers for
    every user, clean, backups, undo, the Terminal’s root shell, and
    every Terminal cheat sheet command, run through that shell against a
    made-up user’s files (copies between the Windows partitions and
    FATHOM-DATA, finds, archives, deletes; the sheet and the test read
    the same offline/cheatsheet.json). A fourth boot sets up a lock on
    the stick, checks that a wrong code is refused, and unlocks it with
    an authenticator code the test computes itself. The Windows job
    builds Hivewright.exe (and checks it starts), the sensor helper, has
    it read the runner and checks the report converts into a full
    snapshot, installs PawnIO with the one-click path and records
    whether it needed a restart, runs the library tests on Windows
    (including the verified move), builds the portable .exe and the
    installer, and checks that Fathom.exe starts. The core job also
    compares Fathom’s memory speed with an independent STREAM-style
    reference on the same machine and fails the build if Fathom reads
    more than 15% lower.

Development

Requirements: Rust (stable), Node 22. The UI runs on any OS with sample
data.

    # Hardware engine
    cargo test -p fathom-core
    cargo run -p fathom-core --bin fathom-probe -- --text     # read this machine

    # UI in a browser, with the labelled sample machine
    cd app
    npm install
    npm run sample        # regenerate public/sample/snapshot.json
    npm run dev           # http://localhost:1420
                          # add ?viewer for Fathom for Windows (?viewer=empty: no stick,
                          # ?viewer=live: reading this PC)

    # Desktop window (Windows: Fathom for Windows; Linux reads real hardware)
    npx tauri dev

After changing crates/fathom-core/src/model.rs, run npm run types in
app/ to regenerate the TypeScript types, and commit them (CI checks they
match).

Building the image needs root on Debian 13; CI does it in a privileged
debian:trixie container:

    sudo image/build.sh target/release/bundle/deb/fathom_0.1.0_amd64.deb 0.1.0

Driver signing key

The private key lives only in the repository secret FATHOM_MOK_KEY
(Settings → Secrets and variables → Actions). The public certificate is
committed at image/rootfs/usr/share/fathom/fathom-mok.der (CN “Fathom
driver signing key”, SHA-256 65:2C:25:F4:…:71:59:B6). The build checks
that the two match. Replacing the key means every PC has to enroll the
new one.

Release: on GitHub open Actions → build → Run workflow, enter a version
such as 0.2.0, and run it. CI builds, boot-tests, then creates the tag
and the release with the image attached. Pushing a v* tag does the same.

Licensing note

The image bundles Debian packages under their own licenses (GPL and
others). Each release includes fathom-<version>.packages, listing every
package and version; matching sources are available from Debian’s
archive (snapshot.debian.org).

The NVIDIA components are redistributed unmodified under NVIDIA’s
license (the open kernel modules are MIT/GPLv2; each runtime package’s
license is in /usr/share/doc/<package>/copyright on the image). it87 and
nct6687 are GPLv2; the exact source commits are listed at the end of the
.packages file and in /usr/share/fathom/drivers.env on the image.

crates/fathom-core/src/voltage_boards.rs (the motherboard voltage
layouts) is generated by tools/port-lhm-voltages.py from
LibreHardwareMonitor and, like its source, is under the Mozilla Public
License 2.0; the file names the source commit. The input scaling it
relies on is checked against the Linux nct6775 driver (scale_in,
scale_in_6798).

Fathom for Windows embeds fathom-sensors.exe, which includes
LibreHardwareMonitorLib (MPL-2.0) built unmodified from the pinned
commit named in .github/workflows/build.yml; its source is at that
commit on GitHub. PawnIO is not shipped with Fathom: it is downloaded
from its publisher when you choose to install it.

Offline registry access uses libhivex (LGPL-2.1, from libguestfs),
loaded at run time from Debian’s libhivex0 package. Its “minimal” test
hive is included in crates/fathom-core/tests/fixtures/ for tests. The
Terminal uses xterm.js (MIT). The lock uses the RustCrypto hmac, sha1
and argon2 crates and qrcode (MIT or Apache-2.0).
