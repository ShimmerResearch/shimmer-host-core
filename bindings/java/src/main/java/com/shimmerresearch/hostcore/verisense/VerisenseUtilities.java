package com.shimmerresearch.hostcore.verisense;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * What a host does around a Verisense (C ABI 23), named by the shimmer-host-core library so that
 * every host does it the same: finding a unit by its advertised name, {@code <prefix>-<passkey
 * ID>-<ID>} ({@link #parseAdvertisedName}, {@link #buildAdvertisedName}, {@link #macIdFromName});
 * pairing ({@link #pairingPin}, {@link #defaultPasskeyForId}); naming what it syncs, which stays the
 * host's to write (the file names by the time the host passes, in ms since 1970 written as UTC: pass
 * the device's clock to name them by local time; {@link #sensorFolderSegments} and the folders under
 * a sensor's; a duplicate's " (n)"; {@link #deviceFileTag}); what a charger status means
 * ({@link #chargerStatusText}); and a firmware version written ({@link #firmwareVersionText}).
 * <p>
 * Where the library refuses, IllegalArgumentException says why, in the library's words. A string
 * that is null, or a number out of its field's range, is IllegalArgumentException too.
 */
public final class VerisenseUtilities {

	/** The folder under a sensor's that holds its synced binary files. */
	public static final String BINARY_FILES = "BinaryFiles";
	/** The folder under a sensor's that holds its calibration CSV files. */
	public static final String CALIBRATION_PARAMETERS = "CalibrationParameters";
	/** The folder under a sensor's that holds the calibration blobs read from it. */
	public static final String SENSOR_CALIBRATION = "SensorCalibration";

	/** An advertised name's three parts. */
	public static final class AdvertisedName {
		/** What comes before the passkey ID, dashes and all ("Verisense", "My-Trial"). */
		public final String prefix;
		/** The passkey ID ("01" stands for {@link #defaultPasskeyForId}'s passkey). */
		public final String passkeyId;
		/** The unit's ID ("2107150342A9"). */
		public final String uniqueId;

		AdvertisedName(String prefix, String passkeyId, String uniqueId) {
			this.prefix = prefix;
			this.passkeyId = passkeyId;
			this.uniqueId = uniqueId;
		}

		@Override
		public String toString() {
			return prefix + "-" + passkeyId + "-" + uniqueId;
		}
	}

	private VerisenseUtilities() {
	}

	/**
	 * The six-digit PIN a unit with no passkey set pairs with, from its ID: trimmed, a leading
	 * "Verisense-" dropped.
	 *
	 * @throws IllegalArgumentException unless at least 8 hex digits are left
	 */
	public static String pairingPin(String uniqueId) {
		required(uniqueId, "a unique ID");
		return given("a unique ID", (lib, m) -> lib.shimmer_host_core_verisense_pairing_pin(m, uniqueId));
	}

	/** The fixed passkey a passkey ID stands for: "123456" for "01"; null for any other, which has none. */
	public static String defaultPasskeyForId(String passkeyId) {
		required(passkeyId, "a passkey ID");
		return text(NativeLibrary.Holder.LIB.shimmer_host_core_verisense_default_passkey(passkeyId));
	}

	/**
	 * An advertised name's parts, the prefix keeping its dashes; null for a name that is not one (fewer
	 * than three parts, or one empty: a name without a passkey ID is not split).
	 */
	public static AdvertisedName parseAdvertisedName(String name) {
		required(name, "a name");
		String[] parts = new String[3];
		for (int i = 0; i < parts.length; i++) {
			int part = i;
			parts[i] = maybe((lib, m) -> lib.shimmer_host_core_verisense_advertised_name_part(m, name, part));
			if (parts[i] == null) {
				return null;
			}
		}
		return new AdvertisedName(parts[0], parts[1], parts[2]);
	}

	/** The advertised name of its parts, each trimmed, joined by dashes; null where any is empty. */
	public static String buildAdvertisedName(String prefix, String passkeyId, String uniqueId) {
		required(prefix, "a prefix");
		required(passkeyId, "a passkey ID");
		required(uniqueId, "a unique ID");
		return maybe((lib, m) -> lib.shimmer_host_core_verisense_build_advertised_name(m, prefix, passkeyId,
				uniqueId));
	}

	/**
	 * The MAC ID at the end of an advertised name: the last four hex digits of its last part, upper
	 * case; null where it has fewer.
	 */
	public static String macIdFromName(String name) {
		required(name, "a name");
		return maybe((lib, m) -> lib.shimmer_host_core_verisense_mac_id_from_name(m, name));
	}

	/**
	 * The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or a
	 * name, upper case; empty where it holds fewer.
	 */
	public static String deviceFileTag(String idOrName) {
		required(idOrName, "an ID or a name");
		return given("an ID or a name", (lib, m) -> lib.shimmer_host_core_verisense_device_file_tag(m, idOrName));
	}

	/**
	 * A synced binary file's name, yyMMdd_HHmmss_00000.bin: when it was synced, and its first
	 * payload's index (0 to 65535).
	 */
	public static String uploadBinaryFileName(long uploadTimeMs, int firstPayloadIndex) {
		return given("a first payload index of " + firstPayloadIndex + " (0 to 65535)",
				(lib, m) -> lib.shimmer_host_core_verisense_binary_file_name(m, uploadTimeMs, firstPayloadIndex));
	}

	/**
	 * A calibration blob's name, yyMMdd_HHmmss_XXXX.calib: when it was read, and its CRC (0 to 65535,
	 * {@link VerisenseCalibration#crc}).
	 */
	public static String calibrationFileName(long readTimeMs, int calibrationCrc) {
		return given("a CRC of " + calibrationCrc + " (0 to 65535)",
				(lib, m) -> lib.shimmer_host_core_verisense_calibration_file_name(m, readTimeMs, calibrationCrc));
	}

	/**
	 * A parsed CSV file's name, yyMMdd_HHmmss_&lt;source&gt;_00000.csv: when its data starts, what it
	 * holds (trimmed), and its first payload's index (0 to 65535).
	 *
	 * @throws IllegalArgumentException for a source empty once trimmed
	 */
	public static String parsedCsvFileName(long startTimeMs, String dataSource, int firstPayloadIndex) {
		required(dataSource, "a data source");
		return given("a first payload index of " + firstPayloadIndex + " (0 to 65535)",
				(lib, m) -> lib.shimmer_host_core_verisense_parsed_csv_file_name(m, startTimeMs, dataSource,
						firstPayloadIndex));
	}

	/**
	 * The three folders a sensor's files go in, each trimmed: the trial's, the participant's and the
	 * sensor's, with {@link #BINARY_FILES}, {@link #CALIBRATION_PARAMETERS} and
	 * {@link #SENSOR_CALIBRATION} under the sensor's.
	 *
	 * @throws IllegalArgumentException where any is empty, "." or "..", or holds a slash or a backslash
	 */
	public static List<String> sensorFolderSegments(String trialId, String participantId, String sensorUniqueId) {
		required(trialId, "a trial ID");
		required(participantId, "a participant ID");
		required(sensorUniqueId, "a sensor ID");
		List<String> segments = new ArrayList<String>(3);
		for (int i = 0; i < 3; i++) {
			int folder = i;
			segments.add(given("the IDs", (lib, m) -> lib.shimmer_host_core_verisense_sensor_folder(m, trialId,
					participantId, sensorUniqueId, folder)));
		}
		return Collections.unmodifiableList(segments);
	}

	/**
	 * A file's name as its duplicate {@code duplicateIndex}: " (n)" before its extension.
	 *
	 * @throws IllegalArgumentException for an index under 2
	 */
	public static String applyDuplicateSuffix(String fileName, int duplicateIndex) {
		required(fileName, "a file name");
		return given("a duplicate index of " + duplicateIndex,
				(lib, m) -> lib.shimmer_host_core_verisense_duplicate_file_name(m, fileName, duplicateIndex));
	}

	/**
	 * The first of {@code fileName} and its duplicates from " (2)" up that is none of the names
	 * already there.
	 */
	public static String nextAvailableDuplicateFileName(String fileName, Collection<String> existing) {
		required(fileName, "a file name");
		// The names, each UTF-8 and ended by a NUL, one after another.
		ByteArrayOutputStream names = new ByteArrayOutputStream();
		for (String name : existing) {
			required(name, "an existing name");
			byte[] bytes = name.getBytes(StandardCharsets.UTF_8);
			names.write(bytes, 0, bytes.length);
			names.write(0);
		}
		byte[] bytes = names.toByteArray();
		return given("the existing names", (lib, m) -> lib.shimmer_host_core_verisense_next_available_file_name(m,
				fileName, bytes.length == 0 ? null : bytes, bytes.length));
	}

	/**
	 * What a charger status value (0 to 7, bits 1-3 of the status's charger byte) means on the charger
	 * of the board of this hardware version (major and minor 0 to 255, internal 0 to 65535): "Not read
	 * yet" for 7, "Unknown" for a value its chip does not give or a board whose chip is not known.
	 */
	public static String chargerStatusText(int hardwareMajor, int hardwareMinor, int hardwareInternal,
			int statusValue) {
		String text = text(NativeLibrary.Holder.LIB.shimmer_host_core_verisense_charger_status_text(hardwareMajor,
				hardwareMinor, hardwareInternal, statusValue));
		if (text == null) {
			throw new IllegalArgumentException("the shimmer-host-core library cannot take hardware " + hardwareMajor
					+ "." + hardwareMinor + "." + hardwareInternal + " with a status value of " + statusValue);
		}
		return text;
	}

	/**
	 * A firmware version written major.minor.internal, each unpadded ("2.1.3"): major and minor 0 to
	 * 255, internal 0 to 65535.
	 */
	public static String firmwareVersionText(int major, int minor, int internal) {
		return given("a firmware version of " + major + "." + minor + "." + internal,
				(lib, m) -> lib.shimmer_host_core_verisense_firmware_version_text(m, major, minor, internal));
	}

	// --- Internals ---------------------------------------------------------------------------------

	/** One utility call on a Verisense's messages, which keep its text. */
	private interface Call {
		Pointer make(NativeLibrary lib, Pointer messages);
	}

	/**
	 * A call's text, made on messages of its own and copied. Where it gave none: the library's
	 * refusal, thrown with its reason; else an argument it cannot take, thrown as {@code what}.
	 */
	private static String given(String what, Call call) {
		String text = maybe(call);
		if (text == null) {
			throw new IllegalArgumentException("the shimmer-host-core library cannot take " + what);
		}
		return text;
	}

	/** As {@link #given}, but null where the call gave no text and the library refused nothing. */
	private static String maybe(Call call) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		Pointer m = lib.shimmer_host_core_verisense_new();
		try {
			String text = text(call.make(lib, m));
			if (text == null) {
				String refusal = text(lib.shimmer_host_core_verisense_refusal(m));
				if (refusal != null && !refusal.isEmpty()) {
					throw new IllegalArgumentException(refusal);
				}
			}
			return text;
		} finally {
			lib.shimmer_host_core_verisense_free(m);
		}
	}

	private static void required(String text, String what) {
		if (text == null) {
			throw new IllegalArgumentException(what + " is required, not null");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
