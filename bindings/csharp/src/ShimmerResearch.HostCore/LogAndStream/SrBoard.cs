using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// A board a host offers when it programs a sensor's SR number, its identity (C ABI 24):
    /// <see cref="LogAndStreamProtocol.WriteExpansionBoard"/> and
    /// <see cref="DockProtocol.WriteExpansionBoard"/> program one.
    /// </summary>
    /// <param name="Id">The SR number, e.g. 47.</param>
    /// <param name="Name">"ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware).</param>
    /// <param name="Label">"ECG/EMG/Resp (SR47)", as Consensys lists the boards.</param>
    public sealed record SrBoard(int Id, string Name, string Label)
    {
        /// <summary>
        /// The boards to offer for a device of <paramref name="hardwareVersion"/>, in SR order: for
        /// a Shimmer3R (10) its five fourth-generation boards (SR31, SR38, SR47, SR48, SR49); for
        /// any other value, a Shimmer3 or a hardware not known, the Shimmer3's sensor boards, never
        /// a dock or the Span.
        /// </summary>
        public static IReadOnlyList<SrBoard> ListFor(uint hardwareVersion)
        {
            Library.EnsureLoaded();
            var count = Native.shimmer_host_core_logandstream_sr_board_count(hardwareVersion);
            var boards = new List<SrBoard>((int)count);
            for (uint i = 0; i < count; i++)
                boards.Add(new SrBoard(Native.shimmer_host_core_logandstream_sr_board_id(hardwareVersion, i),
                    Utf8.Read(Native.shimmer_host_core_logandstream_sr_board_name(hardwareVersion, i)) ?? "",
                    Utf8.Read(Native.shimmer_host_core_logandstream_sr_board_label(hardwareVersion, i)) ?? ""));
            return boards;
        }

        /// <inheritdoc/>
        public override string ToString() => Label;
    }
}
