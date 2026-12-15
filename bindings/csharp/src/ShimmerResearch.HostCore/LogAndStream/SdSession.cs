using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// Reads the files of one logging session a LogAndStream device wrote to its SD card (000, 001,
    /// ...: the firmware opens a new one every hour of sampling) one after another as one recording,
    /// as Consensys imports a session.
    /// </summary>
    /// <remarks>
    /// <para><see cref="ChooseFiles"/> chooses the files from the names in the session's folder, in
    /// the order to read them. The host then starts each in turn (<see cref="StartFile"/>), passes its
    /// bytes in order, in chunks of any size (<see cref="Receive"/>), ends it (<see cref="FinishFile"/>,
    /// or the next start) and ends the session (<see cref="Finish"/>). Each call returns the events it
    /// produced, as an <see cref="SdDataFile"/>'s: Initialised once, for the first file; a Sample per
    /// record; Discarded for a record the firmware never stamped.</para>
    /// <para>An Error is returned as an event, not thrown: a file whose header is not the first's
    /// (the MAC address, the sampling rate, the enabled sensors, the trial ID, and so the channels),
    /// or one this library does not read, is refused, an Error naming it, and the session goes on
    /// with the next file. <see cref="Finish"/> gives an Error if no file held a sample.</para>
    /// <para>Not thread-safe.</para>
    /// </remarks>
    public sealed class SdSession : IDisposable
    {
        private readonly SdSessionHandle _s;
        private IReadOnlyList<Channel> _channels = Array.Empty<Channel>();

        public SdSession()
        {
            Library.EnsureLoaded();
            _s = Native.shimmer_host_core_logandstream_sd_session_new();
            if (_s.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make an SD session reader");
        }

        /// <summary>
        /// The session's data files among the names in its folder, in the order to read them, which is
        /// by number (999 before 1000). A name with a dot is not a data file and is left out.
        /// </summary>
        /// <exception cref="ArgumentException">A name that is neither a number nor has a dot, a number
        /// given twice, or no data file at all; the message is the library's.</exception>
        public static IReadOnlyList<string> ChooseFiles(IEnumerable<string> names)
        {
            Library.EnsureLoaded();
            using var s = Native.shimmer_host_core_logandstream_sd_session_new();
            if (s.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make an SD session reader");
            var rc = Native.shimmer_host_core_logandstream_sd_session_choose_files(s, Utf8.Z(string.Join("\n", names)));
            if (rc == Abi.ErrorRefused)
                throw new ArgumentException(Utf8.Read(Native.shimmer_host_core_logandstream_sd_session_refusal(s)) ?? "");
            Library.Check(rc < 0 ? rc : Abi.Ok, "SD session");
            var files = new string[rc];
            for (var i = 0; i < rc; i++)
                files[i] = Utf8.Read(Native.shimmer_host_core_logandstream_sd_session_file_name(s, (uint)i)) ?? "";
            return files;
        }

        /// <summary>Starts the session's next file, by the name it was chosen by, which what the events say about it names.</summary>
        public IReadOnlyList<Event> StartFile(string name)
        {
            var s = Handle;
            Library.Check(Native.shimmer_host_core_logandstream_sd_session_start_file(s, Utf8.Z(name)), "SD session");
            return Drain(s);
        }

        /// <summary>The open file's next bytes, in order.</summary>
        public IReadOnlyList<Event> Receive(byte[] data)
        {
            var s = Handle;
            Library.Check(Native.shimmer_host_core_logandstream_sd_session_receive(s, data, (uint)data.Length), "SD session");
            return Drain(s);
        }

        /// <summary>The end of the open file: reports what was left over.</summary>
        public IReadOnlyList<Event> FinishFile()
        {
            var s = Handle;
            Library.Check(Native.shimmer_host_core_logandstream_sd_session_finish_file(s), "SD session");
            return Drain(s);
        }

        /// <summary>The end of the session: finishes the open file, then an Error if no file held a sample.</summary>
        public IReadOnlyList<Event> Finish()
        {
            var s = Handle;
            Library.Check(Native.shimmer_host_core_logandstream_sd_session_finish(s), "SD session");
            return Drain(s);
        }

        /// <summary>The sampling rate in Hz, from the headers; NaN before.</summary>
        public double SamplingRate => Native.shimmer_host_core_logandstream_sd_session_sampling_rate(Handle);

        /// <summary>Records read in the session's files so far, including those dropped.</summary>
        public long Records => Native.shimmer_host_core_logandstream_sd_session_records(Handle);

        /// <summary>Records dropped because the firmware never stamped them, in all the session's files.</summary>
        public long DroppedRecords => Native.shimmer_host_core_logandstream_sd_session_dropped_records(Handle);

        /// <summary>
        /// The header's byte 225 (C ABI 22) of the session's last file whose header was accepted:
        /// configuration byte 232, the event channel's settings, as the firmware acted on it, raw;
        /// 0xFF from firmware before the field. Null until a header is read.
        /// </summary>
        public int? ButtonLogMode => SdDataFile.HeaderByte(Native.shimmer_host_core_logandstream_sd_session_button_log_mode(Handle));

        /// <summary>
        /// A Shimmer3R header's byte 226 (C ABI 22), of the same file: configuration byte 233, audio
        /// recording's settings. Null until a header is read, and for a Shimmer3.
        /// </summary>
        public int? AudioMode => SdDataFile.HeaderByte(Native.shimmer_host_core_logandstream_sd_session_audio_mode(Handle));

        /// <summary>The columns of every sample, the same in every file: known from the Initialised event on. Empty before.</summary>
        public IReadOnlyList<Channel> Channels => _channels;

        /// <summary>Where a channel is in a sample's values.</summary>
        /// <exception cref="KeyNotFoundException">There is no such channel.</exception>
        public int ChannelIndex(string name, Format format = Format.Calibrated) => LogAndStreamProtocol.IndexOf(_channels, name, format);

        /// <summary>Frees the core's reader.</summary>
        public void Dispose() => _s.Dispose();

        private SdSessionHandle Handle
        {
            get
            {
                if (_s.IsClosed) throw new ObjectDisposedException(nameof(SdSession));
                return _s;
            }
        }

        private unsafe IReadOnlyList<Event> Drain(SdSessionHandle s)
        {
            var events = new List<Event>();
            while (true)
            {
                var kind = Native.shimmer_host_core_logandstream_sd_session_next_event(s);
                if (kind == Abi.EventNone) break;
                if (kind == Abi.EventSample)
                {
                    var v = Native.shimmer_host_core_logandstream_sd_session_event_values(s, out var count);
                    var values = Utf8.Doubles(v, count);
                    var r = Native.shimmer_host_core_logandstream_sd_session_event_packet(s, out var len);
                    events.Add(new Event(EventType.Sample) { Values = values, Packet = Utf8.Bytes(r, len) });
                    continue;
                }
                var text = Utf8.Read(Native.shimmer_host_core_logandstream_sd_session_event_text(s)) ?? "";
                switch (kind)
                {
                    case Abi.EventInitialised:
                        _channels = ReadChannels(s);
                        events.Add(new Event(EventType.Initialised) { Message = text });
                        break;
                    case Abi.EventDiscarded:
                        events.Add(new Event(EventType.Discarded) { Message = text });
                        break;
                    case Abi.EventError:
                        events.Add(new Event(EventType.Error) { Message = text });
                        break;
                    default:
                        throw new ShimmerLibraryException($"unknown event kind {kind} from the shimmer-host-core library");
                }
            }
            return events;
        }

        private static IReadOnlyList<Channel> ReadChannels(SdSessionHandle s)
        {
            var count = Native.shimmer_host_core_logandstream_sd_session_channel_count(s);
            return Enumerable.Range(0, (int)count).Select(i => new Channel(
                Utf8.Read(Native.shimmer_host_core_logandstream_sd_session_channel_name(s, (uint)i)) ?? "",
                (Format)Native.shimmer_host_core_logandstream_sd_session_channel_format(s, (uint)i),
                Utf8.Read(Native.shimmer_host_core_logandstream_sd_session_channel_units(s, (uint)i)) ?? "")).ToArray();
        }
    }
}
