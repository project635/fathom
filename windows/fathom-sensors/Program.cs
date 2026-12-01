// Fathom for Windows: sensor and hardware helper.
//
//   fathom-sensors snapshot          one JSON report (hardware, OS, sensors, PawnIO)
//   fathom-sensors watch             one JSON sensor frame per second, until stdout closes
//   fathom-sensors install-pawnio    download PawnIO's official installer, check its
//                                    signature, run it, report the result as JSON
//
// The JSON shapes match crates/fathom-core/src/winlive.rs. Every section is
// read independently: a Windows feature that is missing or denied leaves its
// field empty instead of failing the report.

using System.Diagnostics;
using System.Management;
using System.Net.NetworkInformation;
using System.Runtime.InteropServices;
using System.Security.Cryptography.X509Certificates;
using System.Text.Json;
using System.Text.Json.Nodes;
using LibreHardwareMonitor.Hardware;
using Microsoft.Win32;

namespace FathomSensors;

internal static class Program
{
    private static int Main(string[] args)
    {
        string mode = args.Length > 0 ? args[0] : "snapshot";
        try
        {
            switch (mode)
            {
                case "install-pawnio":
                    Print(PawnIoInstaller.Install());
                    return 0;
                case "pawnio-status":
                    Print(PawnIoStatus());
                    return 0;
                case "watch":
                    Watch();
                    return 0;
                default:
                    Print(Snapshot());
                    return 0;
            }
        }
        catch (Exception e)
        {
            Console.Error.WriteLine($"fathom-sensors: {e}");
            return 1;
        }
    }

    private static void Print(JsonNode node) => Console.Out.WriteLine(node.ToJsonString());

    private static Computer OpenComputer()
    {
        var c = new Computer
        {
            IsCpuEnabled = true,
            IsGpuEnabled = true,
            IsMemoryEnabled = true,
            IsMotherboardEnabled = true,
            IsStorageEnabled = true,
            IsBatteryEnabled = true,
            IsControllerEnabled = true,
            IsPsuEnabled = true,
        };
        c.Open();
        return c;
    }

    /// One sensor frame per second until Fathom closes our stdout.
    private static void Watch()
    {
        Computer c = OpenComputer();
        try
        {
            while (true)
            {
                Console.Out.WriteLine(Frame(c).ToJsonString());
                Console.Out.Flush();
                Thread.Sleep(1000);
            }
        }
        catch (IOException)
        {
            // Fathom went away.
        }
        finally
        {
            c.Close();
        }
    }

    private static JsonObject Frame(Computer c)
    {
        var hardware = new JsonArray();
        foreach (IHardware hw in c.Hardware)
            AddHardware(hw, hardware);
        return new JsonObject
        {
            ["at_ms"] = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
            ["hardware"] = hardware,
        };
    }

    /// Flattened: sub-hardware (the motherboard's sensor chip, for one) is listed on its own.
    private static void AddHardware(IHardware hw, JsonArray into)
    {
        hw.Update();
        var sensors = new JsonArray();
        foreach (ISensor s in hw.Sensors)
        {
            sensors.Add(new JsonObject
            {
                ["name"] = s.Name,
                ["type"] = s.SensorType.ToString(),
                ["value"] = s.Value is float v && float.IsFinite(v) ? v : null,
                ["max"] = s.Max is float m && float.IsFinite(m) ? m : null,
                ["id"] = s.Identifier.ToString(),
            });
        }
        into.Add(new JsonObject
        {
            ["type"] = hw.HardwareType.ToString(),
            ["name"] = hw.Name,
            ["id"] = hw.Identifier.ToString(),
            ["sensors"] = sensors,
        });
        foreach (IHardware sub in hw.SubHardware)
            AddHardware(sub, into);
    }

    private static JsonObject Snapshot()
    {
        var o = new JsonObject { ["version"] = 1 };
        Try(() => o["smbios_b64"] = Convert.ToBase64String(Smbios()));
        Try(() => o["edid_b64"] = Edids());
        Try(() => o["os"] = Os());
        Try(() => o["cpu"] = Cpu());
        Try(() => o["memory"] = Memory());
        Try(() => o["gpus"] = Gpus());
        Try(() => o["disks"] = Disks());
        Try(() => o["nics"] = Nics());
        Try(() => o["pnp"] = Pnp());
        Try(() => o["batteries"] = Batteries());
        Try(() => o["ac_online"] = AcOnline());
        Try(() => o["pawnio"] = PawnIoStatus());
        Try(() =>
        {
            Computer c = OpenComputer();
            try
            {
                Frame(c); // first read primes loads and clocks
                Thread.Sleep(500);
                o["frame"] = Frame(c);
            }
            finally
            {
                c.Close();
            }
        });
        return o;
    }

