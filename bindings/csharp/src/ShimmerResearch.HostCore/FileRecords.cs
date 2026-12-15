using System;
using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore
{
    /// <summary>
    /// A kind of file the firmware writes beside a data file (C ABI 22). Each kind has a root of its
    /// own on the card, with the data file's path under it: events/ for the event file, which has the
    /// data file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to
    /// it. <see cref="LogAndStreamProtocol.SdCompanionPath"/> gives a data path's companion, and
    /// <see cref="LogAndStreamProtocol.SdDataPathForCompanion"/> the data path a companion belongs with.
    /// </summary>
    /// <param name="Index">Its number, as <see cref="LogAndStreamProtocol.SdCompanionPath"/> takes it.</param>
    /// <param name="Name">The root of its tree on the card: "events", "audio".</param>
    /// <param name="Extensions">Its files' extensions, each with its dot and one file each (".WAV", ".AFP"); none for the event file.</param>
    public sealed record SdCompanionKind(int Index, string Name, IReadOnlyList<string> Extensions)
    {
        /// <summary>Every kind, as the library lists them: the event file's, then the audio files'.</summary>
        public static IReadOnlyList<SdCompanionKind> All
        {
            get
            {
                Library.EnsureLoaded();
                var count = Native.shimmer_host_core_logandstream_sd_companion_kind_count();
                var kinds = new SdCompanionKind[count];
                for (uint kind = 0; kind < count; kind++)
                {
                    var extensions = new string[Native.shimmer_host_core_logandstream_sd_companion_extension_count(kind)];
                    for (uint i = 0; i < extensions.Length; i++)
                        extensions[i] = Utf8.Read(Native.shimmer_host_core_logandstream_sd_companion_extension(kind, i)) ?? "";
                    kinds[kind] = new SdCompanionKind((int)kind, Utf8.Read(Native.shimmer_host_core_logandstream_sd_companion_kind_name(kind)) ?? "", extensions);
                }
                return kinds;
            }
        }
    }

    /// <summary>
    /// A file the firmware wrote beside a data file, read once from its bytes by the library's reader
    /// (C ABI 22): an event file, an audio WAV's header, or an audio fingerprint file, as records of
    /// named fields.
    /// </summary>
    /// <remarks>
    /// <para>A file that does not read throws <see cref="ShimmerRefusedException"/>, its message the
    /// library's reason. A flag is 1 or 0, and ticks are the Shimmer clock's, 32768 a second. Pairing a
    /// file with its data file by path is a first guess: a copied file is paired by its header, whose
    /// file_open_ticks or data_file_ticks is the data file's own initial timestamp.</para>
    /// <code>
    /// var events = FileRecords.ParseEventFile(File.ReadAllBytes(path));
    /// foreach (var record in events.Records)
    ///     Console.WriteLine($"{record.Number("ticks") / 32768.0:F3} s  {record.Text("describe")}");
    /// </code>
    /// </remarks>
    public sealed class FileRecords
    {
        private FileRecords(ReportFields header, IReadOnlyList<ReportFields> records)
        {
            Header = header;
            Records = records;
        }

        /// <summary>The file's header: the library's record 0. An audio WAV's header is all it has.</summary>
        public ReportFields Header { get; }

        /// <summary>Each record after the header, in the file's order; empty for an audio WAV's header.</summary>
        public IReadOnlyList<ReportFields> Records { get; }

        /// <summary>
        /// Reads an event file, whole. <see cref="Header"/> has version, header_length, record_length,
        /// hardware_version, file_open_ticks (the data file's initial timestamp), rtc_offset_ticks (a
        /// Shimmer3's offset to real-world time, added to a record's ticks), config_time, the
        /// firmware's identifier and version, first_seq, opened_for (1 the session's start, 2 a split)
        /// and inputs; then trailing_bytes (bytes after the last whole record) and complete (1 if it
        /// ends with a final record; a file without one was cut short). Each of <see cref="Records"/>
        /// is one event record: kind, flags, seq, ticks, channel, state and dropped, as an
        /// <see cref="EventRecord"/>'s, then describe, text, what it says.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">Bytes that are no event file; the message says why.</exception>
        public static FileRecords ParseEventFile(byte[] data)
        {
            if (data == null) throw new ArgumentNullException(nameof(data));
            Library.EnsureLoaded();
            return Read(Native.shimmer_host_core_logandstream_event_file_parse(data, (uint)data.Length));
        }

        /// <summary>
        /// Reads an audio WAV's header, from the file's first 512 bytes or more of it: one record,
        /// <see cref="Header"/>. <paramref name="fileLength"/> is the whole file's length in bytes,
        /// from which a file cut short has its sample count; where it is not given, the count is from
        /// the bytes passed where they are more than the header. The fields are format_version,
        /// hardware_version, mode, opened_for (0 the session's start, 1 a split), file_number,
        /// data_file_ticks, config_time, the firmware's identifier and version, mac (text),
        /// decimation, gain, closed (0 for a file cut short, whose sizes and summary are not to be
        /// trusted), fault and the recorder's counts; then data_offset, samples_in_header,
        /// data_bytes_in_header, samples (the samples the file holds; not there where that is not
        /// known), first_sample_ticks, last_sample_ticks and silence_samples.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">Bytes that are no audio WAV's header; the message says why.</exception>
        public static FileRecords ParseAudioWavHeader(byte[] data, long? fileLength = null)
        {
            if (data == null) throw new ArgumentNullException(nameof(data));
            if (fileLength < 0) throw new ArgumentOutOfRangeException(nameof(fileLength));
            Library.EnsureLoaded();
            return Read(Native.shimmer_host_core_logandstream_audio_wav_header_parse(data, (uint)data.Length, (ulong)(fileLength ?? 0)));
        }

        /// <summary>
        /// Reads an audio fingerprint file, whole. <see cref="Header"/> has an audio WAV's fields from
        /// format_version to the recorder's counts, then the layout's (layout_version, header_length,
        /// sample_rate_hz, frame_hop_samples, chunk_header_length, record_length, chunk_samples,
        /// chunk_hop_samples), first_chunk_ticks, chunks, last_chunk_ticks, records and
        /// chunks_skipped; then last_chunk_truncated (1 where the last chunk holds fewer records than
        /// it says: ignore that chunk) and trailing_bytes. <see cref="Records"/> are, in the file's
        /// order, a record per chunk, its kind the text CHUNK, with index, start_ticks,
        /// declared_records and records, each followed by a record per landmark of it, its kind the
        /// text LANDMARK, with raw, t1, dt, df, f1, hash and record_ticks (when it occurred).
        /// </summary>
        /// <exception cref="ShimmerRefusedException">Bytes that are no fingerprint file; the message says why.</exception>
        public static FileRecords ParseAudioFingerprintFile(byte[] data)
        {
            if (data == null) throw new ArgumentNullException(nameof(data));
            Library.EnsureLoaded();
            return Read(Native.shimmer_host_core_logandstream_audio_fingerprint_file_parse(data, (uint)data.Length));
        }

        private static FileRecords Read(FileRecordsHandle handle)
        {
            using var r = handle;
            if (r.IsInvalid) throw new ArgumentException("the shimmer-host-core library read no file from these bytes");
            var refusal = Utf8.Read(Native.shimmer_host_core_file_records_refusal(r));
            if (refusal != null) throw new ShimmerRefusedException(refusal);
            var count = Native.shimmer_host_core_file_records_record_count(r);
            var records = new List<ReportFields>();
            for (uint record = 1; record < count; record++) records.Add(Record(r, record));
            return new FileRecords(Record(r, 0), records);
        }

        private static ReportFields Record(FileRecordsHandle r, uint record)
        {
            var count = Native.shimmer_host_core_file_records_field_count(r, record);
            var fields = new List<KeyValuePair<string, object>>((int)count);
            for (uint i = 0; i < count; i++)
            {
                var key = Utf8.Read(Native.shimmer_host_core_file_records_field_key(r, record, i)) ?? "";
                var text = Utf8.Read(Native.shimmer_host_core_file_records_field_text(r, record, i));
                object value = text ?? (object)Native.shimmer_host_core_file_records_field_number(r, record, i);
                fields.Add(new KeyValuePair<string, object>(key, value));
            }
            return new ReportFields(fields);
        }
    }
}
