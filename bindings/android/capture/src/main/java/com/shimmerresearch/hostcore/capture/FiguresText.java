package com.shimmerresearch.hostcore.capture;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

import com.shimmerresearch.hostcore.logandstream.DeviceStatus;

/**
 * What a device shows, in words (bindings/CAPTURE.md, What each device shows): its figures under
 * their names, then what the chosen device shows besides. A phone screen has room for one device,
 * so the row of figures is a column here.
 */
final class FiguresText {

	private FiguresText() {
	}

	/** The figures, a line each: "Rx /s   51.2". */
	static String figures(DeviceFigures f) {
		StringBuilder s = new StringBuilder();
		line(s, "Device", f.name);
		line(s, "Link", f.link);
		line(s, "State", f.ended ? "ended" : f.connecting ? "CONNECTING" : f.state == null ? "-" : f.state.toString());
		line(s, "Rate Hz", Text.number(f.rateHz, 1));
		line(s, "Rx /s", Text.number(f.rxPerSecond, 1));
		line(s, "Samples", Long.toString(f.samples));
		line(s, "Missing", Long.toString(f.missing));
		line(s, "Reception", Double.isNaN(f.reception) ? "-" : Text.number(f.reception, 2) + " %");
		line(s, "PRR", Double.isNaN(f.prr) ? "-" : Text.number(f.prr, 2) + " %");
		line(s, "Delay ms", Text.number(f.delayMs, 0) + " now, " + Text.number(f.worstDelayMs, 0) + " worst");
		line(s, "Last sample", Double.isNaN(f.sinceLastMs) ? "-"
				: Text.number(f.sinceLastMs / 1000, 1) + " s ago" + (f.stalled ? ", stalled" : ""));
		line(s, "Battery", Double.isNaN(f.battery) ? "-" : Text.number(f.battery, 0) + " %");
		line(s, "Link lost", Integer.toString(f.linkLost));
		line(s, "Errors", f.errors + (f.lastError == null ? "" : ", the last: " + f.lastError));
		line(s, "Data rate", f.dataRate == null ? "-" : f.dataRate);
		line(s, "Hardware / firmware", f.hardware == null ? "-" : f.hardware);
		return s.toString().trim();
	}

	/**
	 * What the chosen device shows besides: battery, status, whether the firmware has the event
	 * markers and audio recording, the status's audio flags where it records audio, MAC, module,
	 * clock, drift, factory test.
	 */
	static String chosen(DeviceFigures f) {
		StringBuilder s = new StringBuilder();
		line(s, "Battery", f.batteryDetail == null ? "-"
				: Text.number(f.batteryDetail.volts, 2) + " V, " + Text.number(f.batteryDetail.percent, 0) + " %, charger "
						+ charger(f.batteryDetail.chargerStatus));
		line(s, "Status", f.status == null ? "-" : status(f.status));
		line(s, "Red LED", f.status == null ? "-" : f.status.redLedOn ? "on" : "off");
		line(s, "Event markers", asked(f.eventChannel));
		line(s, "Audio recording", asked(f.audio));
		if (Boolean.TRUE.equals(f.audio)) {
			// The status's two audio flags, where the firmware records audio.
			line(s, "Recording audio", f.status == null || f.status.audioRecording == null ? "-" : f.status.audioRecording ? "yes" : "no");
			line(s, "Audio fault", f.status == null || f.status.audioFault == null ? "-" : f.status.audioFault ? "yes" : "no");
		}
		line(s, "MAC", f.macAddress == null ? "-" : f.macAddress);
		line(s, "Bluetooth module", f.bluetoothModule == null ? "not read" : f.bluetoothModule.isEmpty() ? "not reported" : f.bluetoothModule);
		line(s, "Clock", f.clock == null ? "not read" : clock(f.clock));
		line(s, "Clock drift", f.drift == null ? "-" : f.drift + (f.measuringDrift ? ", measuring" : ""));
		line(s, "Factory test", f.factoryTest == null ? "-" : Text.factoryTestSummary(f.factoryTest));
		return s.toString().trim();
	}

	/** The nine flags, each named if set: "sensing, RTC set, SD card in". */
	static String status(DeviceStatus st) {
		StringBuilder s = new StringBuilder();
		flag(s, st.docked, "docked");
		flag(s, st.sensing, "sensing");
		flag(s, st.rtcSet, "RTC set");
		flag(s, st.sdLogging, "SD logging");
		flag(s, st.streaming, "streaming");
		flag(s, st.sdPresent, "SD card in");
		flag(s, st.sdError, "SD error");
		flag(s, st.redLedOn, "red LED on");
		if (st.usbPluggedIn != null) {
			flag(s, st.usbPluggedIn, "USB plugged in");
		}
		return s.length() == 0 ? "none set" : s.toString();
	}

	/** The device's clock in this host's local time, and its difference from this host's with the round trip. */
	static String clock(ClockDrift.Reading r) {
		return new SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS", Locale.ROOT).format(new Date((long) r.deviceMs)) + ", "
				+ Text.difference(r.offsetMs()) + " from this phone's (round trip " + Text.number(r.roundTripMs, 0) + " ms)";
	}

	/** The charger's status byte, as the Java driver names it. */
	static String charger(int status) {
		switch (status) {
		case 0xC0:
			return "suspended";
		case 0x40:
			return "fully charged";
		case 0x80:
			return "charging";
		case 0x00:
			return "bad battery";
		default:
			return String.format(Locale.ROOT, "0x%02X", status);
		}
	}

	/** What the firmware answered when asked whether it has something: yes, no, or not asked yet. */
	static String asked(Boolean answer) {
		return answer == null ? "not asked yet" : answer ? "yes" : "no";
	}

	private static void flag(StringBuilder s, boolean set, String name) {
		if (set) {
			s.append(s.length() == 0 ? "" : ", ").append(name);
		}
	}

	private static void line(StringBuilder s, String name, String value) {
		s.append(String.format(Locale.ROOT, "%-20s%s%n", name, value));
	}
}
