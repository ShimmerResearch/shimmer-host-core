package com.shimmerresearch.hostcore;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A file the firmware wrote beside an SD data file (C ABI 22), read once from its bytes by the
 * shimmer-host-core library: an event file ({@link #parseEventFile}), an audio WAV's header
 * ({@link #parseAudioWavHeader}) or an audio fingerprint file ({@link #parseAudioFingerprintFile}).
 * {@link com.shimmerresearch.hostcore.logandstream.SdCompanionKind} says where each is on the card.
 * <p>
 * Its records are records of named fields, as a {@link FactoryTestReport}'s are: a flag is 1 or 0,
 * ticks are the Shimmer clock's, 32768 a second, and a value the file does not give is not there. A
 * file that does not read has no records, and {@link #getRefusal()} says why.
 * <ul>
 * <li>An event file: record 0 is its header (version, header_length, record_length,
 * hardware_version, file_open_ticks, the data file's initial timestamp, rtc_offset_ticks,
 * config_time, firmware_identifier, firmware_major, firmware_minor, firmware_internal, first_seq,
 * opened_for and inputs; then trailing_bytes and complete, 1 if it ends with a final record). Each
 * record after it is one event record: kind, flags, seq, ticks, channel, state and dropped, as an
 * {@link com.shimmerresearch.hostcore.logandstream.EventRecord}'s, then describe, text, what it says.</li>
 * <li>A WAV's header: one record (format_version, hardware_version, mode, opened_for, file_number,
 * data_file_ticks, config_time, the firmware's version, mac (text), decimation, gain, closed (0 for a
 * file cut short, whose sizes and summary are not to be trusted), fault, escape_drains, write_errors,
 * adf_errors, adf_saturation and adf_overflow; then data_offset, samples_in_header,
 * data_bytes_in_header, samples (the samples the file holds; not there where that is not known),
 * first_sample_ticks, last_sample_ticks and silence_samples).</li>
 * <li>A fingerprint file: record 0 is its header (the same fields from format_version to
 * adf_overflow, then its layout, its chunk and record sizes, first_chunk_ticks, chunks,
 * last_chunk_ticks, records and chunks_skipped; then last_chunk_truncated and trailing_bytes). Then,
 * in the file's order, a record per chunk, its kind the text CHUNK (index, start_ticks,
 * declared_records and records), each followed by a record per landmark of it, its kind the text
 * LANDMARK (raw, t1, dt, df, f1, hash and record_ticks).</li>
 * </ul>
 * Pairing by path is a first guess: a copied file is paired by its header, whose file_open_ticks or
 * data_file_ticks is the data file's own initial timestamp.
 */
public final class FileRecords {

	private final String mRefusal;
	private final List<FieldRecord> mRecords;

	private FileRecords(String refusal, List<FieldRecord> records) {
		mRefusal = refusal;
		mRecords = Collections.unmodifiableList(records);
	}

	/** Reads an event file, whole. */
	public static FileRecords parseEventFile(byte[] bytes) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		return read(lib, lib.shimmer_host_core_logandstream_event_file_parse(bytes, bytes.length));
	}

	/**
	 * Reads an audio WAV's header from the file's first 512 bytes or more of it, where the whole
	 * file's length is not known: a file cut short then has its sample count from {@code bytes},
	 * where they hold more than the header.
	 */
	public static FileRecords parseAudioWavHeader(byte[] bytes) {
		return parseAudioWavHeader(bytes, 0);
	}

	/**
	 * Reads an audio WAV's header from the file's first 512 bytes or more of it. {@code fileLength} is
	 * the whole file's length in bytes, from which a file cut short has its sample count; 0 where it
	 * is not known.
	 *
	 * @throws IllegalArgumentException for a negative length
	 */
	public static FileRecords parseAudioWavHeader(byte[] bytes, long fileLength) {
		if (fileLength < 0) {
			throw new IllegalArgumentException("a file's length is not negative: " + fileLength);
		}
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		return read(lib, lib.shimmer_host_core_logandstream_audio_wav_header_parse(bytes, bytes.length, fileLength));
	}

	/** Reads an audio fingerprint file, whole. */
	public static FileRecords parseAudioFingerprintFile(byte[] bytes) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		return read(lib, lib.shimmer_host_core_logandstream_audio_fingerprint_file_parse(bytes, bytes.length));
	}

	private static FileRecords read(NativeLibrary lib, Pointer r) {
		if (r == null) {
			throw new IllegalStateException("the shimmer-host-core library read no file");
		}
		try {
			String refusal = text(lib.shimmer_host_core_file_records_refusal(r));
			int count = lib.shimmer_host_core_file_records_record_count(r);
			List<FieldRecord> records = new ArrayList<FieldRecord>(count);
			for (int i = 0; i < count; i++) {
				records.add(record(lib, r, i));
			}
			return new FileRecords(refusal, records);
		} finally {
			lib.shimmer_host_core_file_records_free(r);
		}
	}

	/** Why the file does not read; null for one that does. */
	public String getRefusal() {
		return mRefusal;
	}

	/** Its records, in order: the header (record 0), then each record read. Empty for a file that does not read. */
	public List<FieldRecord> getRecords() {
		return mRecords;
	}

	private static FieldRecord record(NativeLibrary lib, Pointer r, int record) {
		LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
		int count = lib.shimmer_host_core_file_records_field_count(r, record);
		for (int i = 0; i < count; i++) {
			String key = text(lib.shimmer_host_core_file_records_field_key(r, record, i));
			Pointer t = lib.shimmer_host_core_file_records_field_text(r, record, i);
			fields.put(key, t != null ? (Object) text(t) : (Object) lib.shimmer_host_core_file_records_field_number(r, record, i));
		}
		return new FieldRecord(fields);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
