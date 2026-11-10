using System;
using System.Collections.Generic;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>Where a Verisense firmware update's write goes.</summary>
    public enum VerisenseDfuChannel
    {
        /// <summary>The bootloader's USB port.</summary>
        Serial = Abi.VerisenseDfuChannelSerial,
        /// <summary>The bootloader's control point, with response.</summary>
        ControlPoint = Abi.VerisenseDfuChannelControlPoint,
        /// <summary>The bootloader's packet characteristic, without response.</summary>
        Packet = Abi.VerisenseDfuChannelPacket,
        /// <summary>The application's buttonless DFU characteristic, with response.</summary>
        Buttonless = Abi.VerisenseDfuChannelButtonless,
    }

    /// <summary>What a Verisense firmware update step is.</summary>
    public enum VerisenseDfuStepKind
    {
        /// <summary>Make this write, then report it with <see cref="VerisenseDfu.Written"/>. One at a time.</summary>
        Write = Abi.VerisenseDfuStepWrite,
        /// <summary>For showing: bytes of the init packet or the image written of total.</summary>
        Progress = Abi.VerisenseDfuStepProgress,
        /// <summary>For the person watching: what it is doing.</summary>
        Status = Abi.VerisenseDfuStepStatus,
        /// <summary>Protocol detail, not for the person watching: an object sent again, a frame ignored.</summary>
        Log = Abi.VerisenseDfuStepLog,
        /// <summary>The end: see <see cref="VerisenseDfuStep.Result"/>.</summary>
        Finished = Abi.VerisenseDfuStepFinished,
    }

    /// <summary>How a Verisense update attempt (or buttonless entry) ended.</summary>
    /// <param name="Complete">The bootloader executed the image's last object, or the unit is rebooting into its bootloader.</param>
    /// <param name="Cancelled">The host stopped it.</param>
    /// <param name="Transient">Worth another attempt: the link's trouble, not the bootloader's refusal or a package it cannot take.</param>
    /// <param name="Result">The bootloader's result code, when it refused a request.</param>
    /// <param name="ExtendedError">Its extended error, when the result was 0x0B.</param>
    /// <param name="FirmwareBytes">The image's bytes the bootloader has executed.</param>
    public sealed record VerisenseDfuResult(bool Complete, bool Cancelled, bool Transient, int? Result, int? ExtendedError,
        long FirmwareBytes, string Message);

    /// <summary>One step of a Verisense firmware update, for the link to take in order. <see cref="Kind"/> says which properties it has.</summary>
    public sealed record VerisenseDfuStep(VerisenseDfuStepKind Kind)
    {
        /// <summary>Write's id, to pass back to <see cref="VerisenseDfu.Written"/>.</summary>
        public int Id { get; init; }
        public VerisenseDfuChannel Channel { get; init; }
        /// <summary>Write's bytes.</summary>
        public byte[] Data { get; init; } = Array.Empty<byte>();
        /// <summary>Progress's object: the init packet if true, else the image.</summary>
        public bool InitPacket { get; init; }
        public long Sent { get; init; }
        public long Total { get; init; }
        /// <summary>Status's or Log's text.</summary>
        public string Text { get; init; } = "";
        public VerisenseDfuResult? Result { get; init; }
    }

    /// <summary>
    /// One attempt at a Verisense's firmware update (Nordic's Secure DFU, as its bootloader answers it
    /// over USB or BLE), or the buttonless entry into its bootloader over BLE, as the library runs it.
    /// </summary>
    /// <remarks>
    /// Only an application-only package is sent: one with a SoftDevice or a bootloader in it finishes
    /// at its start. Fed what the link reports, it returns the steps the link is to take. No I/O and no
    /// timers of its own: the host calls <see cref="Tick"/> at <see cref="NextDeadline"/>. The way in
    /// over USB is WRITE_DFU_MODE (<see cref="WriteDfuModeRequest"/>) on the application's port, whose
    /// answer <see cref="UsbDfuRefused"/> reads. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class VerisenseDfu : IDisposable
    {
        /// <summary>SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE: the request that reboots a unit into its bootloader over USB, or turns its DFU service on over BLE.</summary>
        public const int WriteDfuModeRequest = Abi.VerisenseRequestWriteDfuMode;

        /// <summary>The gap a BLE host leaves between an object's packet writes by default.</summary>
        public const int DefaultBlePacketGapMs = Abi.VerisenseDfuBlePacketGapMs;

        private readonly VerisenseDfuHandle _d;

        private VerisenseDfu(VerisenseDfuHandle d) { _d = d; }

        /// <summary>An attempt over the v3 bootloader's USB port.</summary>
        /// <param name="pingId">The PING's id, a byte.</param>
        /// <param name="objectAttempts">How often an object is sent before its CRC's failing ends the attempt; 0 for the library's.</param>
        /// <param name="requestTimeoutMs">How long a request may go unanswered; 0 for the library's.</param>
        public static VerisenseDfu Serial(byte[] init, byte[] image, int pingId, int objectAttempts = 0, int requestTimeoutMs = 0) =>
            Secure(Abi.VerisenseDfuSerial, 0, 0, init, image, pingId, objectAttempts, requestTimeoutMs);

        /// <summary>An attempt over the bootloader's BLE service, <paramref name="writeSize"/> bytes a packet write (the ATT MTU less 3).</summary>
        public static VerisenseDfu Ble(byte[] init, byte[] image, int writeSize, int packetGapMs = DefaultBlePacketGapMs,
            int pingId = 0, int objectAttempts = 0, int requestTimeoutMs = 0) =>
            Secure(Abi.VerisenseDfuBle, writeSize, packetGapMs, init, image, pingId, objectAttempts, requestTimeoutMs);

        /// <summary>The buttonless entry into the bootloader, once the buttonless characteristic is found and its indications are on.</summary>
        public static VerisenseDfu Buttonless()
        {
            Library.EnsureLoaded();
            var d = Native.shimmer_logandstream_verisense_dfu_new_buttonless();
            if (d.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a buttonless entry");
            return new VerisenseDfu(d);
        }

        private static VerisenseDfu Secure(int transport, int writeSize, int packetGapMs, byte[] init, byte[] image, int pingId,
            int objectAttempts, int requestTimeoutMs)
        {
            if (init == null) throw new ArgumentNullException(nameof(init));
            if (image == null) throw new ArgumentNullException(nameof(image));
            if (pingId < 0 || pingId > 255) throw new ArgumentOutOfRangeException(nameof(pingId), "a PING's id is a byte");
            if (writeSize < 0 || packetGapMs < 0 || objectAttempts < 0 || requestTimeoutMs < 0)
                throw new ArgumentOutOfRangeException(nameof(writeSize), "a size, gap, count or timeout is not negative");
            Library.EnsureLoaded();
            var d = Native.shimmer_logandstream_verisense_dfu_new(transport, (uint)writeSize, (uint)packetGapMs, init, (uint)init.Length,
                image, (uint)image.Length, (uint)pingId, (uint)objectAttempts, (uint)requestTimeoutMs);
            if (d.IsInvalid) throw new ShimmerLibraryException("the shimmer-logandstream library made no firmware update of these arguments");
            return new VerisenseDfu(d);
        }

        /// <summary>Whether this reply to WRITE_DFU_MODE over USB (its header) means the unit cannot take its update there: a NACK of DFU_MODE, from a unit on bootloader v2. Its update goes over BLE.</summary>
        public static bool UsbDfuRefused(int header)
        {
            Library.EnsureLoaded();
            var code = Native.shimmer_logandstream_verisense_usb_dfu_refused(header);
            Library.Check(code, "VerisenseDfu");
            return code == 1;
        }

        /// <summary>The link is open: the attempt starts.</summary>
        public IReadOnlyList<VerisenseDfuStep> Start(long monotonicMs) => Steps(Native.shimmer_logandstream_verisense_dfu_start(Handle, (ulong)monotonicMs));

        /// <summary>Bytes from the link: over USB the port's, in any pieces; over BLE one notification or indication.</summary>
        public IReadOnlyList<VerisenseDfuStep> Received(byte[] data, long monotonicMs) =>
            Steps(Native.shimmer_logandstream_verisense_dfu_received(Handle, data, (uint)data.Length, (ulong)monotonicMs));

        /// <summary>The write <paramref name="id"/> was made, or failed.</summary>
        public IReadOnlyList<VerisenseDfuStep> Written(int id, bool ok, long monotonicMs) =>
            Steps(Native.shimmer_logandstream_verisense_dfu_written(Handle, (uint)id, ok ? 1u : 0u, (ulong)monotonicMs));

        /// <summary>The link went, not at the update's asking.</summary>
        public IReadOnlyList<VerisenseDfuStep> LinkLost(long monotonicMs) => Steps(Native.shimmer_logandstream_verisense_dfu_link_lost(Handle, (ulong)monotonicMs));

        /// <summary>Stops the attempt; the bootloader keeps what it has executed. Nothing for a buttonless entry.</summary>
        public IReadOnlyList<VerisenseDfuStep> Cancel(long monotonicMs) => Steps(Native.shimmer_logandstream_verisense_dfu_cancel(Handle, (ulong)monotonicMs));

        /// <summary>The deadline has come.</summary>
        public IReadOnlyList<VerisenseDfuStep> Tick(long monotonicMs) => Steps(Native.shimmer_logandstream_verisense_dfu_tick(Handle, (ulong)monotonicMs));

        /// <summary>When to <see cref="Tick"/>, on the monotonic clock; null for no deadline.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_logandstream_verisense_dfu_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The most bytes in one write of an object's data; 0 over USB before the bootloader's MTU, and for a buttonless entry.</summary>
        public int WriteSize => (int)Native.shimmer_logandstream_verisense_dfu_write_size(Handle);

        public void Dispose() => _d.Dispose();

        private VerisenseDfuHandle Handle
        {
            get
            {
                if (_d.IsClosed) throw new ObjectDisposedException(nameof(VerisenseDfu));
                return _d;
            }
        }

        private unsafe IReadOnlyList<VerisenseDfuStep> Steps(int code)
        {
            Library.Check(code, "VerisenseDfu");
            var d = _d;
            var steps = new List<VerisenseDfuStep>();
            while (true)
            {
                var kind = Native.shimmer_logandstream_verisense_dfu_next_step(d);
                if (kind == Abi.VerisenseDfuStepNone) return steps;
                var v = Utf8.Doubles(Native.shimmer_logandstream_verisense_dfu_step_values(d, out var count), count);
                var text = Utf8.Read(Native.shimmer_logandstream_verisense_dfu_step_text(d)) ?? "";
                switch (kind)
                {
                    case Abi.VerisenseDfuStepWrite:
                    {
                        var bp = Native.shimmer_logandstream_verisense_dfu_step_bytes(d, out var len);
                        steps.Add(new VerisenseDfuStep(VerisenseDfuStepKind.Write)
                        {
                            Id = (int)v[0],
                            Channel = (VerisenseDfuChannel)(int)v[1],
                            Data = Utf8.Bytes(bp, len),
                        });
                        break;
                    }
                    case Abi.VerisenseDfuStepProgress:
                        steps.Add(new VerisenseDfuStep(VerisenseDfuStepKind.Progress)
                        {
                            InitPacket = v[0] == Abi.VerisenseDfuObjectInit,
                            Sent = (long)v[1],
                            Total = (long)v[2],
                        });
                        break;
                    case Abi.VerisenseDfuStepStatus:
                    case Abi.VerisenseDfuStepLog:
                        steps.Add(new VerisenseDfuStep((VerisenseDfuStepKind)kind) { Text = text });
                        break;
                    case Abi.VerisenseDfuStepFinished:
                        steps.Add(new VerisenseDfuStep(VerisenseDfuStepKind.Finished)
                        {
                            Result = new VerisenseDfuResult(v[0] == 1, v[1] == 1, v[2] == 1, v[3] < 0 ? (int?)null : (int)v[3],
                                v[4] < 0 ? (int?)null : (int)v[4], (long)v[5], text),
                        });
                        break;
                    default:
                        throw new ShimmerLibraryException($"unknown Verisense update step {kind} from the shimmer-logandstream library");
                }
            }
        }
    }

    /// <summary>What a run of Verisense update attempts is at.</summary>
    public enum VerisenseDfuStage
    {
        /// <summary>The buttonless entry: before another attempt the host drops the link and connects again.</summary>
        EnterDfuMode = Abi.VerisenseDfuStageEnterDfuMode,
        /// <summary>The transfer: another attempt connects to the bootloader again, and resumes where it is.</summary>
        Transfer = Abi.VerisenseDfuStageTransfer,
    }

    /// <summary>Another attempt to make, <see cref="DelayMs"/> after the last ended, telling the person watching <see cref="Status"/>.</summary>
    public sealed record VerisenseDfuRetry(int Attempt, int Total, int DelayMs, string Status);

    /// <summary>
    /// Whether to make another Verisense update attempt after one ends: only after one worth another
    /// (transient), and only the total given. Not thread-safe; dispose of it when done.
    /// </summary>
    public sealed class VerisenseDfuAttempts : IDisposable
    {
        /// <summary>The attempts hosts make by default, the first included.</summary>
        public const int DefaultTotal = Abi.VerisenseDfuAttempts;

        private readonly VerisenseDfuAttemptsHandle _a;

        public VerisenseDfuAttempts(VerisenseDfuStage stage, int total = DefaultTotal)
        {
            if (total < 0) throw new ArgumentOutOfRangeException(nameof(total));
            Library.EnsureLoaded();
            _a = Native.shimmer_logandstream_verisense_dfu_attempts_new((int)stage, (uint)total);
            if (_a.IsInvalid) throw new ShimmerLibraryException($"the shimmer-logandstream library made no attempts at stage {stage}");
        }

        /// <summary>The attempts in all, the first included (at least 1).</summary>
        public int Total => (int)Native.shimmer_logandstream_verisense_dfu_attempts_total(Handle);

        /// <summary>The attempt being made: 1 at first.</summary>
        public int Attempt => (int)Native.shimmer_logandstream_verisense_dfu_attempts_attempt(Handle);

        /// <summary>The attempt just made ended so: another to make, or null.</summary>
        public VerisenseDfuRetry? Failed(VerisenseDfuResult result)
        {
            var a = Handle;
            var next = Native.shimmer_logandstream_verisense_dfu_attempts_failed(a, result.Complete ? 1u : 0u, result.Cancelled ? 1u : 0u,
                result.Transient ? 1u : 0u);
            if (next == 0) return null;
            return new VerisenseDfuRetry((int)next, Total, Abi.VerisenseDfuRetryDelayMs,
                Utf8.Read(Native.shimmer_logandstream_verisense_dfu_attempts_status(a)) ?? "");
        }

        public void Dispose() => _a.Dispose();

        private VerisenseDfuAttemptsHandle Handle
        {
            get
            {
                if (_a.IsClosed) throw new ObjectDisposedException(nameof(VerisenseDfuAttempts));
                return _a;
            }
        }
    }
}
