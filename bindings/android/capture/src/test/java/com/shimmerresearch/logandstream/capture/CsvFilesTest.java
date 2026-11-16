package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.lang.reflect.Constructor;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.List;
import java.util.TimeZone;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.logandstream.Channel;

/** A recording's file as shimmer-capture-web writes it (bindings/CAPTURE.md, Files), and the other files' names. */
public class CsvFilesTest {

	@Rule
	public TemporaryFolder mFolder = new TemporaryFolder();

	@Test
	public void aValueIsWrittenAsJavaScriptWritesANumber() {
		assertEquals("1420786", CsvFiles.number(1420786));
		assertEquals("9.62", CsvFiles.number(9.62));
		assertEquals("-0.1", CsvFiles.number(-0.1));
		assertEquals("0.30000000000000004", CsvFiles.number(0.1 + 0.2));
		assertEquals("0.000001", CsvFiles.number(1e-6));
		assertEquals("1e-7", CsvFiles.number(1e-7));
		assertEquals("1.5e-7", CsvFiles.number(1.5e-7));
		assertEquals("123456789012345680000", CsvFiles.number(1.2345678901234568e20));
		assertEquals("1.5e+21", CsvFiles.number(1.5e21));
		assertEquals("5e-324", CsvFiles.number(Double.MIN_VALUE));
		assertEquals("1.7976931348623157e+308", CsvFiles.number(Double.MAX_VALUE));
		assertEquals("0", CsvFiles.number(-0.0));
		assertEquals("NaN", CsvFiles.number(Double.NaN));
		assertEquals("Infinity", CsvFiles.number(Double.POSITIVE_INFINITY));
		assertEquals("-Infinity", CsvFiles.number(Double.NEGATIVE_INFINITY));
	}

	@Test
	public void theShortestDigitsReadBackToTheSameDouble() {
		double[] values = { 1 / 3.0, Math.PI, 2.0 / 3 * 1e-5, 123.456, 9.81 * 1000.000001 };
		for (double v : values) {
			assertEquals(v, Double.parseDouble(CsvFiles.number(v)), 0);
		}
		assertEquals("0.3333333333333333", CsvFiles.number(1 / 3.0));
	}

	@Test
	public void aCellWithACommaOrAQuoteIsQuotedItsQuotesDoubled() {
		assertEquals("m/(s^2)", CsvFiles.cell("m/(s^2)"));
		assertEquals("\"a, b\"", CsvFiles.cell("a, b"));
		assertEquals("\"say \"\"hi\"\"\"", CsvFiles.cell("say \"hi\""));
		assertEquals("a b", CsvFiles.cell(" a \t b "));
	}

	@Test
	public void aRecordingIsNamedForThePlatformTheMacAndTheLocalTime() {
		TimeZone zone = TimeZone.getTimeZone("GMT+08:00");
		long at = 1793687101000L; // 2026-11-03 06:25:01 UTC
		assertEquals("Shimmer3R_2F31_20261103_142501.csv", CsvFiles.recordingFileName("Shimmer3R", "E747AA7D2F31", at, zone));
		assertEquals("Shimmer3_3E36_20261103_142501.csv", CsvFiles.recordingFileName("Shimmer3", "e7:47:aa:7d:3e:36", at, zone));
		assertEquals("Shimmer3_0000_20261103_142501.csv", CsvFiles.recordingFileName("Shimmer3", null, at, zone));
	}

	@Test
	public void aReportOrADriftIsNamedForTheDeviceAndTheTimeInUtc() {
		assertEquals("shimmer-factory-test-Shimmer3R-2F31__recorded_-2026-11-03T06-25-01.txt",
				CsvFiles.deviceFileName("shimmer-factory-test", "Shimmer3R-2F31 (recorded)", 1793687101000L, "txt"));
	}

	@Test
	public void theRawTimestampLeadsAsTimestampThenEveryChannelOncePerFormat() throws Exception {
		List<Channel> channels = Arrays.asList(channel("Timestamp", Channel.Format.RAW, "no units"),
				channel("Timestamp", Channel.Format.CALIBRATED, "ms"), channel("GSR_Skin_Resistance", Channel.Format.RAW, "no units"),
				channel("GSR_Skin_Resistance", Channel.Format.CALIBRATED, "kOhms"),
				channel("GSR_Skin_Resistance", Channel.Format.CALIBRATED, "kOhms"));
		CsvFiles.Columns c = CsvFiles.columns(channels);
		assertEquals(0, c.ticks);
		assertEquals(Arrays.asList("Timestamp_CAL", "GSR_Skin_Resistance_RAW", "GSR_Skin_Resistance_CAL"), Arrays.asList(c.headers));
		assertEquals(Arrays.asList("ms", "no units", "kOhms"), Arrays.asList(c.units));
		assertEquals(3, c.indexes[2]);
	}

	@Test
	public void aRecordingWritesNamesUnitsAndARowPerSampleWithCrlf() throws Exception {
		List<Channel> channels = Arrays.asList(channel("Timestamp", Channel.Format.RAW, "no units"),
				channel("Timestamp", Channel.Format.CALIBRATED, "ms"), channel("Battery", Channel.Format.CALIBRATED, "mV"));
		Recording r = new Recording(mFolder.getRoot(), "Shimmer3R", "E747AA7D2F31", channels, 1793687101000L);
		r.append(new double[] { 32768, 1000.0, 4012.5 }, 1793687101123L);
		r.append(new double[] { 33408, 1019.53125, Double.NaN }, 1793687101142L);
		r.close();
		String text = new String(CsvFiles.readAll(r.file), StandardCharsets.UTF_8);
		assertEquals("HostTime_ms,TIMESTAMP,Timestamp_CAL,Battery_CAL\r\nms,ticks,ms,mV\r\n"
				+ "1793687101123,32768,1000,4012.5\r\n1793687101142,33408,1019.53125,NaN\r\n", text);
		assertEquals(2, r.rows());
		assertTrue(CsvFiles.isWhole(r.file, 2));
		assertFalse(CsvFiles.isWhole(r.file, 3));
	}

	@Test
	public void aFileWithBareLineFeedsIsNotWhole() throws IOException {
		File f = mFolder.newFile("lf.csv");
		try (FileOutputStream out = new FileOutputStream(f)) {
			out.write("HostTime_ms,TIMESTAMP,A_CAL\nms,ticks,x\n1,2,3\n".getBytes(StandardCharsets.UTF_8));
		}
		assertFalse(CsvFiles.isWhole(f, 1));
	}

	/** A channel as the library makes one (its constructor is the binding's own). */
	private static Channel channel(String name, Channel.Format format, String units) throws Exception {
		Constructor<Channel> c = Channel.class.getDeclaredConstructor(String.class, Channel.Format.class, String.class);
		c.setAccessible(true);
		return c.newInstance(name, format, units);
	}
}
