package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

import com.shimmerresearch.hostcore.Battery;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.DeviceStatus;

/**
 * What one device shows (bindings/CAPTURE.md, "What each device shows"): its row's figures, and
 * what the chosen device shows besides. A copy: the device's own is behind its lock.
 */
final class Figures implements Cloneable {

	String name = "";
	String link = "";
	boolean usb;
	/** The library's state, from its STATE_CHANGED events; null before the link opens. */
	State state;
	boolean connecting;
	/** The session ended: by Disconnect, a lost link or a failed protocol. */
	boolean ended;
	/** Why it ended, other than by Disconnect; null otherwise. */
	String endReason;
	double rateHz = Double.NaN;
	double rxPerSecond;
	long samples;
	long missing;
	double reception = Double.NaN;
	double prr = Double.NaN;
	double delayMs = Double.NaN;
	double worstDelayMs = Double.NaN;
	/** Since the last sample, in ms; -1 before any. */
	long sinceLastMs = -1;
	double battery = Double.NaN;
	int linkLost;
	int errors;
	String lastError;
	/** The last data-rate test's figures (" ..." while it runs), and its result's message. */
	String dataRate;
	String dataRateMessage;
	/** The steady rate counted from 1 s in, KiB/s; null before a test's end. */
	Double dataRateSteadyKiBs;
	/** The last factory test's FACTORY_TEST_RESULT, and when it ended (ms since the Unix epoch). */
	Event factoryTest;
	long factoryTestAtMs;
	String macAddress;
	/** The Bluetooth module's own version text, once read. */
	String bluetoothModule;
	/** The module as the app shows it: the library's label for that text, or "not reported"; null before it is read. */
	String bluetoothModuleShown;
	ClockDrift.Reading clock;
	ClockDrift drift;
	boolean measuringDrift;
	/** The INITIALISED summary. */
	String hardware;
	/** Shimmer3R or Shimmer3, from the handshake's hardware version. */
	String platform = "Shimmer3";
	Battery batteryDetail;
	String batteryText;
	DeviceStatus status;
	String statusText;
	/** How the last configuration write ended (a sampling rate's, a configuration's, a calibration's). */
	String configurationResult;
	Boolean configurationComplete;
	/** Configuration writes ended, for a view to take the configuration afresh after each. */
	int configurationWrites;
	/**
	 * What the last comparison of the configuration found: a read from the device against the copy the
	 * app held, or a write's read-back against what was written; null before one.
	 */
	String configurationImage;
	/** How many bytes the firmware's checks changed of the last edit checked for a write; null before one. */
	Integer firmwareChecks;
	/** Whether the firmware has the event markers, and whether it records audio, as the probes found; null until asked. */
	Boolean eventMarkers;
	Boolean audio;
	/** How the last turning on or off of the event markers ended; null before one. */
	String eventStreamResult;
	/** Whether the event markers are on: off once the probe is acknowledged; null where the firmware has none. */
	Boolean eventStream;
	/** The event channel's status and the audio recorder's, each as last read, in the library's words. */
	String eventStatus;
	String audioStatus;
	/** How the last start and stop of logging, and update of the SD configuration file, ended. */
	String loggingResult;
	String sdConfigResult;
	/** The last recording's file, whether one is being written now, and its rows. */
	File recording;
	boolean recordingNow;
	long recordedRows;
	/** A command under way. */
	boolean busy;
	/**
	 * The library's warnings about the calibrations the device holds (calibrationWarnings: a
	 * Shimmer3's low-noise accelerometer still on the pre-2025 default), each its message; empty for none.
	 */
	List<String> calibrationWarnings = new ArrayList<String>();

	boolean connected() {
		return state != null && state != State.DISCONNECTED && state != State.FAILED && !ended;
	}

	/** READY, and connected: the two probes asked at READY are part of connecting. */
	boolean ready() {
		return state == State.READY && !ended && !connecting;
	}

	boolean streaming() {
		return state == State.STREAMING && !ended;
	}

	/** Marked stalled: streaming, and nothing for a second. */
	boolean stalled() {
		return streaming() && sinceLastMs > 1000;
	}

	/** The State figure: the library's state, DISCONNECTED once ended, with why where it was not Disconnect. */
	String stateText() {
		if (connecting && state == null) {
			return "CONNECTING";
		}
		if (ended || state == null) {
			return endReason == null ? "DISCONNECTED" : "DISCONNECTED (" + endReason + ")";
		}
		return state.name();
	}

	/** The device's row, as bindings/CAPTURE.md names its figures: name and value. */
	List<String[]> rows() {
		List<String[]> rows = new ArrayList<String[]>();
		rows.add(row("Device", name));
		rows.add(row("Link", link));
		rows.add(row("State", stateText()));
		rows.add(row("Rate Hz", Text.number(rateHz, 1)));
		rows.add(row("Rx /s", Text.number(rxPerSecond, 1)));
		rows.add(row("Samples", Long.toString(samples)));
		rows.add(row("Missing", Long.toString(missing)));
		rows.add(row("Reception", Double.isNaN(reception) ? "-" : Text.number(reception, 1) + " %"));
		rows.add(row("PRR", Double.isNaN(prr) ? "-" : Text.number(prr, 1) + " %"));
		rows.add(row("Delay ms", Double.isNaN(delayMs) ? "-" : Text.number(delayMs, 0) + ", worst " + Text.number(worstDelayMs, 0)));
		rows.add(row("Last sample", lastSample(sinceLastMs, streaming())));
		rows.add(row("Battery", Double.isNaN(battery) || battery < 0 ? "-" : Text.number(battery, 0) + " %"));
		rows.add(row("Link lost", Integer.toString(linkLost)));
		rows.add(row("Errors", errors == 0 ? "0" : errors + ": " + lastError));
		rows.add(row("Data rate", dataRate == null ? "-"
				: dataRate + (dataRateSteadyKiBs == null ? "" : ", steady " + Text.number(dataRateSteadyKiBs, 2) + " KiB/s from 1 s")));
		rows.add(row("Hardware / firmware", hardware == null ? "-" : hardware));
		return rows;
	}

