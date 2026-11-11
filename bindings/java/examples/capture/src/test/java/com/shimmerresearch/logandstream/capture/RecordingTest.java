package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.TimeZone;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.Output;

/** The recording's file, as bindings/CAPTURE.md ("Files") has every Capture app write it. */
public class RecordingTest {

	static final File TRACES = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	@Test
	public void valuesAreWrittenAsJavaScriptWritesThem() {
		assertEquals("1420786", Recording.number(1420786.0));
		assertEquals("0", Recording.number(-0.0));
		assertEquals("-3", Recording.number(-3.0));
		assertEquals("9.62", Recording.number(9.62));
		assertEquals("-9.62", Recording.number(-9.62));
		assertEquals("0.30000000000000004", Recording.number(0.1 + 0.2));
		assertEquals("NaN", Recording.number(Double.NaN));
		assertEquals("Infinity", Recording.number(Double.POSITIVE_INFINITY));
		assertEquals("-Infinity", Recording.number(Double.NEGATIVE_INFINITY));
		assertEquals("0.000015", Recording.number(0.000015));
		assertEquals("1.5e-7", Recording.number(1.5e-7));
		assertEquals("1e-7", Recording.number(1e-7));
		assertEquals("10000000000000000", Recording.number(1e16));
		assertEquals("1.5e+21", Recording.number(1.5e21));
		// Java 8 to 18's Double.toString writes this one as 2.82879384806159008E17, digits too many.
		assertEquals("282879384806159000", Recording.number(2.82879384806159E17));
		assertEquals("1.18575755e-316", Recording.number(1.18575755E-316));
		assertEquals("1790960000331.5", Recording.number(1790960000331.5));
	}

	@Test
	public void aCellIsEscapedAsRfc4180HasIt() {
		assertEquals("m/(s^2)", Recording.cell("m/(s^2)"));
		assertEquals("\"a,b\"", Recording.cell("a,b"));
		assertEquals("\"say \"\"hi\"\"\"", Recording.cell("say \"hi\""));
		assertEquals("two lines", Recording.cell(" two\r\nlines "));
	}

	@Test
	public void aRecordingIsNamedForItsPlatformMacAndLocalStart() {
		TimeZone utc = TimeZone.getTimeZone("UTC");
		long started = 1793000000000L; // 2026-10-26 07:33:20 UTC
		assertEquals("Shimmer3R_2F31_20261026_073320.csv", Recording.fileName("Shimmer3R", "E747AA7D2F31", started, utc));
		assertEquals("Shimmer3_0000_20261026_073320.csv", Recording.fileName("Shimmer3", null, started, utc));
		assertEquals("Shimmer3_BE69_20261026_083320.csv",
				Recording.fileName("Shimmer3", "00:06:66:a1:be:69", started, TimeZone.getTimeZone("GMT+1")));
	}

	@Test
	public void theTwoHeaderRowsAreTheNamesThenTheUnitsWithTheRawTimestampAsTimestampAlone() throws Exception {
		List<Channel> channels = channelsOf("shimmer3r_session");
		// What the trace declares, independently of the code: each channel's format, units and name.
		List<String> names = new ArrayList<String>(Arrays.asList("HostTime_ms", "TIMESTAMP"));
		List<String> units = new ArrayList<String>(Arrays.asList("ms", "ticks"));
		for (String line : lines("shimmer3r_session")) {
			String[] f = line.split("\t", -1);
			if (f[0].equals("channel") && !(f[1].equals("UNCAL") && f[3].equals("Timestamp"))) {
				names.add(f[3] + (f[1].equals("CAL") ? "_CAL" : "_RAW"));
				units.add(f[2]);
			}
		}

		File dir = folder.newFolder();
		Recording r = new Recording(dir, "Shimmer3R", "E747AA7D2F31", channels, 0, 0);
		double[] values = new double[channels.size()];
		for (int i = 0; i < values.length; i++) {
			values[i] = i + 0.5;
		}
		r.append(values, 1790960000331.4, 0);
		r.close();

		String text = new String(Files.readAllBytes(r.file.toPath()), StandardCharsets.UTF_8);
		String[] rows = text.split("\r\n", -1);
		assertEquals(4, rows.length); // two header rows, one sample, and the empty end after the last CRLF
		assertEquals("", rows[3]);
		assertEquals(String.join(",", names), rows[0]);
		assertEquals(String.join(",", units), rows[1]);
		String[] sample = rows[2].split(",");
		assertEquals(names.size(), sample.length);
		assertEquals("1790960000331", sample[0]);
		int ticks = indexOf(channels, "Timestamp", Channel.Format.RAW);
		assertEquals(Recording.number(ticks + 0.5), sample[1]);
		assertTrue(r.file.getName().startsWith("Shimmer3R_2F31_"));
	}

	// --- The channels a device declares, from its trace ------------------------------------------

	/** Drives the binding's protocol through a trace's calls until its handshake ends; its channels. */
	static List<Channel> channelsOf(String trace) throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			for (String line : lines(trace)) {
				String[] f = line.split("\t", -1);
				if (!f[0].equals("call")) {
					continue;
				}
				long mono = Long.parseLong(f[2]);
				long wall = Long.parseLong(f[3]);
				Output out;
				if (f[1].equals("connect")) {
					out = p.connect(mono, wall);
				} else if (f[1].equals("tick")) {
					out = p.tick(mono, wall);
				} else if (f[1].equals("receive")) {
					out = p.receive(RecordedSensor.unhex(f[4]), mono, wall);
				} else {
					continue;
				}
				for (Event e : out.getEvents()) {
					if (e.type == Event.Type.INITIALISED) {
						return p.getChannels();
					}
				}
			}
		}
		throw new AssertionError(trace + " never initialised");
	}

	static List<String> lines(String trace) throws IOException {
		return Files.readAllLines(new File(TRACES, trace + ".trace").toPath(), StandardCharsets.UTF_8);
	}

	private static int indexOf(List<Channel> channels, String name, Channel.Format format) {
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals(name) && channels.get(i).format == format) {
				return i;
			}
		}
		return -1;
	}
}
