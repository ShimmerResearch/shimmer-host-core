// Finding the unit the command line names. Over BLE, a MAC is connected to directly, and a name is
// looked for in a scan, the first Shimmer whose name starts with it (bindings/HOST.md). Over Classic,
// a port is taken as it is; a MAC or a name is looked up among the ports Windows made for paired
// devices, as the Python HIL finds them: by the MAC in the port's device instance, never by COM
// number.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Microsoft.Win32;
using ShimmerResearch.LogAndStream;
using ShimmerResearch.LogAndStream.Ble;

namespace ShimmerHil
{
    /// <summary>A link to make, for each of the run's links: the same unit every time.</summary>
    public sealed record Target(string Transport, string Address, string Name)
    {
        public ILink CreateLink(IBleCentral? ble, Action<string> log) => Transport == "ble"
            ? new BleLink(ble ?? throw new InvalidOperationException("no BLE central"), Address, Name, log: log)
            : new SerialLink(Address, Name);
    }

    /// <summary>A serial port Windows made for a paired Bluetooth device.</summary>
    public sealed record PairedPort(string Port, string Mac, string Name);

    public static class Targets
    {
        /// <summary>How long a scan for a unit named over BLE runs.</summary>
        public static readonly TimeSpan ScanTime = TimeSpan.FromSeconds(8);

        public static async Task<Target> FindAsync(Options options, IBleCentral? ble, Action<string> say)
        {
            if (options.Transport == "ble")
            {
                if (options.UnitMac is { } mac) return new Target("ble", Options.Colons(mac), options.Unit);
                if (ble is not WinRtBle winRt) throw new InvalidOperationException("no BLE central to scan with");
                say($"scanning {ScanTime.TotalSeconds:0} s for {options.Unit}");
                var found = await winRt.ScanAsync(ScanTime).ConfigureAwait(false);
                var device = PickBle(found, options.Unit)
                    ?? throw new InvalidOperationException(
                        $"no Shimmer advertising as {options.Unit}* (found: {(found.Count == 0 ? "none" : string.Join(", ", found.Select(d => d.Name)))})");
                return new Target("ble", device.Address, device.Name);
            }
            var paired = OperatingSystem.IsWindows() ? PairedPorts() : new List<PairedPort>();
            var port = PickClassic(paired, options.Unit);
            return new Target("classic", port.Port, port.Name.Length > 0 ? port.Name : options.Unit);
        }

        /// <summary>The first device (the scan lists the strongest first) whose name starts with <paramref name="unit"/>.</summary>
        public static BleDevice? PickBle(IEnumerable<BleDevice> found, string unit) =>
            found.FirstOrDefault(d => d.Name.StartsWith(unit, StringComparison.OrdinalIgnoreCase));

        /// <summary>
        /// The Classic port for <paramref name="unit"/>: a port name (COM7, /dev/...) as it is; else the one
        /// paired port with that MAC, or whose paired name starts with it.
        /// </summary>
        /// <exception cref="InvalidOperationException">None matches, or more than one does.</exception>
        public static PairedPort PickClassic(IReadOnlyList<PairedPort> paired, string unit)
        {
            if (Regex.IsMatch(unit, @"^COM\d+$", RegexOptions.IgnoreCase) || unit.StartsWith("/dev/", StringComparison.Ordinal))
                return paired.FirstOrDefault(p => string.Equals(p.Port, unit, StringComparison.OrdinalIgnoreCase)) ?? new PairedPort(unit, "", "");
            var mac = Options.Mac(unit);
            var matches = mac != null
                ? paired.Where(p => p.Mac == mac).ToList()
                : paired.Where(p => p.Name.StartsWith(unit, StringComparison.OrdinalIgnoreCase)).ToList();
            if (matches.Count == 1) return matches[0];
            var listed = paired.Count == 0 ? "none" : string.Join(", ", paired.Select(p => $"{p.Port} {p.Mac} {p.Name}".TrimEnd()));
            if (matches.Count == 0)
                throw new InvalidOperationException($"no paired Bluetooth serial port for {unit}: pair the unit in Windows (paired ports: {listed})");
            throw new InvalidOperationException($"{unit} names more than one paired port ({string.Join(", ", matches.Select(p => p.Port))}): give its MAC or port");
        }

        /// <summary>The MAC in a Bluetooth port's device instance (BTHENUM\{...}\7&amp;...&amp;0&amp;E8CBED5A2F31_C00000000); null for a port for incoming connections, or another device's.</summary>
        public static string? MacOfInstance(string instance)
        {
            var match = Regex.Match(instance.ToUpperInvariant(), "&([0-9A-F]{12})_[0-9A-F]+$");
            return match.Success && match.Groups[1].Value != "000000000000" ? match.Groups[1].Value : null;
        }

        /// <summary>A name as Windows keeps a paired device's: bytes, up to a NUL.</summary>
        public static string PairedName(byte[]? value)
        {
            if (value == null) return "";
            var end = Array.IndexOf(value, (byte)0);
            return Encoding.UTF8.GetString(value, 0, end < 0 ? value.Length : end);
        }

        /// <summary>The serial ports Windows made for paired Bluetooth devices, read from the registry (read only).</summary>
        [System.Runtime.Versioning.SupportedOSPlatform("windows")]
        public static List<PairedPort> PairedPorts()
        {
            var ports = new List<PairedPort>();
            using var bthenum = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Enum\BTHENUM");
            if (bthenum == null) return ports;
            foreach (var service in bthenum.GetSubKeyNames())
            {
                using var serviceKey = bthenum.OpenSubKey(service);
                if (serviceKey == null) continue;
                foreach (var instance in serviceKey.GetSubKeyNames())
                {
                    var mac = MacOfInstance(instance);
                    if (mac == null) continue;
                    using var parameters = serviceKey.OpenSubKey(instance + @"\Device Parameters");
                    if (parameters?.GetValue("PortName") is not string port) continue;
                    using var device = Registry.LocalMachine.OpenSubKey(
                        $@"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices\{mac.ToLowerInvariant()}");
                    ports.Add(new PairedPort(port, mac, PairedName(device?.GetValue("Name") as byte[])));
                }
            }
            return ports.OrderBy(p => p.Name, StringComparer.Ordinal).ToList();
        }
    }
}
