package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * Reads one SD data file a LogAndStream device logged to its SD card (000, 001, ... in a session's
 * folder), as Consensys imports it, from the shimmer-host-core library: the same implementation
 * every platform uses, here through its C ABI.
 * <p>
 * The host passes the file's bytes to {@link #receive} in order, in chunks of any size, then calls
 * {@link #finish()} at the end. Each call returns the events it produced:
 * {@link Event.Type#INITIALISED} once the header is read, when {@link #getChannels()} is known; a
 * {@link Event.Type#SAMPLE} per record, with the same channels as a streamed packet and the SD
 * clocks in place of the Bluetooth-only ones; and {@link Event.Type#DISCARDED} for a record the
 * firmware never stamped, or bytes at the end that are not a whole record. A file this library
 * does not read throws {@link SdDataFileException}: one from unsupported hardware or firmware, one
 * whose header is cut short, and one logged with SD sync, which is not supported; Consensys
 * PRO imports those.
 * <p>
 * Not thread-safe: one thread at a time. One object reads one file, since each file of a session
 * carries its own header and clocks; {@link #close()} it when done.
 */
public final class SdDataFile implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mFile;
	private List<Channel> mChannels = Collections.emptyList();

	public SdDataFile() {
		mFile = mLib.shimmer_host_core_logandstream_sd_data_file_new();
	}

	/** The file's next bytes, in order. */
	public List<Event> receive(byte[] bytes) throws SdDataFileException {
		return receive(bytes, bytes.length);
	}

	/** The file's next {@code length} bytes, the start of {@code bytes} (as an InputStream fills it). */
	public List<Event> receive(byte[] bytes, int length) throws SdDataFileException {
		if (length < 0 || length > bytes.length) {
			throw new IndexOutOfBoundsException("length " + length + " of " + bytes.length + " bytes");
		}
		check(mLib.shimmer_host_core_logandstream_sd_data_file_receive(file(), bytes, length));
		return drain();
	}

	/** The end of the file: reports what was left over. */
	public List<Event> finish() throws SdDataFileException {
		check(mLib.shimmer_host_core_logandstream_sd_data_file_finish(file()));
		return drain();
	}

	/** The sampling rate in Hz, from the header; NaN before. */
	public double getSamplingRate() {
		return mLib.shimmer_host_core_logandstream_sd_data_file_sampling_rate(file());
	}

	/** Records read so far, including those dropped. */
	public long getRecords() {
		return mLib.shimmer_host_core_logandstream_sd_data_file_records(file()) & 0xFFFFFFFFL;
	}

	/** Records dropped because the firmware never stamped them. */
	public long getDroppedRecords() {
		return mLib.shimmer_host_core_logandstream_sd_data_file_dropped_records(file()) & 0xFFFFFFFFL;
	}

	/**
	 * The header's byte 225 (C ABI 22): configuration byte 232, the event channel's settings, as the
	 * firmware acted on it for this file, raw (0xFF from firmware before the field). Null until the
	 * header is read.
	 */
	public Integer getButtonLogMode() {
		int mode = mLib.shimmer_host_core_logandstream_sd_data_file_button_log_mode(file());
		return mode < 0 ? null : Integer.valueOf(mode);
	}

	/**
	 * A Shimmer3R header's byte 226 (C ABI 22): configuration byte 233, the audio mode, as the
	 * firmware acted on it for this file, raw. Null until the header is read, and for a Shimmer3.
	 */
	public Integer getAudioMode() {
		int mode = mLib.shimmer_host_core_logandstream_sd_data_file_audio_mode(file());
		return mode < 0 ? null : Integer.valueOf(mode);
	}

	/**
	 * What to tell a person about the calibrations in the file's header (C ABI 30), as
	 * {@link LogAndStreamProtocol#getCalibrationWarnings} for a connection: found afresh, and empty
	 * until the header is read. The calibrations stay in force, so the samples are unchanged.
	 */
	public List<CalibrationWarning> getCalibrationWarnings() {
		Pointer f = file();
		return CalibrationWarning.list(mLib.shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f),
				i -> mLib.shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, i),
				i -> mLib.shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, i));
	}

	/**
	 * The columns of every sample, in the order of {@link Event#values}; known from the
	 * INITIALISED event on. Empty before.
	 */
	public List<Channel> getChannels() {
		return mChannels;
	}

	/** Where a channel is in {@link Event#values}, or -1. */
	public int channelIndex(String name, Channel.Format format) {
		for (int i = 0; i < mChannels.size(); i++) {
			Channel c = mChannels.get(i);
			if (c.name.equals(name) && c.format == format) {
				return i;
			}
		}
		return -1;
	}

	/** Frees the core's reader. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mFile != null) {
			mLib.shimmer_host_core_logandstream_sd_data_file_free(mFile);
			mFile = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer file() {
		if (mFile == null) {
			throw new IllegalStateException("this SdDataFile is closed");
		}
		return mFile;
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this SdDataFile can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	/** Every event the last call produced; an ERROR is thrown, after the events before it. */
	private List<Event> drain() throws SdDataFileException {
		Pointer f = file();
		IntByReference len = new IntByReference();
		List<Event> events = new ArrayList<Event>();
		String error = null;
		for (int kind = mLib.shimmer_host_core_logandstream_sd_data_file_next_event(f); kind != NativeLibrary.EVENT_NONE; kind = mLib.shimmer_host_core_logandstream_sd_data_file_next_event(f)) {
			switch (kind) {
			case NativeLibrary.EVENT_INITIALISED:
				mChannels = readChannels(f);
				events.add(new Event(Event.Type.INITIALISED, null, text(mLib.shimmer_host_core_logandstream_sd_data_file_event_text(f)), null, null));
				break;
			case NativeLibrary.EVENT_SAMPLE:
				double[] values = mLib.shimmer_host_core_logandstream_sd_data_file_event_values(f, len).getDoubleArray(0, len.getValue());
				byte[] record = mLib.shimmer_host_core_logandstream_sd_data_file_event_packet(f, len).getByteArray(0, len.getValue());
				events.add(new Event(Event.Type.SAMPLE, null, null, values, record));
				break;
			case NativeLibrary.EVENT_DISCARDED:
				events.add(new Event(Event.Type.DISCARDED, null, text(mLib.shimmer_host_core_logandstream_sd_data_file_event_text(f)), null, null));
				break;
			case NativeLibrary.EVENT_ERROR:
				error = text(mLib.shimmer_host_core_logandstream_sd_data_file_event_text(f));
				break;
			default:
				throw new IllegalStateException("unknown event kind " + kind + " from the shimmer-host-core library");
			}
		}
		if (error != null) {
			throw new SdDataFileException(error, events);
		}
		return events;
	}

	private List<Channel> readChannels(Pointer f) {
		int count = mLib.shimmer_host_core_logandstream_sd_data_file_channel_count(f);
		List<Channel> channels = new ArrayList<Channel>(count);
		for (int i = 0; i < count; i++) {
			Channel.Format format = mLib.shimmer_host_core_logandstream_sd_data_file_channel_format(f, i) == 0 ? Channel.Format.CALIBRATED
					: Channel.Format.RAW;
			channels.add(new Channel(text(mLib.shimmer_host_core_logandstream_sd_data_file_channel_name(f, i)), format,
					text(mLib.shimmer_host_core_logandstream_sd_data_file_channel_units(f, i))));
		}
		return Collections.unmodifiableList(channels);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