    private static void Try(Action a)
    {
        try
        {
            a();
        }
        catch (Exception e)
        {
            Console.Error.WriteLine($"fathom-sensors: {e.Message}");
        }
    }

    // --- SMBIOS and EDID: the raw bytes; Fathom parses them as on the stick ---------------

    [DllImport("kernel32.dll")]
    private static extern uint GetSystemFirmwareTable(uint provider, uint id, byte[]? buffer, uint size);

    private static byte[] Smbios()
    {
        const uint RSMB = 0x52534D42;
        uint size = GetSystemFirmwareTable(RSMB, 0, null, 0);
        var buf = new byte[size];
        GetSystemFirmwareTable(RSMB, 0, buf, size);
        return buf;
    }

    /// EDIDs of connected displays: WmiMonitorID lists the active ones, the
    /// registry holds their EDID.
    private static JsonArray Edids()
    {
        var list = new JsonArray();
        using var q = new ManagementObjectSearcher(@"root\wmi", "SELECT InstanceName FROM WmiMonitorID WHERE Active = TRUE");
        foreach (ManagementBaseObject m in q.Get())
        {
            string inst = (m["InstanceName"] as string ?? "").Trim();
            if (inst.EndsWith("_0")) inst = inst[..^2];
            using RegistryKey? k = Registry.LocalMachine.OpenSubKey($@"SYSTEM\CurrentControlSet\Enum\{inst}\Device Parameters");
            if (k?.GetValue("EDID") is byte[] edid && edid.Length >= 128)
                list.Add(Convert.ToBase64String(edid));
        }
        return list;
    }

    // --- Windows itself ----------------------------------------------------------------

    [DllImport("kernel32.dll")]
    private static extern bool GetFirmwareType(out uint type);

    private static JsonObject Os()
    {
        using RegistryKey? nt = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        string? product = nt?.GetValue("ProductName") as string;
        string? build = nt?.GetValue("CurrentBuild") as string;
        object? ubr = nt?.GetValue("UBR");
        // Windows 11 still reports "Windows 10" in ProductName; the build tells them apart.
        if (product != null && int.TryParse(build, out int b) && b >= 22000)
            product = product.Replace("Windows 10", "Windows 11");
        bool? uefi = GetFirmwareType(out uint ft) ? ft == 2 : null;
        bool? secure = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\SecureBoot\State")
            ?.GetValue("UEFISecureBootEnabled") is int sb ? sb == 1 : null;
        return new JsonObject
        {
            ["product"] = product,
            ["display_version"] = nt?.GetValue("DisplayVersion") as string,
            ["build"] = ubr is int u ? $"{build}.{u}" : build,
            ["hostname"] = Environment.MachineName,
            ["uptime_s"] = Environment.TickCount64 / 1000,
            ["uefi"] = uefi,
            ["secure_boot"] = secure,
        };
    }

    private static IEnumerable<ManagementBaseObject> Wmi(string query, string scope = @"root\cimv2")
    {
        using var q = new ManagementObjectSearcher(scope, query);
        return q.Get().Cast<ManagementBaseObject>().ToList();
    }

    private static JsonObject Cpu()
    {
        var cpus = Wmi("SELECT NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed, L2CacheSize, L3CacheSize FROM Win32_Processor").ToList();
        uint Sum(string f) => (uint)cpus.Sum(c => Convert.ToInt64(c[f] ?? 0));
        return new JsonObject
        {
            ["packages"] = cpus.Count,
            ["cores"] = Sum("NumberOfCores"),
            ["threads"] = Sum("NumberOfLogicalProcessors"),
            ["max_mhz"] = cpus.Count > 0 ? Convert.ToUInt32(cpus[0]["MaxClockSpeed"] ?? 0) : null,
            ["l2_kib"] = cpus.Count > 0 ? Convert.ToUInt32(cpus[0]["L2CacheSize"] ?? 0) : null,
            ["l3_kib"] = cpus.Count > 0 ? Convert.ToUInt32(cpus[0]["L3CacheSize"] ?? 0) : null,
        };
    }

