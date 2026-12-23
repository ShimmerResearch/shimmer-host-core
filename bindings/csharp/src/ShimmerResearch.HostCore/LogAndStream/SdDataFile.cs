using System;
using System.Collections.Generic;
using System.IO;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// An SD data file this library does not read: one from unsupported hardware or firmware, one whose
    /// header is cut short, or one logged with SD sync, which is not supported (Consensys PRO
    /// imports those). The message is the core's. The reader takes nothing more after it.
    /// </summary>
    public class SdDataFileException : IOException
    {
        public SdDataFileException(string message, IReadOnlyList<Event> eventsBefore) : base(message) { EventsBefore = eventsBefore; }

        /// <summary>What the same call produced before the error, in order; usually nothing.</summary>
        public IReadOnlyList<Event> EventsBefore { get; }
    }

    /// <summary>
    /// Reads one SD data file a LogAndStream device logged to its SD card (000, 001, ... in a session's
    /// folder), as Consensys imports it.
    /// </summary>
    /// <remarks>
    /// <para>The host passes the file's bytes to <see cref="Receive"/> in order, in chunks of any size,
    /// then calls <see cref="Finish"/> at the end. Each call returns the events it produced: Initialised
    /// once the header is read, when <see cref="Channels"/> is known; a Sample per record, with the same
    /// channels as a streamed packet and the SD clocks in place of the Bluetooth-only ones; and
    /// Discarded for a record the firmware never stamped, or bytes at the end that are not a whole
    /// record. A file this library does not read throws <see cref="SdDataFileException"/>.</para>
    /// <code>
    /// using var reader = new SdDataFile();
    /// foreach (var e in reader.ReadAll(File.OpenRead(path))) { ... }
    /// </code>
    /// <para>Not thread-safe. One object reads one file, since each file of a session carries its own
    /// header and clocks.</para>
    /// </remarks>
    public sealed class SdDataFile : IDisposable
    {
        private readonly SdDataFileHandle _f;
        private IReadOnlyList<Channel> _channels = Array.Empty<Channel>();

        public SdDataFile()
        {
            Library.EnsureLoaded();
            _f = Native.shimmer_host_core_logandstream_sd_data_file_new();
            if (_f.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make an SD data file reader");
        }

        /// <summary>The file's next bytes, in order.</summary>
        public IReadOnlyList<Event> Receive(byte[] data)
        {
            var f = Handle;
            Library.Check(Native.shimmer_host_core_logandstream_sd_data_file_receive(f, data, (uint)data.Length), "SD data file");
            return Drain(f);
        }

        /// <summary>The end of the file: reports what was left over.</summary>
        public IReadOnlyList<Event> Finish()
        {
            var f = Handle;
            Library.Check(Native.shimmer_host_core_logandstream_sd_data_file_finish(f), "SD data file");
            return Drain(f);
        }

        /// <summary>A whole file from a stream, then its end: every event, as it is read.</summary>
        public IEnumerable<Event> ReadAll(Stream stream, int chunk = 1 << 16)
        {
            var buffer = new byte[chunk];
            int n;
            while ((n = stream.Read(buffer, 0, buffer.Length)) > 0)
            {
                var bytes = n == buffer.Length ? buffer : buffer.Prefix(n);
                foreach (var e in Receive(bytes)) yield return e;
            }
            foreach (var e in Finish()) yield return e;
        }

        /// <summary>The sampling rate in Hz, from the header; NaN before.</summary>
        public double SamplingRate => Native.shimmer_host_core_logandstream_sd_data_file_sampling_rate(Handle);

        /// <summary>Records read so far, including those dropped.</summary>
        public long Records => Native.shimmer_host_core_logandstream_sd_data_file_records(Handle);

        /// <summary>Records dropped because the firmware never stamped them.</summary>
        public long DroppedRecords => Native.shimmer_host_core_logandstream_sd_data_file_dropped_records(Handle);

        /// <summary>
        /// The header's byte 225 (C ABI 22): configuration byte 232, the event channel's settings, as
        /// the firmware acted on it for this file, raw; 0xFF from firmware before the field. Null until
        /// the header is read.
        /// </summary>
        public int? ButtonLogMode => HeaderByte(Native.shimmer_host_core_logandstream_sd_data_file_button_log_mode(Handle));

        /// <summary>
        /// A Shimmer3R header's byte 226 (C ABI 22): configuration byte 233, audio recording's
        /// settings, likewise (<see cref="Configuration.AudioModeRecordsSpeech"/> reads it). Null until
        /// the header is read, and for a Shimmer3.
        /// </summary>
        public int? AudioMode => HeaderByte(Native.shimmer_host_core_logandstream_sd_data_file_audio_mode(Handle));

        /// <summary>
        /// What to tell a person about the header's calibrations (C ABI 30), as
        /// <see cref="LogAndStreamProtocol.CalibrationWarnings"/> for a connection: found afresh each
        /// time; empty until the header is read. The file's samples are decoded with the calibration
        /// all the same.
        /// </summary>
        public IReadOnlyList<CalibrationWarning> CalibrationWarnings
        {
            get
            {
                var f = Handle;
                return CalibrationWarning.Read(Native.shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f),
                    i => Native.shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, i),
                    i => Native.shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, i));
            }
        }

        /// <summary>The columns of every sample: known from the Initialised event on. Empty before.</summary>
        public IReadOnlyList<Channel> Channels => _channels;

        /// <summary>Where a channel is in a sample's values.</summary>
        /// <exception cref="KeyNotFoundException">There is no such channel.</exception>
        public int ChannelIndex(string name, Format format = Format.Calibrated) => LogAndStreamProtocol.IndexOf(_channels, name, format);

        /// <summary>Frees the core's reader.</summary>
        public void Dispose() => _f.Dispose();

        private SdDataFileHandle Handle
        {
            get
            {
                if (_f.IsClosed) throw new ObjectDisposedException(nameof(SdDataFile));
                return _f;
            }
        }

        /// <summary>A header's byte as the core gives it: null where it is -1.</summary>
        internal static int? HeaderByte(int code) => code < 0 ? (int?)null : code;

        private unsafe IReadOnlyList<Event> Drain(SdDataFileHandle f)
        {
            var events = new List<Event>();
            string? error = null;
            while (true)
            {
                var kind = Native.shimmer_host_core_logandstream_sd_data_file_next_event(f);
                if (kind == Abi.EventNone) break;
                if (kind == Abi.EventSample)
                {
                    var v = Native.shimmer_host_core_logandstream_sd_data_file_event_values(f, out var count);
                    var values = Utf8.Doubles(v, count);
                    var r = Native.shimmer_host_core_logandstream_sd_data_file_event_packet(f, out var len);
                    events.Add(new Event(EventType.Sample) { Values = values, Packet = Utf8.Bytes(r, len) });
                    continue;
                }
                var text = Utf8.Read(Native.shimmer_host_core_logandstream_sd_data_file_event_text(f)) ?? "";
                switch (kind)
                {
                    case Abi.EventInitialised:
                        _channels = ReadChannels(f);
                        events.Add(new Event(EventType.Initialised) { Message = text });
                        break;
                    case Abi.EventDiscarded:
                        events.Add(new Event(EventType.Discarded) { Message = text });
                        break;
                    case Abi.EventError:
                        error = text;
                        break;
                    default:
                        throw new ShimmerLibraryException($"unknown event kind {kind} from the shimmer-host-core library");
                }
            }
            if (error != null) throw new SdDataFileException(error, events);
            return events;
        }

        private static IReadOnlyList<Channel> ReadChannels(SdDataFileHandle f)
        {
            var count = Native.shimmer_host_core_logandstream_sd_data_file_channel_count(f);
            var channels = new Channel[count];
            for (uint i = 0; i < count; i++)
                channels[i] = new Channel(
                    Utf8.Read(Native.shimmer_host_core_logandstream_sd_data_file_channel_name(f, i)) ?? "",
                    (Format)Native.shimmer_host_core_logandstream_sd_data_file_channel_format(f, i),
                    Utf8.Read(Native.shimmer_host_core_logandstream_sd_data_file_channel_units(f, i)) ?? "");
            return channels;
        }
    }

    internal static class ArrayExtensions
    {
        public static byte[] Prefix(this byte[] buffer, int count)
        {
            var copy = new byte[count];
            Buffer.BlockCopy(buffer, 0, copy, 0, count);
            return copy;
        }
    }
}
