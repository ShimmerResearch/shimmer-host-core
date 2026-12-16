using System;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>The serial services a Shimmer3 or Shimmer3R offers over BLE, by their UUIDs (bindings/HOST.md).</summary>
    public static class ShimmerGatt
    {
        /// <summary>Shimmer3R, the IF820's CYSPP: CA102 notifies and takes writes without response.</summary>
        public static readonly Guid Shimmer3RService = new Guid("65333333-a115-11e2-9e9a-0800200ca100");
        public static readonly Guid Shimmer3RData = new Guid("65333333-a115-11e2-9e9a-0800200ca102");
        /// <summary>Shimmer3R's RX flow characteristic, subscribed to as well, best effort.</summary>
        public static readonly Guid Shimmer3RRxFlow = new Guid("65333333-a115-11e2-9e9a-0800200ca103");

        /// <summary>Shimmer3, the RN4678's transparent UART.</summary>
        public static readonly Guid Shimmer3Service = new Guid("49535343-fe7d-4ae5-8fa9-9fafd205e455");
        public static readonly Guid Shimmer3Notify = new Guid("49535343-1e4d-4bd9-ba61-23c647249616");
        public static readonly Guid Shimmer3Write = new Guid("49535343-8841-43f4-a8d4-ecbe34729bb3");
    }
}
