using System;

namespace ShimmerResearch.HostCore.If820
{
    /// <summary>
    /// A Shimmer3R's Bluetooth module update service, by its UUIDs: Infineon's OTA firmware upgrade,
    /// beside the serial service on the same BLE connection (bindings/HOST.md).
    /// </summary>
    public static class If820Gatt
    {
        /// <summary>The update service, and the same for signed images. Neither is advertised.</summary>
        public static readonly Guid UpdateService = new Guid("ae5d1e47-5c13-43a0-8635-82ad38a1381f");
        public static readonly Guid SecureUpdateService = new Guid("c7261110-f425-447a-a1bd-9d7246768bd8");
        public static readonly Guid ControlPoint = new Guid("a3dd50bf-f7a7-4e99-838e-570a086c661b");
        public static readonly Guid Data = new Guid("a2e86c7a-d961-4091-b74f-2409e72efe26");
    }
}
