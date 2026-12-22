using System;
using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.If820
{
    /// <summary>The OTA service a module update found: plain, or the one for signed images.</summary>
    public enum If820Service
    {
        Plain = 0,
        Secure = 1,
    }

    /// <summary>How a module update ended. One not complete is a result, not a failure: its message says why.</summary>
    /// <param name="Complete">The module took the image (a good VERIFY) and is restarting on it.</param>
    /// <param name="Cancelled">The host stopped it before VERIFY; the module keeps its firmware.</param>
    /// <param name="Transient">Running it again could work: the link's or the stack's trouble, not the module's refusal.</param>
    /// <param name="Status">The module's status byte, when it refused.</param>
    /// <param name="Chunk">The write size it ended at.</param>
    /// <param name="Service">The service the link found; null if none was.</param>
    public sealed record ModuleUpdateResult(bool Complete, bool Cancelled, bool Transient, int? Status, string Message,
        long Bytes, long Crc32, int Chunk, If820Service? Service, long DurationMs);

    /// <summary>What a module update step asks the link to do.</summary>
    public enum UpdateStepKind
    {
        /// <summary>Find the OTA service and its two characteristics, and subscribe to the control point; then Opened or OpenFailed.</summary>
        Open = Abi.If820StepOpen,
        /// <summary>Connect to the same device again, then as Open.</summary>
        Reconnect = Abi.If820StepReconnect,
        /// <summary>Drop the link.</summary>
        Drop = Abi.If820StepDrop,
        /// <summary>Write with response (to the data characteristic, or the control point); then Written.</summary>
        Write = Abi.If820StepWrite,
        /// <summary>For showing: bytes sent of total.</summary>
        Progress = Abi.If820StepProgress,
        /// <summary>For showing: what it is doing.</summary>
        Status = Abi.If820StepStatus,
        /// <summary>The end: see <see cref="UpdateStep.Result"/>.</summary>
        Finished = Abi.If820StepFinished,
    }

    /// <summary>One step of a module update, for the link to take in order. <see cref="Kind"/> says which properties it has.</summary>
    public sealed record UpdateStep(UpdateStepKind Kind)
    {
        /// <summary>Open's and Reconnect's attempt.</summary>
        public int Attempt { get; init; }
        /// <summary>Write's id, to pass back to <see cref="If820Update.Written"/>.</summary>
        public int Id { get; init; }
        /// <summary>Write's characteristic: the data characteristic if true, else the control point.</summary>
        public bool ToData { get; init; }
        /// <summary>Write's bytes.</summary>
        public byte[] Data { get; init; } = Array.Empty<byte>();
        public long Sent { get; init; }
        public long Total { get; init; }
        /// <summary>Status's text.</summary>
        public string Text { get; init; } = "";
        /// <summary>Finished's result.</summary>
        public ModuleUpdateResult? Result { get; init; }
    }

    /// <summary>
    /// Why a device's module may not be updated, as
    /// <see cref="LogAndStream.LogAndStreamProtocol.If820UnsupportedReason"/> gives it (C ABI 47,
    /// SHIMMER_IF820_REASON_). A firmware update mends <see cref="NotLogAndStream"/> and
    /// <see cref="FirmwareTooOld"/>; the update was never for a device that is <see cref="NotShimmer3R"/>.
    /// </summary>
    public enum Unsupported
    {
        /// <summary>The module may be updated.</summary>
        None = 0,
        /// <summary>The device's hardware and firmware versions are not known (before the handshake).</summary>
        Unknown = 1,
        /// <summary>Not a Shimmer3R.</summary>
        NotShimmer3R = 2,
        /// <summary>A Shimmer3R on firmware other than LogAndStream.</summary>
        NotLogAndStream = 3,
        /// <summary>A Shimmer3R on LogAndStream before v1.01.022.</summary>
        FirmwareTooOld = 4,
        /// <summary>
        /// An image that is a test build, and a Shimmer3R on LogAndStream before v1.01.027, which does
        /// not name the build its module runs (C ABI 48).
        /// </summary>
        BuildNotReported = 5,
    }

    /// <summary>
    /// One update of a Shimmer3R's Bluetooth module (an IF820) with an image, as the library runs it
    /// through Infineon's OTA firmware upgrade service (bindings/HOST.md names its characteristics).
    /// </summary>
    /// <remarks>
    /// Fed what the link's update channel reports, it returns the steps the link is to take, in order.
    /// No I/O and no timers of its own: the host calls <see cref="Tick"/> at <see cref="NextDeadline"/>.
    /// <see cref="LogAndStream.LogAndStreamProtocol.If820Unsupported"/> says whether a device's module may be
    /// updated. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class If820Update : IDisposable
    {
        private readonly If820UpdateHandle _u;

        /// <param name="image">The module's image. An empty one makes an update whose Start finishes it, saying so.</param>
        /// <param name="firstChunk">The first write's size (512 if 0; 20 at the least).</param>
        public If820Update(byte[] image, int firstChunk = 0)
        {
            if (firstChunk < 0)
                throw new ArgumentOutOfRangeException(nameof(firstChunk), $"a chunk size of {firstChunk} bytes is not a whole positive number");
            Library.EnsureLoaded();
            _u = Native.shimmer_host_core_if820_update_new(image, (uint)image.Length, (uint)firstChunk);
            if (_u.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a module update");
        }

        /// <summary>Whether an image of version <paramref name="latest"/> is an update for the module whose banner this is: only for an older IF820.</summary>
        public static bool UpdateAvailable(string banner, string latest)
        {
            Library.EnsureLoaded();
            return Native.shimmer_host_core_if820_update_available(Utf8.Z(banner), Utf8.Z(latest)) == 1;
        }

        /// <summary>
        /// Whether an image is an update for the module whose banner this is (C ABI 48). The image is
        /// EZ-Serial <paramref name="version"/>; <paramref name="build"/> is its test build's name, null
        /// for a public release; <paramref name="replaces"/> are the builds of its own version it
        /// replaces, "release" for the public one. An older version is always offered it and a newer one
        /// never. The same version is offered it only when the build the module runs is listed and is
        /// not the image's own: Infineon's test builds all report the same version, and their names
        /// can't be put in order.
        /// </summary>
        public static bool UpdateOffered(string banner, string version, string? build = null, params string[] replaces)
        {
            if (banner == null) throw new ArgumentNullException(nameof(banner));
            if (version == null) throw new ArgumentNullException(nameof(version));
            Library.EnsureLoaded();
            return Native.shimmer_host_core_if820_update_offered(
                Utf8.Z(banner), Utf8.Z(version), build == null ? null : Utf8.Z(build), Utf8.Z(string.Join(",", replaces ?? Array.Empty<string>()))) == 1;
        }

        /// <summary>
        /// Whether the module whose banner this is now runs the image of <paramref name="version"/> and
        /// <paramref name="build"/> (null for a public release) (C ABI 48): what a host checks once an
        /// update has run. A newer version counts; the same version only with the same build.
        /// </summary>
        public static bool UpdateInstalled(string banner, string version, string? build = null)
        {
            if (banner == null) throw new ArgumentNullException(nameof(banner));
            if (version == null) throw new ArgumentNullException(nameof(version));
            Library.EnsureLoaded();
            return Native.shimmer_host_core_if820_update_installed(Utf8.Z(banner), Utf8.Z(version), build == null ? null : Utf8.Z(build)) == 1;
        }

        /// <summary>
        /// The CRC-32 (IEEE) of <paramref name="data"/>: the one the update's VERIFY carries (C ABI 47).
        /// A host checks a downloaded image against the CRC its source gives before it sends it.
        /// </summary>
        public static uint Crc32(byte[] data)
        {
            if (data == null) throw new ArgumentNullException(nameof(data));
            Library.EnsureLoaded();
            return Native.shimmer_host_core_if820_crc32(data, (uint)data.Length);
        }

        /// <summary>Opens the service.</summary>
        public IReadOnlyList<UpdateStep> Start(long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_start(Handle, (ulong)monotonicMs));

        /// <summary>The channel is open for this attempt, on this service.</summary>
        public IReadOnlyList<UpdateStep> Opened(int attempt, If820Service service, long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_opened(Handle, (uint)attempt, service == If820Service.Secure ? 1u : 0u, (ulong)monotonicMs));

        /// <summary>This attempt could not open the channel: <paramref name="transient"/> for the link's trouble, not for a device with no update service.</summary>
        public IReadOnlyList<UpdateStep> OpenFailed(int attempt, string why, bool transient, long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_open_failed(Handle, (uint)attempt, Utf8.Z(why), transient ? 1u : 0u, (ulong)monotonicMs));

        /// <summary>The write <paramref name="id"/> ended: taken, or failed.</summary>
        public IReadOnlyList<UpdateStep> Written(int id, bool ok, long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_written(Handle, (uint)id, ok ? 1u : 0u, (ulong)monotonicMs));

        /// <summary>A status byte the control point notified.</summary>
        public IReadOnlyList<UpdateStep> Status(int status, long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_status(Handle, (uint)status, (ulong)monotonicMs));

        /// <summary>The link went, not at the update's asking.</summary>
        public IReadOnlyList<UpdateStep> LinkLost(long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_link_lost(Handle, (ulong)monotonicMs));

        /// <summary>Stops it before VERIFY (ABORT; the module keeps its firmware); after VERIFY it runs to its end.</summary>
        public IReadOnlyList<UpdateStep> Cancel(long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_cancel(Handle, (ulong)monotonicMs));

        /// <summary>The deadline has come.</summary>
        public IReadOnlyList<UpdateStep> Tick(long monotonicMs) =>
            Steps(Native.shimmer_host_core_if820_update_tick(Handle, (ulong)monotonicMs));

        /// <summary>When to <see cref="Tick"/>, on the monotonic clock; null for no deadline.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_host_core_if820_update_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        public void Dispose() => _u.Dispose();

        private If820UpdateHandle Handle
        {
            get
            {
                if (_u.IsClosed) throw new ObjectDisposedException(nameof(If820Update));
                return _u;
            }
        }

        private unsafe IReadOnlyList<UpdateStep> Steps(int code)
        {
            Library.Check(code, "If820Update");
            var u = _u;
            var steps = new List<UpdateStep>();
            while (true)
            {
                var kind = Native.shimmer_host_core_if820_update_next_step(u);
                if (kind == Abi.If820StepNone) return steps;
                var vp = Native.shimmer_host_core_if820_update_step_values(u, out var count);
                var v = Utf8.Doubles(vp, count);
                var text = Utf8.Read(Native.shimmer_host_core_if820_update_step_text(u)) ?? "";
                switch (kind)
                {
                    case Abi.If820StepOpen:
                    case Abi.If820StepReconnect:
                        steps.Add(new UpdateStep((UpdateStepKind)kind) { Attempt = (int)v[0] });
                        break;
                    case Abi.If820StepDrop:
                        steps.Add(new UpdateStep(UpdateStepKind.Drop));
                        break;
                    case Abi.If820StepWrite:
                    {
                        var bp = Native.shimmer_host_core_if820_update_step_bytes(u, out var len);
                        steps.Add(new UpdateStep(UpdateStepKind.Write) { Id = (int)v[0], ToData = v[1] == 1, Data = Utf8.Bytes(bp, len) });
                        break;
                    }
                    case Abi.If820StepProgress:
                        steps.Add(new UpdateStep(UpdateStepKind.Progress) { Sent = (long)v[0], Total = (long)v[1] });
                        break;
                    case Abi.If820StepStatus:
                        steps.Add(new UpdateStep(UpdateStepKind.Status) { Text = text });
                        break;
                    case Abi.If820StepFinished:
                        steps.Add(new UpdateStep(UpdateStepKind.Finished)
                        {
                            Result = new ModuleUpdateResult(
                                v[0] == 1, v[1] == 1, v[2] == 1, v[3] < 0 ? (int?)null : (int)v[3], text,
                                (long)v[4], (long)v[5], (int)v[6], v[7] < 0 ? (If820Service?)null : (If820Service)(int)v[7], (long)v[8]),
                        });
                        break;
                    default:
                        throw new ShimmerLibraryException($"unknown update step {kind} from the shimmer-host-core library");
                }
            }
        }
    }

    /// <summary>What <see cref="LogAndStream.ShimmerSession.UpdateModuleAsync"/> reports as it goes.</summary>
    public sealed class ModuleUpdateOptions
    {
        /// <summary>The first write's size (512 if 0; 20 at the least).</summary>
        public int FirstChunk { get; set; }

        /// <summary>Bytes of the image the module has taken, of the whole.</summary>
        public Action<long, long>? OnProgress { get; set; }

        /// <summary>What the update is doing, to show.</summary>
        public Action<string>? OnStatus { get; set; }
    }
}