	/**
	 * What the chosen device shows besides its row: its battery and status (each of the nine flags,
	 * and the two audio flags where its firmware records audio), its MAC address and Bluetooth module
	 * (by the library's label), whether its firmware has the event markers and audio recording, its
	 * clock and the drift, its last factory test, and how the last configuration write, SD logging
	 * command and SD configuration file update ended.
	 */
	List<String> details() {
		List<String> lines = new ArrayList<String>();
		lines.add("Battery: " + (batteryText == null ? "not read" : batteryText));
		if (status == null) {
			lines.add("Status: not read");
		} else {
			lines.add("Status: docked " + yes(status.docked) + ", sensing " + yes(status.sensing) + ", RTC set "
					+ yes(status.rtcSet) + ", SD logging " + yes(status.sdLogging) + ", streaming " + yes(status.streaming)
					+ ", SD card present " + yes(status.sdPresent) + ", SD error " + yes(status.sdError) + ", red LED "
					+ (status.redLedOn ? "on" : "off") + ", USB plugged in "
					+ (status.usbPluggedIn == null ? "unknown" : yes(status.usbPluggedIn))
					+ (Boolean.TRUE.equals(audio) && status.audioRecording != null && status.audioFault != null
							? ", recording audio " + yes(status.audioRecording) + ", audio fault " + yes(status.audioFault)
							: ""));
		}
		lines.add("MAC address: " + (macAddress == null ? "-" : macAddress) + "; Bluetooth module: "
				+ (bluetoothModuleShown == null ? "not read" : bluetoothModuleShown));
		if (!usb) {
			lines.add("The firmware has the event markers: " + Text.asked(eventMarkers) + "; audio recording: "
					+ Text.asked(audio));
		}
		if (clock != null) {
			lines.add("Clock: " + Text.localTime(clock.deviceMs) + ", " + Text.difference(clock.offsetMs())
					+ " from this computer's (round trip " + Text.number(clock.roundTripMs, 0) + " ms)");
		}
		if (drift != null) {
			double slope = drift.slope();
			lines.add("Clock drift: " + (Double.isNaN(slope) ? "3 samples first"
					: Text.number(slope * 1e6, 2) + " ppm, " + Text.number(slope * 86400, 3) + " s a day") + "; "
					+ drift.current().size() + " samples over " + Text.number(drift.seconds(), 1) + " s"
					+ (drift.fit() > 0 ? ", fit " + (drift.fit() + 1) : "") + (measuringDrift ? "" : "; stopped"));
		}
		if (state == State.FACTORY_TESTING && !ended) {
			lines.add("Factory test: running; every other command waits until its report ends");
		} else if (factoryTest != null) {
			lines.add("Factory test: " + Text.factoryTestSummary(factoryTest) + ", ended "
					+ Text.localTime(factoryTestAtMs).substring(11, 19));
		}
		if (dataRateMessage != null) {
			lines.add("Data-rate test: " + dataRateMessage);
		}
		if (configurationResult != null) {
			lines.add("Configuration: " + configurationResult);
		}
		if (configurationImage != null) {
			lines.add("Configuration image: " + configurationImage);
		}
		if (firmwareChecks != null) {
			lines.add("The firmware's checks: " + firmwareChecks + " byte(s) changed of the last edit checked");
		}
		if (eventStream != null) {
			lines.add("Event markers: " + (eventStream ? "on" : "off") + (eventStreamResult == null ? "" : "; " + eventStreamResult));
		}
		if (eventStatus != null) {
			lines.add("Event status: " + eventStatus);
		}
		if (audioStatus != null) {
			lines.add("Audio status: " + audioStatus);
		}
		if (loggingResult != null) {
			lines.add("SD logging: " + loggingResult);
		}
		if (sdConfigResult != null) {
			lines.add("SD configuration file: " + sdConfigResult);
		}
		return lines;
	}

	static String lastSample(long sinceLastMs, boolean streaming) {
		if (sinceLastMs < 0) {
			return "-";
		}
		String ago = Text.number(sinceLastMs / 1000.0, 1) + " s ago";
		return streaming && sinceLastMs > 1000 ? ago + ", stalled" : ago;
	}

	private static String yes(boolean b) {
		return b ? "yes" : "no";
	}

	private static String[] row(String name, String value) {
		return new String[] { name, value };
	}

	Figures copy() {
		try {
			return (Figures) clone();
		} catch (CloneNotSupportedException e) {
			throw new AssertionError(e);
		}
	}
}