    private static JsonObject Memory()
    {
        ManagementBaseObject? cs = Wmi("SELECT TotalPhysicalMemory FROM Win32_ComputerSystem").FirstOrDefault();
        ManagementBaseObject? os = Wmi("SELECT FreePhysicalMemory FROM Win32_OperatingSystem").FirstOrDefault();
        return new JsonObject
        {
            ["total"] = cs?["TotalPhysicalMemory"] is ulong t ? t : null,
            ["available"] = os?["FreePhysicalMemory"] is ulong f ? f * 1024 : null,
        };
    }

    /// Graphics cards. Win32_VideoController's AdapterRAM stops at 4 GB, so
    /// the memory size comes from the display driver's registry key.
    private static JsonArray Gpus()
    {
        var vram = new Dictionary<string, ulong>(StringComparer.OrdinalIgnoreCase);
        using (RegistryKey? cls = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"))
        {
            foreach (string sub in cls?.GetSubKeyNames() ?? [])
            {
                using RegistryKey? k = cls?.OpenSubKey(sub);
                if (k?.GetValue("DriverDesc") is string desc && k.GetValue("HardwareInformation.qwMemorySize") is long q && q > 0)
                    vram[desc] = (ulong)q;
            }
        }
        var list = new JsonArray();
        foreach (ManagementBaseObject g in Wmi("SELECT Name, AdapterCompatibility, DriverVersion, PNPDeviceID, AdapterRAM FROM Win32_VideoController"))
        {
            string? name = g["Name"] as string;
            ulong? mem = name != null && vram.TryGetValue(name, out ulong v) ? v : g["AdapterRAM"] is uint r && r > 0 ? r : null;
            list.Add(new JsonObject
            {
                ["name"] = name,
                ["vendor"] = g["AdapterCompatibility"] as string,
                ["driver_version"] = g["DriverVersion"] as string,
                ["vram"] = mem,
                ["pnp_id"] = g["PNPDeviceID"] as string,
            });
        }
        return list;
    }

    /// Physical drives with health and wear from Windows' storage stack.
    private static JsonArray Disks()
    {
        const string ns = @"root\Microsoft\Windows\Storage";
        var rel = Wmi("SELECT DeviceId, Temperature, Wear, PowerOnHours, ReadErrorsUncorrected FROM MSFT_StorageReliabilityCounter", ns)
            .ToDictionary(r => r["DeviceId"]?.ToString() ?? "", r => r);
        var style = Wmi("SELECT Number, PartitionStyle FROM MSFT_Disk", ns)
            .ToDictionary(d => d["Number"]?.ToString() ?? "", d => Convert.ToInt32(d["PartitionStyle"] ?? 0));
        var list = new JsonArray();
        foreach (ManagementBaseObject d in Wmi("SELECT DeviceId, FriendlyName, SerialNumber, FirmwareVersion, Size, BusType, MediaType, HealthStatus FROM MSFT_PhysicalDisk", ns))
        {
            string id = d["DeviceId"]?.ToString() ?? "";
            rel.TryGetValue(id, out ManagementBaseObject? r);
            int bus = Convert.ToInt32(d["BusType"] ?? 0);
            list.Add(new JsonObject
            {
                ["number"] = uint.TryParse(id, out uint n) ? n : null,
                ["model"] = (d["FriendlyName"] as string)?.Trim(),
                ["serial"] = (d["SerialNumber"] as string)?.Trim(),
                ["firmware"] = (d["FirmwareVersion"] as string)?.Trim(),
                ["size"] = Convert.ToUInt64(d["Size"] ?? 0UL),
                ["bus_type"] = bus,
                ["media_type"] = Convert.ToInt32(d["MediaType"] ?? 0),
                ["health"] = Convert.ToInt32(d["HealthStatus"] ?? 0),
                ["removable"] = bus is 7 or 12 or 13,
                ["temperature_c"] = r?["Temperature"] is ushort t && t > 0 ? t : null,
                ["wear_percent"] = r?["Wear"] is byte w ? w : null,
                ["power_on_hours"] = r?["PowerOnHours"] is uint h ? h : null,
                ["read_errors_uncorrected"] = r?["ReadErrorsUncorrected"] is ulong e ? e : null,
                ["partition_style"] = style.TryGetValue(id, out int ps) ? ps switch { 1 => "MBR", 2 => "GPT", _ => null } : null,
            });
        }
        return list;
    }

    private static JsonArray Nics()
    {
        var list = new JsonArray();
        foreach (NetworkInterface n in NetworkInterface.GetAllNetworkInterfaces())
        {
            list.Add(new JsonObject
            {
                ["name"] = n.Name,
                ["description"] = n.Description,
                ["mac"] = n.GetPhysicalAddress().ToString(),
                ["speed_mbps"] = n.Speed > 0 ? (uint)Math.Min(n.Speed / 1_000_000, uint.MaxValue) : null,
                ["up"] = n.OperationalStatus == OperationalStatus.Up,
                ["kind"] = n.NetworkInterfaceType.ToString(),
            });
        }
        return list;
    }

    /// Present PCI and USB devices.
    private static JsonArray Pnp()
    {
        var list = new JsonArray();
        foreach (ManagementBaseObject p in Wmi("SELECT DeviceID, Name, Manufacturer, PNPClass, Service FROM Win32_PnPEntity WHERE DeviceID LIKE 'PCI\\\\%' OR DeviceID LIKE 'USB\\\\VID%'"))
        {
            list.Add(new JsonObject
            {
                ["id"] = p["DeviceID"] as string,
                ["name"] = p["Name"] as string,
                ["manufacturer"] = p["Manufacturer"] as string,
                ["class"] = p["PNPClass"] as string,
                ["service"] = p["Service"] as string,
            });
        }
        return list;
    }

    private static JsonArray Batteries()
    {
        var list = new JsonArray();
        var bats = Wmi("SELECT Name, EstimatedChargeRemaining, BatteryStatus FROM Win32_Battery").ToList();
        if (bats.Count == 0) return list;
        ulong? Wmiu(string cls, string field)
        {
            try
            {
                return Wmi($"SELECT {field} FROM {cls}", @"root\wmi").FirstOrDefault()?[field] is uint v && v > 0 ? v : null;
            }
            catch
            {
                return null;
            }
        }
        foreach (ManagementBaseObject b in bats)
        {
            list.Add(new JsonObject
            {
                ["name"] = b["Name"] as string,
                ["charge_percent"] = b["EstimatedChargeRemaining"] is ushort c ? c : null,
                ["status"] = b["BatteryStatus"] is ushort s ? s : null,
                ["design_mwh"] = Wmiu("BatteryStaticData", "DesignedCapacity"),
                ["full_mwh"] = Wmiu("BatteryFullChargedCapacity", "FullChargedCapacity"),
                ["cycle_count"] = Wmiu("BatteryCycleCount", "CycleCount"),
            });
        }
        return list;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct SystemPowerStatus
    {
        public byte ACLineStatus, BatteryFlag, BatteryLifePercent, SystemStatusFlag;
        public int BatteryLifeTime, BatteryFullLifeTime;
    }

    [DllImport("kernel32.dll")]
    private static extern bool GetSystemPowerStatus(out SystemPowerStatus s);

    private static bool? AcOnline() =>
        GetSystemPowerStatus(out SystemPowerStatus s) && s.ACLineStatus != 255 ? s.ACLineStatus == 1 : null;

    // --- PawnIO -----------------------------------------------------------------------

    internal static JsonObject PawnIoStatus()
    {
        string? version = null;
        foreach (RegistryView view in new[] { RegistryView.Registry64, RegistryView.Registry32 })
        {
            using RegistryKey b = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, view);
            version ??= b.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO")?.GetValue("DisplayVersion") as string;
        }
        return new JsonObject
        {
            ["installed"] = version != null,
            ["version"] = version,
            ["loaded"] = PawnIoInstaller.DeviceOpens(),
        };
    }
}

/// One-click PawnIO: the official installer from PawnIO's own release page,
/// accepted only with a valid Authenticode signature, run silently.
internal static class PawnIoInstaller
{
    private const string Url = "https://github.com/namazso/PawnIO.Setup/releases/latest/download/PawnIO_setup.exe";

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateFile(string name, uint access, uint share, IntPtr sec, uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll")]
    private static extern bool CloseHandle(IntPtr h);

    /// True when the driver's device can be opened (installed and running).
    internal static bool DeviceOpens()
    {
        IntPtr h = CreateFile(@"\\?\GLOBALROOT\Device\PawnIO", 0xC0000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero);
        if (h == IntPtr.Zero || h == new IntPtr(-1)) return false;
        CloseHandle(h);
        return true;
    }

    internal static JsonObject Install()
    {
        var result = new JsonObject();
        string path = Path.Combine(Path.GetTempPath(), $"PawnIO_setup_{Guid.NewGuid():N}.exe");
        try
        {
            using (var http = new HttpClient { Timeout = TimeSpan.FromMinutes(2) })
            {
                http.DefaultRequestHeaders.UserAgent.ParseAdd("Fathom");
                byte[] bytes = http.GetByteArrayAsync(Url).GetAwaiter().GetResult();
                File.WriteAllBytes(path, bytes);
            }
            (bool valid, string signer) = Signature(path);
            result["signer"] = signer;
            if (!valid)
            {
                result["ok"] = false;
                result["error"] = "The downloaded PawnIO installer does not carry a valid digital signature, so it was not run.";
                return result;
            }
            // "-install -silent" are the publisher's declared silent switches (winget
            // manifest namazso.PawnIO). "-install" alone opens a window that waits for
            // a click; the person already chose Install in Fathom.
            using Process p = Process.Start(new ProcessStartInfo(path, "-install -silent") { UseShellExecute = false })!;
            if (!p.WaitForExit(TimeSpan.FromMinutes(3)))
            {
                try { p.Kill(true); } catch { /* already gone */ }
                result["ok"] = false;
                result["error"] = "PawnIO's installer did not finish within 3 minutes and was stopped.";
                result["status"] = Program.PawnIoStatus();
                return result;
            }
            result["exit_code"] = p.ExitCode;
            JsonObject status = Program.PawnIoStatus();
            result["status"] = status.DeepClone();
            result["ok"] = (bool?)status["installed"] == true;
            // Installed but the device did not open: Windows needs a restart first.
            result["restart_needed"] = (bool?)status["installed"] == true && (bool?)status["loaded"] != true;
            if ((bool?)result["ok"] != true)
                result["error"] = $"PawnIO's installer finished (code {p.ExitCode}) but PawnIO is not installed.";
        }
        catch (Exception e)
        {
            result["ok"] = false;
            result["error"] = $"Installing PawnIO failed: {e.Message}";
        }
        finally
        {
            try { File.Delete(path); } catch { /* temp file */ }
        }
        return result;
    }

    // WinVerifyTrust with WINTRUST_ACTION_GENERIC_VERIFY_V2: chain, revocation-free, file signature.
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WinTrustFileInfo
    {
        public uint cbStruct;
        public string pcwszFilePath;
        public IntPtr hFile, pgKnownSubject;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WinTrustData
    {
        public uint cbStruct;
        public IntPtr pPolicyCallbackData, pSIPClientData;
        public uint dwUIChoice, fdwRevocationChecks, dwUnionChoice;
        public IntPtr pFile;
        public uint dwStateAction;
        public IntPtr hWVTStateData, pwszURLReference;
        public uint dwProvFlags, dwUIContext;
        public IntPtr pSignatureSettings;
    }

    [DllImport("wintrust.dll", CharSet = CharSet.Unicode)]
    private static extern int WinVerifyTrust(IntPtr hwnd, ref Guid action, ref WinTrustData data);

    private static (bool valid, string signer) Signature(string path)
    {
        string signer = "";
        try
        {
#pragma warning disable SYSLIB0057 // the signer's certificate, from the file's signature
            signer = new X509Certificate2(X509Certificate.CreateFromSignedFile(path)).Subject;
#pragma warning restore SYSLIB0057
        }
        catch
        {
            return (false, "");
        }
        var file = new WinTrustFileInfo { cbStruct = (uint)Marshal.SizeOf<WinTrustFileInfo>(), pcwszFilePath = path };
        IntPtr pFile = Marshal.AllocHGlobal(Marshal.SizeOf<WinTrustFileInfo>());
        try
        {
            Marshal.StructureToPtr(file, pFile, false);
            var data = new WinTrustData
            {
                cbStruct = (uint)Marshal.SizeOf<WinTrustData>(),
                dwUIChoice = 2, // WTD_UI_NONE
                fdwRevocationChecks = 0,
                dwUnionChoice = 1, // WTD_CHOICE_FILE
                pFile = pFile,
            };
            var action = new Guid("00AAC56B-CD44-11d0-8CC2-00C04FC295EE");
            return (WinVerifyTrust(IntPtr.Zero, ref action, ref data) == 0, signer);
        }
        finally
        {
            Marshal.FreeHGlobal(pFile);
        }
    }
}
