package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * The audio recorder's status on a Shimmer3R whose firmware records audio (C ABI 22), from the reply
 * to {@link LogAndStreamProtocol#readAudioStatus}. In every {@link Event.Type#AUDIO_STATUS} event.
 */
public final class AudioStatus {

	/** {@link #mode}: nothing is recorded. */
	public static final int MODE_OFF = 0;
	/** The audio fingerprint only: landmark hashes, no audio. */
	public static final int MODE_FINGERPRINT = 1;
	/** The fingerprint and the raw audio. Raw audio records speech. */
	public static final int MODE_FINGERPRINT_RAW = 2;
	/** The raw audio only. Raw audio records speech. */
	public static final int MODE_RAW = 3;

	/** {@link #state}: not configured, or not logging. */
	public static final int STATE_OFF = 0;
	public static final int STATE_STARTING = 1;
	public static final int STATE_RECORDING = 2;
	/** The session's recording ended normally. */
	public static final int STATE_STOPPED = 3;
	/** Stopped for the rest of the session by a fault. */
	public static final int STATE_FAULT = 4;

	/** {@link #fault}: none. */
	public static final int FAULT_NONE = 0;
	/** A file could not be made. */
	public static final int FAULT_OPEN = 1;
	/** The microphone would not start. */
	public static final int FAULT_CAPTURE = 2;
	/** A write failed. */
	public static final int FAULT_WRITE = 3;
	/** The card fell behind, and silence was written. */
	public static final int FAULT_OVERRUN = 4;
	/** The fingerprint fell behind, and skipped chunks. */
	public static final int FAULT_FP_BEHIND = 5;

	/** The payload's version (1). */
	public final int version;
	/** The mode configured: {@link #MODE_OFF} and the others. */
	public final int mode;
	/** {@link #STATE_OFF} and the others. */
	public final int state;
	/** The session's first fault: {@link #FAULT_NONE} and the others. */
	public final int fault;
	/** The seconds recorded. */
	public final long seconds;
	/** The samples written as silence. */
	public final long silenceSamples;
	public final long escapeDrains;
	public final long writeErrors;
	/** The ADF errors. */
	public final long adfErrors;
	/** Those of them that were saturation. */
	public final long adfSaturation;
	public final long fingerprintChunks;
	/** The fingerprint chunks skipped. */
	public final long fingerprintChunksSkipped;
	/** A summary. */
	public final String message;

	/** An AUDIO_STATUS's status; null for any other event. */
	public static AudioStatus of(Event event) {
		return event.type == Event.Type.AUDIO_STATUS ? new AudioStatus(event.values, event.message) : null;
	}

	/** From AUDIO_STATUS's twelve values, in the C ABI's order, and its message. */
	AudioStatus(double[] values, String message) {
		version = (int) values[0];
		mode = (int) values[1];
		state = (int) values[2];
		fault = (int) values[3];
		seconds = (long) values[4];
		silenceSamples = (long) values[5];
		escapeDrains = (long) values[6];
		writeErrors = (long) values[7];
		adfErrors = (long) values[8];
		adfSaturation = (long) values[9];
		fingerprintChunks = (long) values[10];
		fingerprintChunksSkipped = (long) values[11];
		this.message = message;
	}

	/** Its values, as the C ABI gives them. */
	public double[] values() {
		return new double[] { version, mode, state, fault, seconds, silenceSamples, escapeDrains, writeErrors, adfErrors,
				adfSaturation, fingerprintChunks, fingerprintChunksSkipped };
	}

	@Override
	public String toString() {
		return message;
	}
}
