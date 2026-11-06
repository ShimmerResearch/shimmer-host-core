// How a BLE device is known as a Shimmer, and matched to a name asked for (bindings/HOST.md, finding a
// Shimmer over BLE). A device has two names: the local name in its advertisement, and its device name,
// which a platform reads and caches. A Shimmer3 advertises its stock BLE name, S3BLE-XXXX, while its
// device name is its Classic one, Shimmer3-XXXX. WinRT's advertisement watcher gives the first alone.
using System;
using System.Collections.Generic;
using System.Linq;

namespace ShimmerResearch.LogAndStream.Ble
{
    /// <summary>The rule every binding applies to what a scan sees.</summary>
    public static class ShimmerNames
    {
        /// <summary>The prefixes a Shimmer's names start with: Shimmer3-XXXX, Shimmer3R-XXXX-BLE, and a Shimmer3's stock BLE name, S3BLE-XXXX.</summary>
        public static readonly IReadOnlyList<string> Prefixes = new[] { "Shimmer", "S3BLE" };

        /// <summary>
        /// Whether a device is a Shimmer: either of its names starts with one of <see cref="Prefixes"/>,
        /// or it advertises the Shimmer3R's serial service (which a renamed Shimmer3R still does).
        /// </summary>
        public static bool IsShimmer(string? advertised, string? device, IEnumerable<Guid>? services = null)
        {
            if (services != null && services.Contains(GattProfile.Shimmer3R.Service)) return true;
            return Starts(advertised) || Starts(device);
        }

        /// <summary>Whether a device answers to <paramref name="name"/>: its advertised name or its device name starts with it.</summary>
        public static bool Matches(string name, string? advertised, string? device) =>
            (advertised?.StartsWith(name, StringComparison.Ordinal) ?? false) || (device?.StartsWith(name, StringComparison.Ordinal) ?? false);

        /// <summary>The name a scan lists a device under: its device name where the platform reports one, else its advertised name.</summary>
        public static string? Shown(string? advertised, string? device) =>
            !string.IsNullOrEmpty(device) ? device : !string.IsNullOrEmpty(advertised) ? advertised : null;

        private static bool Starts(string? name) =>
            !string.IsNullOrEmpty(name) && Prefixes.Any(p => name!.StartsWith(p, StringComparison.Ordinal));
    }
}
