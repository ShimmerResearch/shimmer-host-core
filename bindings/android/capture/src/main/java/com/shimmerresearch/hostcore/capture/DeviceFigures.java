package com.shimmerresearch.hostcore.capture;

import com.shimmerresearch.hostcore.Battery;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.DeviceStatus;

/**
 * What a device shows (bindings/CAPTURE.md, What each device shows): its row's figures, and what the
 * chosen device shows besides. A copy: the device's own is behind its lock.
 */
final class DeviceFigures implements Cloneable {

	String name = "";
	String link = "";
	/** The library's state; null before the session starts. */
	State state;
	double rateHz = Double.NaN;
	double rxPerSecond;
	long samples;
	long missing;
	double reception = Double.NaN;
	double prr = Double.NaN;
	double delayMs = Double.NaN;
	double worstDelayMs = Double.NaN;
	/** Since the last sample; NaN before any. */
	double sinceLastMs = Double.NaN;
	boolean stalled;
	double battery = Double.NaN;
	int linkLost;
	int errors;
	String lastError;
	/** The last data-rate test: its figures, then the result's message, and the steady rate from 1 s in. */
	String dataRate;
	String dataRateMessage;
	double dataRateSteadyKiBs = Double.NaN;
	/** FACTORY_TEST_RESULT's values and report, and when it ended (ms since the Unix epoch). */
	double[] factoryTest;
	String factoryTestReport;
	long factoryTestAtMs;
	String macAddress;
	/** The Bluetooth module's own version text, once read. */
	String bluetoothModule;
	/** The library's label for that text, which is what is shown; null for a module that gave no text. */
	String bluetoothModuleLabel;
	ClockDrift.Reading clock;
	/** The clock drift's figures in words, while or after it is measured; null before. */
	String drift;
	int driftSamples;
	boolean measuringDrift;
	/** The INITIALISED summary. */
	String hardware;
	Battery batteryDetail;
	DeviceStatus status;
	String statusText;
	String configurationResult;
	Boolean configurationComplete;
	/** Configuration writes ended, so that a view takes the configuration afresh after each. */
	int configurationWrites;
	/**
	 * What the last comparison of the configuration found: a read from the device against the copy the
	 * app held, or a write's read-back against what was written; null before one.
	 */
	String configurationImage;
	/** The bytes the firmware's own checks changed in the edit last checked for a write; -1 before any. */
	int firmwareCorrected = -1;
	/** Whether the firmware has the event markers, and whether it records audio, as it answered; null while not asked yet. */
	Boolean eventChannel;
	Boolean audio;
	/**
	 * The library's warnings about the calibrations the device holds (calibrationWarnings: a
	 * Shimmer3's low-noise accelerometer still on the pre-2025 default), each its message; empty for none.
	 */
	java.util.List<String> calibrationWarnings = java.util.Collections.emptyList();
	/** Times the two were asked, so that a view takes the configuration afresh after: they decide its settings. */
	int probes;
	/** Whether the event markers are on for this connection: off after connecting, until they are turned on. */
	boolean eventMarkersOn;
	/** The last event-marker result, and the event channel's and the audio recorder's status as last read, in the library's words. */
	String eventStream;
	String eventChannelStatus;
	String audioStatus;
	/** The last recording's file, whether one is being written now, and its rows. */
	String recording;
	boolean recordingNow;
	int recordedRows;
	boolean connecting;
	boolean ended;
	/** A command under way, which the clock drift waits for. */
	boolean busy;
	boolean updatingModule;
	long moduleSent;
	long moduleTotal;
	String moduleStatus;
	String moduleResult;

	boolean connected() {
		return state != null && state != State.DISCONNECTED && state != State.FAILED && !ended;
	}

	boolean streaming() {
		return state == State.STREAMING && !ended;
	}

	boolean ready() {
		return state == State.READY && !ended;
	}

	DeviceFigures copy() {
		try {
			return (DeviceFigures) clone();
		} catch (CloneNotSupportedException e) {
			throw new AssertionError(e);
		}
	}
}
