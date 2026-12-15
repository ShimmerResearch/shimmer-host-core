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
 * Reads the files of one logging session a LogAndStream device wrote to its SD card (000, 001, ...
 * in the session's folder: the firmware opens a new one every hour of sampling) one after another as
 * one recording, as Consensys imports a session, from the shimmer-host-core library: the same
 * implementation every platform uses, here through its C ABI.
 * <p>
 * {@link #chooseFiles} chooses the files from the names in the session's folder, in the order of
 * their numbers. The host then starts each file in turn ({@link #startFile}), passes its bytes in
 * order, in chunks of any size ({@link #receive}), ends it ({@link #finishFile}, or the next start),
 * and ends the session ({@link #finish}). Each call returns the events it produced, as an
 * {@link SdDataFile}'s do: {@link Event.Type#INITIALISED} once, for the first file, when
 * {@link #getChannels()} is known; a {@link Event.Type#SAMPLE} per record; and
 * {@link Event.Type#DISCARDED} for a record the firmware never stamped.
 * <p>
 * An {@link Event.Type#ERROR} is returned among the events, not thrown, because a file refused does
 * not end the session: a file whose header does not match the first's (the MAC address, the sampling
 * rate, the enabled sensors, the trial ID, and so the channels), or one an SdDataFile would refuse,
 * is refused with an ERROR naming it and saying why, and the rest of it is ignored. A file holding
 * only its header, or nothing, adds nothing; {@link #finish} gives an ERROR if no file held a
 * sample. Each file keeps its own clocks; the records counted and dropped are the session's.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class SdSession implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mSession;
	private List<Channel> mChannels = Collections.emptyList();

	public SdSession() {
		mSession = mLib.shimmer_host_core_logandstream_sd_session_new();
	}

	/**
	 * The session's data files among the names in its folder, in the order to read them, which is by
	 * number (999 before 1000). A name with a dot is not a data file and is left out.
	 *
	 * @throws IllegalArgumentException saying why, for any other name that is not a number, a number
	 *                                  given twice, or no data file at all
	 */
	public static List<String> chooseFiles(List<String> names) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		Pointer s = lib.shimmer_host_core_logandstream_sd_session_new();
		try {
			int count = lib.shimmer_host_core_logandstream_sd_session_choose_files(s, String.join("\n", names));
			if (count == NativeLibrary.ERROR_REFUSED) {
				throw new IllegalArgumentException(text(lib.shimmer_host_core_logandstream_sd_session_refusal(s)));
			}
			check(count);
			List<String> files = new ArrayList<String>(count);
			for (int i = 0; i < count; i++) {
				files.add(text(lib.shimmer_host_core_logandstream_sd_session_file_name(s, i)));
			}
			return Collections.unmodifiableList(files);
		} finally {
			lib.shimmer_host_core_logandstream_sd_session_free(s);
		}
	}

	/** Starts the session's next file, by the name it was chosen by; a file still open is finished first. */
	public List<Event> startFile(String name) {
		check(mLib.shimmer_host_core_logandstream_sd_session_start_file(session(), name));
		return drain();
	}

	/** The open file's next bytes, in order. */
	public List<Event> receive(byte[] bytes) {
		return receive(bytes, bytes.length);
	}

	/** The open file's next {@code length} bytes, the start of {@code bytes} (as an InputStream fills it). */
	public List<Event> receive(byte[] bytes, int length) {
		if (length < 0 || length > bytes.length) {
			throw new IndexOutOfBoundsException("length " + length + " of " + bytes.length + " bytes");
		}
		check(mLib.shimmer_host_core_logandstream_sd_session_receive(session(), bytes, length));
		return drain();
	}

	/** The end of the open file: reports what was left over. */
	public List<Event> finishFile() {
		check(mLib.shimmer_host_core_logandstream_sd_session_finish_file(session()));
		return drain();
	}

	/** The end of the session: finishes the open file, then an ERROR if no file held a sample. */
	public List<Event> finish() {
		check(mLib.shimmer_host_core_logandstream_sd_session_finish(session()));
		return drain();
	}

	/** The sampling rate in Hz, from the headers; NaN before. */
	public double getSamplingRate() {
		return mLib.shimmer_host_core_logandstream_sd_session_sampling_rate(session());
	}

	/** Records read in the session's files so far, including those dropped. */
	public long getRecords() {
		return mLib.shimmer_host_core_logandstream_sd_session_records(session()) & 0xFFFFFFFFL;
	}

	/** Records dropped because the firmware never stamped them, in all the session's files. */
	public long getDroppedRecords() {
		return mLib.shimmer_host_core_logandstream_sd_session_dropped_records(session()) & 0xFFFFFFFFL;
	}

	/**
	 * {@link SdDataFile#getButtonLogMode()} of the session's last file whose header was accepted (C
	 * ABI 22); null before one.
	 */
	public Integer getButtonLogMode() {
		int mode = mLib.shimmer_host_core_logandstream_sd_session_button_log_mode(session());
		return mode < 0 ? null : Integer.valueOf(mode);
	}

	/**
	 * {@link SdDataFile#getAudioMode()} of the session's last file whose header was accepted (C ABI
	 * 22); null before one, and for a Shimmer3.
	 */
	public Integer getAudioMode() {
		int mode = mLib.shimmer_host_core_logandstream_sd_session_audio_mode(session());
		return mode < 0 ? null : Integer.valueOf(mode);
	}

	/**
	 * The columns of every sample, the same in every file, in the order of {@link Event#values}; known
	 * from the INITIALISED event on. Empty before.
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
		if (mSession != null) {
			mLib.shimmer_host_core_logandstream_sd_session_free(mSession);
			mSession = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer session() {
		if (mSession == null) {
			throw new IllegalStateException("this SdSession is closed");
		}
		return mSession;
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this SdSession can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	/** Every event the last call produced, an ERROR among them. */
	private List<Event> drain() {
		Pointer s = session();
		IntByReference len = new IntByReference();
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_host_core_logandstream_sd_session_next_event(s); kind != NativeLibrary.EVENT_NONE; kind = mLib.shimmer_host_core_logandstream_sd_session_next_event(s)) {
			switch (kind) {
			case NativeLibrary.EVENT_INITIALISED:
				mChannels = readChannels(s);
				events.add(new Event(Event.Type.INITIALISED, null, text(mLib.shimmer_host_core_logandstream_sd_session_event_text(s)), null, null));
				break;
			case NativeLibrary.EVENT_SAMPLE:
				double[] values = mLib.shimmer_host_core_logandstream_sd_session_event_values(s, len).getDoubleArray(0, len.getValue());
				byte[] record = mLib.shimmer_host_core_logandstream_sd_session_event_packet(s, len).getByteArray(0, len.getValue());
				events.add(new Event(Event.Type.SAMPLE, null, null, values, record));
				break;
			case NativeLibrary.EVENT_DISCARDED:
				events.add(new Event(Event.Type.DISCARDED, null, text(mLib.shimmer_host_core_logandstream_sd_session_event_text(s)), null, null));
				break;
			case NativeLibrary.EVENT_ERROR:
				events.add(new Event(Event.Type.ERROR, null, text(mLib.shimmer_host_core_logandstream_sd_session_event_text(s)), null, null));
				break;
			default:
				throw new IllegalStateException("unknown event kind " + kind + " from the shimmer-host-core library");
			}
		}
		return events;
	}

	private List<Channel> readChannels(Pointer s) {
		int count = mLib.shimmer_host_core_logandstream_sd_session_channel_count(s);
		List<Channel> channels = new ArrayList<Channel>(count);
		for (int i = 0; i < count; i++) {
			Channel.Format format = mLib.shimmer_host_core_logandstream_sd_session_channel_format(s, i) == 0 ? Channel.Format.CALIBRATED
					: Channel.Format.RAW;
			channels.add(new Channel(text(mLib.shimmer_host_core_logandstream_sd_session_channel_name(s, i)), format,
					text(mLib.shimmer_host_core_logandstream_sd_session_channel_units(s, i))));
		}
		return Collections.unmodifiableList(channels);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
