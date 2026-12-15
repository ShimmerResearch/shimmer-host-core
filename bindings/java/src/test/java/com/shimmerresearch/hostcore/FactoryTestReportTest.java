package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

import org.junit.Test;

/**
 * {@link FactoryTestReport} as a host uses it: the report a {@link Event.Type#FACTORY_TEST_RESULT}
 * carries, read test by test. The report is the one logandstream/factory_test_everything_fail.trace's device
 * printed; every field is replayed by {@link TraceReplayTest}.
 */
public class FactoryTestReportTest {

	/** The report the trace's FACTORY_TEST_RESULT carries. */
	private static String everythingFailed() throws IOException {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		for (String line : Files.readAllLines(new File(dir, "logandstream/factory_test_everything_fail.trace").toPath(),
				StandardCharsets.UTF_8)) {
			if (line.startsWith("event\tfactorytest\t")) {
				return new String(TraceReplayTest.unhex(line.split("\t", -1)[3]), StandardCharsets.UTF_8);
			}
		}
		throw new AssertionError("no factory test result in the trace");
	}

	@Test
	public void aFailedReportIsReadTestByTestWithTheTestsTheFirmwareMeant() throws IOException {
		FactoryTestReport r = FactoryTestReport.parse(everythingFailed());
		VerisensePayload.Record report = r.getFields();
		assertEquals(1, report.number("complete"), 0);
		assertEquals("SHIMMER3R", report.text("board"));
		assertEquals("FAIL", report.text("verdict"));
		// As printed, S3R_TEST_0007's bit set by the SD test's sum; as meant, without it.
		assertEquals(0x00801040, report.number("failure_mask"), 0);
		assertEquals(0x00801000, report.number("failure_mask_meant"), 0);
		assertEquals(2, r.getFailed().size());
		assertEquals(13, r.getFailed().get(0).number);
		assertEquals("SD_CARD", r.getFailed().get(0).test);
		assertEquals(24, r.getFailed().get(1).number);
		assertEquals("I2C4", r.getFailed().get(1).test);

		FactoryTestReport.TestResult vref = null;
		for (FactoryTestReport.TestResult t : r.getTests()) {
			if ("VREF".equals(t.getTest())) {
				vref = t;
			}
		}
		assertEquals(Integer.valueOf(7), vref.getNumber());
		assertEquals("PASS", vref.getVerdict());
		assertEquals(3002, vref.getFields().number("vref_mv"), 0);
		assertEquals("PASS: VRef = 3002mV (2920-3080mV)", vref.getDetail().get(0));
		assertTrue(r.getTests().size() > 20);
	}

	@Test
	public void textThatIsNoReportReadsAsOneNotStarted() {
		FactoryTestReport r = FactoryTestReport.parse("hello");
		assertEquals(0, r.getFields().number("started"), 0);
		assertFalse(r.getFields().has("verdict"));
		assertTrue(r.getTests().isEmpty());
		assertTrue(r.getFailed().isEmpty());
	}

	@Test
	public void aTestWithNoNumberHasNone() {
		FactoryTestReport r = FactoryTestReport.parse("TEST START\r\nShimmer model:\r\n - PASS: Shimmer3 GSR+ (SR48-4-2)\r\n");
		FactoryTestReport.TestResult model = r.getTests().get(0);
		assertNull(model.getNumber());
		assertEquals("MODEL", model.getTest());
	}

	@Test
	public void aVerisenseReportCutShortIsReadIntoTheSameShape() {
		FactoryTestReport r = FactoryTestReport.parseVerisense(
				"//*** TEST START ***//\r\nFirmware version: v2.00.024\r\nShimmer model:\r\n"
						+ " - WS_TEST_0006 - FAIL: production config not set\r\n");
		assertEquals("VERISENSE", r.getFields().text("board"));
		assertEquals(0, r.getFields().number("complete"), 0);
		assertEquals("CURRENT", r.getFields().text("numbering"));
		FactoryTestReport.TestResult model = r.getTests().get(0);
		assertEquals(Integer.valueOf(6), model.getNumber());
		assertEquals("SHIMMER_MODEL", model.getTest());
		assertEquals("FAIL", model.getVerdict());
		assertTrue(r.getFailed().isEmpty());
	}
}
