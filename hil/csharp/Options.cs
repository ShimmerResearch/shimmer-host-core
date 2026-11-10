// The command line: one unit, one transport, and the opt-ins.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace ShimmerHil
{
    public sealed class UsageException : Exception
    {
        public UsageException(string message) : base(message) { }
    }

    public sealed record Options(
        string Transport,
        string Unit,
        bool Write = false,
        bool Long = false,
        double AccelToleranceMs2 = 1.0,
        double SettleS = Options.DefaultSettleS,
        string? Out = null,
        string Bench = "unnamed",
        IReadOnlyList<string>? Items = null)
    {
        /// <summary>Between two links, a unit's rest: the Python HIL's SETTLE_S.</summary>
        public const double DefaultSettleS = 8.0;

        public const string Usage =
            "usage: dotnet run --project hil/csharp -- --transport ble|classic --unit <name, MAC or port>\n" +
            "         [--write] [--long] [--items a,b] [--accel-tolerance m/s^2] [--settle s]\n" +
            "         [--bench name] [--out dir]";

        /// <summary>The unit's Bluetooth MAC, 12 upper-case hex digits, if <see cref="Unit"/> is one ("E8:CB:ED:5A:2F:31" or "E8CBED5A2F31").</summary>
        public string? UnitMac => Mac(Unit);

        public static string? Mac(string text)
        {
            var hex = text.Replace(":", "").Replace("-", "").ToUpperInvariant();
            return Regex.IsMatch(hex, "^[0-9A-F]{12}$") ? hex : null;
        }

        /// <summary>A MAC as WinRT takes it: "E8:CB:ED:5A:2F:31".</summary>
        public static string Colons(string mac) => string.Join(":", Enumerable.Range(0, 6).Select(i => mac.Substring(2 * i, 2)));

        public static Options Parse(IReadOnlyList<string> args)
        {
            string? transport = null, unit = null, output = null, bench = null;
            bool write = false, longRun = false;
            double accel = 1.0, settle = DefaultSettleS;
            List<string>? items = null;
            for (var i = 0; i < args.Count; i++)
            {
                string Value()
                {
                    if (i + 1 >= args.Count || args[i + 1].StartsWith("--", StringComparison.Ordinal))
                        throw new UsageException($"{args[i]} needs a value");
                    return args[++i];
                }

                double Number()
                {
                    var name = args[i];
                    var text = Value();
                    if (!double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var v) || v < 0 || double.IsInfinity(v))
                        throw new UsageException($"{name}: {text} is not a number of 0 or more");
                    return v;
                }

                switch (args[i])
                {
                    case "--transport":
                        transport = Value();
                        if (transport is not ("ble" or "classic")) throw new UsageException($"--transport: {transport} is not ble or classic");
                        break;
                    case "--unit": unit = Value(); break;
                    case "--write": write = true; break;
                    case "--long": longRun = true; break;
                    case "--accel-tolerance": accel = Number(); break;
                    case "--settle": settle = Number(); break;
                    case "--out": output = Value(); break;
                    case "--bench": bench = Value(); break;
                    case "--items":
                        items = Value().Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).ToList();
                        var unknown = items.Where(id => !Item.Ids.Contains(id)).ToList();
                        if (unknown.Count > 0) throw new UsageException($"--items: no item {string.Join(", ", unknown)}");
                        break;
                    default:
                        throw new UsageException($"unknown argument {args[i]}");
                }
            }
            if (transport == null) throw new UsageException("--transport is required");
            if (string.IsNullOrWhiteSpace(unit)) throw new UsageException("--unit is required");
            return new Options(transport, unit, write, longRun, accel, settle, output, bench ?? "unnamed", items);
        }
    }
}
