package com.shimmerresearch.logandstream;

import java.io.File;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

import com.sun.jna.Library;
import com.sun.jna.Native;
import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * The C ABI, as declared in include/shimmer_logandstream.h, mapped one to one. uint32_t is int,
 * uint64_t is long; a protocol, and an SD data file's reader, is an opaque Pointer. Strings from the core are read as UTF-8 from
 * the returned pointers; the one string passed in (link_lost's reason) is encoded as UTF-8 by JNA.
 */
interface NativeLibrary extends Library {

	String LIBRARY = "shimmer_logandstream";

	int shimmer_logandstream_abi_version();

	String shimmer_logandstream_version();

	Pointer shimmer_logandstream_new();

	void shimmer_logandstream_free(Pointer protocol);

	int shimmer_logandstream_connect(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_logandstream_receive(Pointer protocol, byte[] data, int len, long monotonicMs, long wallMs);

	int shimmer_logandstream_tick(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_logandstream_start_streaming(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_logandstream_stop_streaming(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_logandstream_start_data_rate_test(Pointer protocol, int durationMs, long monotonicMs,
			long wallMs);

	int shimmer_logandstream_set_sampling_rate(Pointer protocol, double rateHz, long monotonicMs, long wallMs);

	int shimmer_logandstream_read_battery(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_logandstream_read_status(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_logandstream_link_lost(Pointer protocol, String reason, long monotonicMs, long wallMs);

	int shimmer_logandstream_state(Pointer protocol);

	long shimmer_logandstream_next_deadline(Pointer protocol);

	double shimmer_logandstream_sampling_rate(Pointer protocol);

	int shimmer_logandstream_channel_count(Pointer protocol);

	Pointer shimmer_logandstream_channel_name(Pointer protocol, int i);

	Pointer shimmer_logandstream_channel_units(Pointer protocol, int i);

	int shimmer_logandstream_channel_format(Pointer protocol, int i);

	Pointer shimmer_logandstream_next_write(Pointer protocol, IntByReference len);

	int shimmer_logandstream_next_event(Pointer protocol);

	int shimmer_logandstream_event_state(Pointer protocol);

	Pointer shimmer_logandstream_event_text(Pointer protocol);

	Pointer shimmer_logandstream_event_values(Pointer protocol, IntByReference count);

	Pointer shimmer_logandstream_event_packet(Pointer protocol, IntByReference len);

	// Configuration bytes from the host (ABI 6)

	int shimmer_logandstream_write_configuration(Pointer protocol, byte[] data, int len, long monotonicMs,
			long wallMs);

	Pointer shimmer_logandstream_configuration(Pointer protocol, IntByReference len);

	int shimmer_logandstream_device(Pointer protocol, int item);

	// SD data files (ABI 3)

	Pointer shimmer_logandstream_sd_data_file_new();

	void shimmer_logandstream_sd_data_file_free(Pointer file);

	int shimmer_logandstream_sd_data_file_receive(Pointer file, byte[] data, int len);

	int shimmer_logandstream_sd_data_file_finish(Pointer file);

	double shimmer_logandstream_sd_data_file_sampling_rate(Pointer file);

	int shimmer_logandstream_sd_data_file_records(Pointer file);

	int shimmer_logandstream_sd_data_file_dropped_records(Pointer file);

	int shimmer_logandstream_sd_data_file_channel_count(Pointer file);

	Pointer shimmer_logandstream_sd_data_file_channel_name(Pointer file, int i);

	Pointer shimmer_logandstream_sd_data_file_channel_units(Pointer file, int i);

	int shimmer_logandstream_sd_data_file_channel_format(Pointer file, int i);

	int shimmer_logandstream_sd_data_file_next_event(Pointer file);

	Pointer shimmer_logandstream_sd_data_file_event_text(Pointer file);

	Pointer shimmer_logandstream_sd_data_file_event_values(Pointer file, IntByReference count);

	Pointer shimmer_logandstream_sd_data_file_event_packet(Pointer file, IntByReference len);

	int ABI_VERSION = 6;

	int OK = 0;
	int ERROR_ARGUMENT = -1;
	int ERROR_INTERNAL = -2;

	int EVENT_NONE = 0;
	int EVENT_STATE_CHANGED = 1;
	int EVENT_INITIALISED = 2;
	int EVENT_SAMPLE = 3;
	int EVENT_ERROR = 4;
	int EVENT_DISCARDED = 5;
	int EVENT_LINK_LOST = 6;
	int EVENT_DATA_RATE_PROGRESS = 7;
	int EVENT_DATA_RATE_RESULT = 8;
	int EVENT_CONFIGURATION_RESULT = 9;
	int EVENT_BATTERY = 10;
	int EVENT_STATUS = 11;

	int DEVICE_HARDWARE_VERSION = 1;
	int DEVICE_FIRMWARE_IDENTIFIER = 2;
	int DEVICE_FIRMWARE_MAJOR = 3;
	int DEVICE_FIRMWARE_MINOR = 4;
	int DEVICE_FIRMWARE_INTERNAL = 5;
	int DEVICE_EXPANSION_BOARD_ID = 6;
	int DEVICE_EXPANSION_BOARD_REVISION = 7;
	int DEVICE_EXPANSION_BOARD_SPECIAL = 8;

	/**
	 * The library, loaded once. Looked for, in order: where SHIMMER_LOGANDSTREAM_LIBRARY says (the file,
	 * or a directory holding it); where JNA looks (jna.library.path, then this jar's platform
	 * folder); and, when these classes are a checkout's build output rather than a jar (an IDE),
	 * that checkout's release build (target/release), as the Python binding does.
	 */
	final class Holder {
		// Before LIB: static fields are set in the order they are written.
		private static final Map<String, Object> OPTIONS = Collections.<String, Object>singletonMap(
				Library.OPTION_STRING_ENCODING, "UTF-8");

		static final NativeLibrary LIB = load();

		private static NativeLibrary load() {
			NativeLibrary lib = null;
			List<String> tried = new ArrayList<String>();
			String override = System.getenv("SHIMMER_LOGANDSTREAM_LIBRARY");
			if (override != null && !override.isEmpty()) {
				File f = new File(override);
				lib = loadFrom(f.isDirectory() ? new File(f, fileName()) : f, tried);
			} else {
				try {
					lib = Native.load(LIBRARY, NativeLibrary.class, OPTIONS);
				} catch (UnsatisfiedLinkError e) {
					tried.add("jna.library.path and this jar (" + e.getMessage() + ")");
					File checkout = checkoutBuild();
					if (checkout != null) {
						lib = loadFrom(checkout, tried);
					}
				}
			}
			if (lib == null) {
				throw new UnsatisfiedLinkError("the shimmer-logandstream library (" + LIBRARY + ") was not found for "
						+ com.sun.jna.Platform.RESOURCE_PREFIX + ": build it with 'cargo build --release', and set"
						+ " SHIMMER_LOGANDSTREAM_LIBRARY or jna.library.path to target/release, or use a jar that carries"
						+ " it. Tried: " + tried);
			}
			int abi = lib.shimmer_logandstream_abi_version();
			if (abi != ABI_VERSION) {
				throw new UnsatisfiedLinkError("the shimmer-logandstream library has ABI version " + abi
						+ ", this binding needs " + ABI_VERSION);
			}
			return lib;
		}

		private static NativeLibrary loadFrom(File file, List<String> tried) {
			if (!file.isFile()) {
				tried.add(file + " (no such file)");
				return null;
			}
			try {
				return Native.load(file.getAbsolutePath(), NativeLibrary.class, OPTIONS);
			} catch (UnsatisfiedLinkError e) {
				tried.add(file + " (" + e.getMessage() + ")");
				return null;
			}
		}

		/** The library's file name on this platform, e.g. shimmer_logandstream.dll. */
		private static String fileName() {
			return System.mapLibraryName(LIBRARY);
		}

		/**
		 * The release build of the checkout these classes were compiled in (an IDE's output folder,
		 * e.g. bindings/java/bin/main), found by walking up from it; null for a jar or if none.
		 */
		private static File checkoutBuild() {
			try {
				File dir = new File(NativeLibrary.class.getProtectionDomain().getCodeSource().getLocation().toURI());
				for (int up = 0; dir != null && dir.isDirectory() && up < 8; up++, dir = dir.getParentFile()) {
					File candidate = new File(dir, "target" + File.separator + "release" + File.separator + fileName());
					if (candidate.isFile()) {
						return candidate;
					}
				}
			} catch (Exception | LinkageError e) {
				// No code source (an unusual class loader): nothing to walk up from.
			}
			return null;
		}
	}
}
