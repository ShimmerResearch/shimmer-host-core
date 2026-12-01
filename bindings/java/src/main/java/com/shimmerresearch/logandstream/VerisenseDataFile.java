package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;

/**
 * A binary file a Verisense logged and a host synced (a {@code .bin}, whole), read by the
 * shimmer-logandstream library as ASM_PC's file parser reads it: the same implementation every
 * platform uses, here through its C ABI. {@link #read} reads one file alone; {@link #recoverRtc}
 * reads one device's files together, with ASM_PC's RTC recovery.
 * <p>
 * {@link #payloads} are those read, in order, each with its fields and its blocks; {@link #problems}
 * what could not be read, or is warned of, each a record of fields whose "kind" is CUT_SHORT, ERASED,
 * CRC, UNSUPPORTED_DESIGN, UNREADABLE, NOT_DECODED, LIGHT_RATE, CLOCK_NOT_RECOVERED or
 * HUB_PPG_COLUMNS (a warning, with its text). A file is always read: what cannot be is a problem.
 */
public final class VerisenseDataFile {

	/**
	 * A payload of the file: its {@link #fields} ("offset" in the file, its header's "index", "length",
	 * "design", firmware and board, "reset_reason", "reset_counter", "first_index_after_reset"; on a
	 * Pulse+ from revision 9 from firmware v2.02.000 "ppg_fw_control", 1 where the firmware ran the
	 * PPG itself, and then "ppg_led_green_ma", "ppg_led_ir_ma" and "ppg_led_red_ma"; and
	 * "ppg_both_pds", 1 where its PPG blocks hold both photodiodes of each colour; its
	 * footer's "temperature_raw", "temperature_c" and "battery_mv"; "start_time_ms" and "end_time_ms"
	 * on the real-world clock; from payload design v10 "uc_start_time_ms", "uc_end_time_ms",
	 * "rwc_offset_ms" and "clock_set"; and "restart", CONFIGURATION_CHANGED, RESET or
	 * MIDDAY_OR_MIDNIGHT, where the parser starts afresh), and its {@link #blocks}, decoded on the
	 * real-world clock.
	 */
	public static final class Payload {
		public final VerisensePayload.Record fields;
		public final List<VerisenseDataBlock> blocks;

		Payload(VerisensePayload.Record fields, List<VerisenseDataBlock> blocks) {
			this.fields = fields;
			this.blocks = blocks;
		}
	}

	public final List<Payload> payloads;
	public final List<VerisensePayload.Record> problems;

	private VerisenseDataFile(List<Payload> payloads, List<VerisensePayload.Record> problems) {
		this.payloads = payloads;
		this.problems = problems;
	}

	/** Reads one file, alone. */
	public static VerisenseDataFile read(byte[] file) {
		return read(file, null);
	}

	/**
	 * Reads one file, alone, its inertial sensors' samples calibrated with the device's blob: each with
	 * the blob's block at the range it is at, and with its default where the blob has none (null: the
	 * defaults). Which blob a file was recorded against (its payloads' calibration CRC) is the host's to
	 * match.
	 */
	public static VerisenseDataFile read(byte[] file, VerisenseCalibration calibration) {
		return readAll(Collections.singletonList(file), false, calibration).get(0);
	}

	/**
	 * Reads one device's files together, in order, with ASM_PC's RTC recovery: the payloads a device
	 * stored before its clock was set take their real-world time from the next payload of the same
	 * boot with it set, and those that cannot are each a CLOCK_NOT_RECOVERED problem.
	 */
	public static List<VerisenseDataFile> recoverRtc(List<byte[]> files) {
		return recoverRtc(files, null);
	}

	/** As {@link #recoverRtc(List)}, each file calibrated as {@link #read(byte[], VerisenseCalibration)} reads one. */
	public static List<VerisenseDataFile> recoverRtc(List<byte[]> files, VerisenseCalibration calibration) {
		return readAll(files, true, calibration);
	}

	private static List<VerisenseDataFile> readAll(List<byte[]> files, boolean recover, VerisenseCalibration calibration) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		Pointer f = lib.shimmer_logandstream_verisense_files_new();
		try {
			if (calibration != null) {
				check(lib.shimmer_logandstream_verisense_files_set_calibration(f, calibration.calibration()));
			}
			for (byte[] file : files) {
				check(lib.shimmer_logandstream_verisense_files_read(f, file, file.length));
			}
			if (recover) {
				check(lib.shimmer_logandstream_verisense_files_recover_rtc(f));
			}
			List<VerisenseDataFile> read = new ArrayList<VerisenseDataFile>(files.size());
			for (int i = 0; i < lib.shimmer_logandstream_verisense_files_count(f); i++) {
				read.add(file(lib, f, i));
			}
			return Collections.unmodifiableList(read);
		} finally {
			lib.shimmer_logandstream_verisense_files_free(f);
		}
	}

	private static VerisenseDataFile file(NativeLibrary lib, Pointer f, int i) {
		int count = lib.shimmer_logandstream_verisense_files_payload_count(f, i);
		List<Payload> payloads = new ArrayList<Payload>(count);
		for (int p = 0; p < count; p++) {
			LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
			int n = lib.shimmer_logandstream_verisense_files_payload_field_count(f, i, p);
			for (int k = 0; k < n; k++) {
				String text = text(lib.shimmer_logandstream_verisense_files_payload_field_text(f, i, p, k));
				fields.put(text(lib.shimmer_logandstream_verisense_files_payload_field_key(f, i, p, k)),
						text != null ? text
								: (Object) lib.shimmer_logandstream_verisense_files_payload_field_number(f, i, p, k));
			}
			int blockCount = lib.shimmer_logandstream_verisense_files_block_count(f, i, p);
			List<VerisenseDataBlock> blocks = new ArrayList<VerisenseDataBlock>(blockCount);
			for (int b = 0; b < blockCount; b++) {
				blocks.add(VerisenseDataBlock.read(lib, lib.shimmer_logandstream_verisense_files_block(f, i, p, b)));
			}
			payloads.add(new Payload(VerisensePayload.record(fields), Collections.unmodifiableList(blocks)));
		}
		int problemCount = lib.shimmer_logandstream_verisense_files_problem_count(f, i);
		List<VerisensePayload.Record> problems = new ArrayList<VerisensePayload.Record>(problemCount);
		for (int k = 0; k < problemCount; k++) {
			LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
			int n = lib.shimmer_logandstream_verisense_files_problem_field_count(f, i, k);
			for (int j = 0; j < n; j++) {
				String text = text(lib.shimmer_logandstream_verisense_files_problem_field_text(f, i, k, j));
				fields.put(text(lib.shimmer_logandstream_verisense_files_problem_field_key(f, i, k, j)),
						text != null ? text
								: (Object) lib.shimmer_logandstream_verisense_files_problem_field_number(f, i, k, j));
			}
			problems.add(VerisensePayload.record(fields));
		}
		return new VerisenseDataFile(Collections.unmodifiableList(payloads), Collections.unmodifiableList(problems));
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-logandstream library failed internally");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
