package com.shimmerresearch.logandstream.capture;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/** One line of the event log: what a device reported or the app did, with the time and the device. */
final class LogEntry {

	enum Level {
		INFO, WARNING, ERROR
	}

	/** In ms since the Unix epoch. */
	final long timeMs;
	final String device;
	final Level level;
	final String message;

	LogEntry(long timeMs, String device, Level level, String message) {
		this.timeMs = timeMs;
		this.device = device;
		this.level = level;
		this.message = message;
	}

	/** {@code hh:mm:ss.mmm  device  text}, in this host's local time, as shown and saved. */
	String line() {
		return new SimpleDateFormat("HH:mm:ss.SSS", Locale.ROOT).format(new Date(timeMs)) + "  "
				+ (device.isEmpty() ? "-" : device) + "  "
				+ (level == Level.ERROR ? "ERROR " : level == Level.WARNING ? "WARN  " : "") + message;
	}
}
