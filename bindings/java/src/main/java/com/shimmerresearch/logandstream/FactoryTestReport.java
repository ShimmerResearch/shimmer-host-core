package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;

/**
 * A Shimmer3's or Shimmer3R's factory test report, read test by test by the shimmer-logandstream
 * library from the text the firmware printed: a {@link Event.Type#FACTORY_TEST_RESULT}'s
 * {@link Event#message}, whole or cut short. Nothing is refused, and text that is no report reads as
 * a report not started.
 * <p>
 * Its results are records of named fields, as a {@link VerisensePayload}'s are: an enum's value is
 * text, its name in capitals, a flag is 1 or 0, and a value the report did not print is not there.
 * {@link #getFields()} is the report: started and complete; board (SHIMMER3R, SHIMMER3 or
 * VERISENSE); firmware, date, time_utc, temperature_low_c and temperature_high_c; model_name and
 * model_sr_revision; the MCU's lines (mac_id, device_id, revision_id, unique_id, last_reset_reason,
 * lse_drive, stack_high_water, stack_size) and its I/O status (docked, bt_connected,
 * button_pressed, usb_connected); the Overall Result line's verdict (PASS or FAIL); always
 * failure_mask (as printed), failure_mask_meant (the mask the firmware meant, a Shimmer3R's SD card
 * failure taken out of the tests it does not name) and failed_by_print_order; then the report's own
 * values (charging_status, sd_manufacturer, sd_size_gb, bt_module_version, ...).
 * {@link #getTests()} are its tests in the order printed, and {@link #getFailed()} the tests the
 * meant mask names. A Verisense's report ({@link #parseVerisense}) is read into the same shape.
 */
public final class FactoryTestReport {

	/** One test as the report printed it. */
	public static final class TestResult {
		private final VerisensePayload.Record mFields;

		TestResult(VerisensePayload.Record fields) {
			mFields = fields;
		}

		/** The number printed, S3R_TEST_00nn; null where the line printed none, as a Shimmer3's do. */
		public Integer getNumber() {
			return mFields.has("number") ? (int) mFields.number("number") : null;
		}

		/** The test ("VREF", "SD_CARD", ...); null for one the reader does not know. */
		public String getTest() {
			return mFields.has("test") ? mFields.text("test") : null;
		}

		/** PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING. */
		public String getVerdict() {
			return mFields.text("verdict");
		}

		/** Its text: the line after its number, then each line printed under it. */
		public List<String> getDetail() {
			String detail = mFields.text("detail");
			return detail.isEmpty() ? Collections.<String>emptyList() : Collections.unmodifiableList(Arrays.asList(detail.split("\n", -1)));
		}

		/**
		 * Every field: number, test, verdict and detail, then the values its lines give (vref_mv,
		 * temperature_c, ...), and for a test the reader does not know each "name = number" it printed,
		 * as printed_name.
		 */
		public VerisensePayload.Record getFields() {
			return mFields;
		}

		@Override
		public String toString() {
			return mFields.toString();
		}
	}

	/** A test that failed, as a bit of the meant mask names it. */
	public static final class FailedTest {
		/** n for bit n - 1 (on a Shimmer3R, S3R_TEST_00nn). */
		public final int number;
		/** The test, as {@link TestResult#getTest()} names it; null where the bit names none. */
		public final String test;

		FailedTest(int number, String test) {
			this.number = number;
			this.test = test;
		}

		@Override
		public String toString() {
			return number + " " + test;
		}
	}

	private final VerisensePayload.Record mFields;
	private final List<TestResult> mTests;
	private final List<FailedTest> mFailed;

	private FactoryTestReport(VerisensePayload.Record fields, List<TestResult> tests, List<FailedTest> failed) {
		mFields = fields;
		mTests = Collections.unmodifiableList(tests);
		mFailed = Collections.unmodifiableList(failed);
	}

	/** Reads a report, or as much of one as the text holds. */
	public static FactoryTestReport parse(String text) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		return read(lib, lib.shimmer_logandstream_factory_test_report_parse(text));
	}

	/**
	 * Reads a Verisense's report, or as much of one as the text holds, into the same records: the report
	 * (started, complete, board VERISENSE, firmware_major/_minor/_internal and numbering, the MCU's and the
	 * model's lines, verdict, failure_mask, and the lines no rule read), its tests (WS_TEST_00nn: VCORE,
	 * LF_CRYSTAL, ... BOOTLOADER), and the tests the mask names.
	 */
	public static FactoryTestReport parseVerisense(String text) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		return read(lib, lib.shimmer_logandstream_verisense_factory_test_report_parse(text));
	}

	private static FactoryTestReport read(NativeLibrary lib, Pointer r) {
		if (r == null) {
			throw new IllegalStateException("the shimmer-logandstream library read no report");
		}
		try {
			int records = lib.shimmer_logandstream_factory_test_report_record_count(r);
			List<TestResult> tests = new ArrayList<TestResult>();
			for (int i = 1; i < records; i++) {
				tests.add(new TestResult(record(lib, r, i)));
			}
			List<FailedTest> failed = new ArrayList<FailedTest>();
			for (int i = 0; i < lib.shimmer_logandstream_factory_test_report_failed_count(r); i++) {
				failed.add(new FailedTest(lib.shimmer_logandstream_factory_test_report_failed_number(r, i),
						text(lib.shimmer_logandstream_factory_test_report_failed_test(r, i))));
			}
			return new FactoryTestReport(record(lib, r, 0), tests, failed);
		} finally {
			lib.shimmer_logandstream_factory_test_report_free(r);
		}
	}

	/** The report's own fields (record 0). */
	public VerisensePayload.Record getFields() {
		return mFields;
	}

	/** Its tests, in the order printed, a test printed again merged into its first. */
	public List<TestResult> getTests() {
		return mTests;
	}

	/** The tests that failed, as the bits of the mask the firmware meant name them. */
	public List<FailedTest> getFailed() {
		return mFailed;
	}

	private static VerisensePayload.Record record(NativeLibrary lib, Pointer r, int record) {
		LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
		int count = lib.shimmer_logandstream_factory_test_report_field_count(r, record);
		for (int i = 0; i < count; i++) {
			String key = text(lib.shimmer_logandstream_factory_test_report_field_key(r, record, i));
			Pointer t = lib.shimmer_logandstream_factory_test_report_field_text(r, record, i);
			fields.put(key, t != null ? (Object) text(t) : (Object) lib.shimmer_logandstream_factory_test_report_field_number(r, record, i));
		}
		return VerisensePayload.record(fields);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
