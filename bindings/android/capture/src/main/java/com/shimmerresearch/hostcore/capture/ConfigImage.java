package com.shimmerresearch.hostcore.capture;

import java.util.ArrayList;
import java.util.List;

import com.shimmerresearch.hostcore.logandstream.RewrittenRange;

/**
 * The configuration image's rules (bindings/CAPTURE.md, "The configuration"): what a read of the
 * configuration from the device found against the copy the app held, the name a saved image takes,
 * why a file is not an image for this sensor, and what a write's read-back says. No window and no
 * platform in it: the same class in the desktop app and the Android app.
 */
final class ConfigImage {

	/** A verdict's tone: all well, something to look at, or a failure. */
	enum Tone {
		OK, WARN, ERR
	}

	/** What a comparison found: its tone, the offsets of the bytes that differ, and the words for it. */
	static final class Verdict {
		final Tone tone;
		final List<Integer> differ;
		final String text;

		Verdict(Tone tone, List<Integer> differ, String text) {
			this.tone = tone;
			this.differ = differ;
			this.text = text;
		}

		/** The text as a log line: "WARN " or "ERROR " before any but an OK one. */
		String line() {
			return (tone == Tone.OK ? "" : tone == Tone.WARN ? "WARN " : "ERROR ") + text;
		}
	}

	private ConfigImage() {
	}

	/**
	 * What Read from device asks before it reads, where the edit has unsaved changes, which the read
	 * replaces; null where there are none, and nothing is asked.
	 */
	static String readQuestion(int unsaved) {
		return unsaved <= 0 ? null
				: "Read from the device replaces your " + unsaved
						+ " unsaved configuration edit(s) with what the sensor holds now. Read it?";
	}

	/** What the log says when the answer to {@link #readQuestion} was no. */
	static final String READ_CANCELLED = "reading the configuration from the device was cancelled; the edits are kept";

	/**
	 * Compares {@code read}, the configuration read from the device now, with {@code held}, the copy
	 * the app held before the read, and says which bytes differ: the first eight offsets, and how many
	 * more.
	 */
	static Verdict read(byte[] held, byte[] read) {
		String head = "Read from the device:";
		if (read.length != held.length) {
			return new Verdict(Tone.ERR, new ArrayList<Integer>(),
					head + " read " + read.length + " bytes, the app held " + held.length + "; not compared.");
		}
		List<Integer> differ = new ArrayList<Integer>();
		for (int i = 0; i < held.length; i++) {
			if (held[i] != read[i]) {
				differ.add(i);
			}
		}
		if (differ.isEmpty()) {
			return new Verdict(Tone.OK, differ, head + " all " + held.length + " bytes are what the app held.");
		}
		StringBuilder shown = new StringBuilder();
		for (int i = 0; i < Math.min(8, differ.size()); i++) {
			shown.append(i == 0 ? "" : ", ").append(differ.get(i));
		}
		String more = differ.size() > 8 ? " and " + (differ.size() - 8) + " more" : "";
		String n = differ.size() == 1 ? "1 byte differs" : differ.size() + " bytes differ";
		return new Verdict(Tone.WARN, differ,
				head + " " + n + " from what the app held (at " + shown + more + "); the app now holds the device's.");
	}

	/**
	 * A configuration image's file name, from the name a recording started at the same moment would
	 * take: {@code Shimmer3R_2F31_20261103_142501.csv} gives {@code Shimmer3R_2F31_config_20261103_142501.bin}.
	 */
	static String name(String recordingName) {
		return recordingName.replaceAll("_(\\d{8}_\\d{6})\\.csv$", "_config_$1.bin");
	}

	/**
	 * Why a file cannot be the working configuration image, or null if it can: a configuration is the
	 * device's own length, and a file of another length is not one for this sensor.
	 */
	static String problem(int fileBytes, int deviceBytes) {
		if (fileBytes == deviceBytes) {
			return null;
		}
		return "this file holds " + fileBytes + " byte(s), and this sensor's configuration is " + deviceBytes
				+ ": it is not a configuration image for this sensor";
	}

	/** What the log says of an image saved: it is the edit, not what the sensor holds. */
	static String savedLine(String name, int bytes) {
		return "the working configuration image saved as " + name + " (" + bytes + " bytes, as edited, not as the sensor holds it)";
	}

	/** What the log says of an image loaded in place of the edit. */
	static String loadedLine(String name, int bytes, int differ) {
		return name + ": " + bytes + " bytes loaded as the working image; " + differ
				+ " differ from the sensor's. Nothing is written until Write";
	}

	/** What Write asks before it writes an image loaded from a file. */
	static String writeQuestion(String name, int differ) {
		return "The configuration was loaded from " + name + ", and " + differ
				+ " byte(s) of it differ from what the sensor holds. Write it to the sensor?";
	}

	/** The library's rewritten ranges as {@link #readBack} takes them: each one's start, length and mask. */
	static int[][] ranges(List<RewrittenRange> rewritten) {
		int[][] out = new int[rewritten.size()][];
		for (int i = 0; i < out.length; i++) {
			RewrittenRange r = rewritten.get(i);
			out[i] = new int[] { r.start, r.length, r.mask };
		}
		return out;
	}

	/**
	 * What a configuration write's read-back says: the bytes read back against the bytes written,
	 * apart from those the firmware rewrites on purpose, which the library lists
	 * ({@code getConfigRewrittenRanges}: the Bluetooth MAC and the SD configuration-file flag's bit;
	 * C ABI 34 over Bluetooth, 36 over the dock). A different length is a failure. Given no ranges,
	 * every byte must match.
	 *
	 * @param rewritten each range's start, length and mask (the bits of each byte that are the firmware's)
	 */
	static Verdict readBack(byte[] written, byte[] readBack, int[][] rewritten) {
		if (written.length != readBack.length) {
			return new Verdict(Tone.ERR, new ArrayList<Integer>(), "Not verified: the configuration read back is "
					+ readBack.length + " byte(s) and what was written is " + written.length + ".");
		}
		List<Integer> differing = new ArrayList<Integer>();
		for (int i = 0; i < written.length; i++) {
			// The bits of this byte that must match: all, but the firmware's own.
			int compared = 0xFF;
			for (int[] r : rewritten) {
				if (i >= r[0] && i < r[0] + r[1]) {
					compared = ~r[2] & 0xFF;
					break;
				}
			}
			if (((written[i] ^ readBack[i]) & compared) != 0) {
				differing.add(i);
			}
		}
		if (differing.isEmpty()) {
			return new Verdict(Tone.OK, differing, "Verified: the configuration read back matches what was written, apart from "
					+ "the bytes the firmware rewrites (the MAC address and the configuration-file flag).");
		}
		int first = differing.get(0);
		return new Verdict(Tone.ERR, differing,
				differing.size() + " byte" + (differing.size() == 1 ? "" : "s") + " read back differently from what was written "
						+ "(first at offset " + first + ", 0x" + Integer.toHexString(first).toUpperCase(java.util.Locale.ROOT)
						+ "). The sensor may have corrected them, or the write may not have taken; read the configuration "
						+ "again to see its own.");
	}
}
