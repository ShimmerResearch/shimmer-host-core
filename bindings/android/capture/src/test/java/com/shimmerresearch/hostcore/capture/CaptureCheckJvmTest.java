package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.RecordedDevice;

/**
 * bindings/CAPTURE.md's check with no hardware, on the JVM: the same {@link CaptureCheck} that
 * CaptureCheckTest runs on a phone, through the app's {@link Device} against the recorded sensor,
 * with a desktop build of the library. It runs only when given one ({@code -PnativeDir=<folder>});
 * otherwise it is skipped.
 */
public class CaptureCheckJvmTest {

	@Rule
	public TemporaryFolder mFolder = new TemporaryFolder();

	@Test
	public void everyCommandRunsAgainstTheRecordedSensorWithoutAnError() throws Exception {
		assumeTrue("needs -PnativeDir", System.getProperty("shimmer.nativeDir") != null);
		File traces = new File(System.getProperty("shimmer.traces"));
		List<String> texts = new ArrayList<String>();
		for (String name : RecordedSensor.CAPTURE_TRACES) {
			texts.add(new String(CsvFiles.readAll(new File(traces, name + ".trace")), StandardCharsets.UTF_8));
		}
		List<String> said = Collections.synchronizedList(new ArrayList<String>());
		List<String> problems;
		// One device, as the app keeps it: connected again, it is the device the check changed.
		try (RecordedDevice device = new RecordedDevice(texts)) {
			problems = CaptureCheck.run(() -> new RecordedSensor(device), RecordedSensor.NAME, mFolder.getRoot(), 3, said::add);
		}
		System.out.println(String.join("\n", said));
		assertEquals(String.join("\n", said), Collections.emptyList(), problems);
		// The event markers and audio view's step ran, after the first stop and before the sampling-rate
		// write, where its Write is one configuration write.
		List<String> steps = new ArrayList<String>();
		for (String line : said) {
			if (line.startsWith("ok   ")) {
				steps.add(line.substring(5));
			}
		}
		int stop = first(steps, "stop");
		int rate = first(steps, "write the sampling rate: ");
		String[] view = { "event markers and audio: the firmware has the event markers yes, records audio yes",
				"event markers and audio: Button Mode, Record TTL Input and Audio Recording written (2 bytes; the firmware's checks changed 0): "
						+ "configuration: 1 configuration chunk(s) written and read back",
				"event markers on: ", "event markers: listed the newest first ", "read event status: ", "read audio status: ",
				"event markers off: " };
		int at = stop;
		for (String step : view) {
			int next = first(steps, step);
			assertTrue(step + " after " + steps.get(at), next > at);
			at = next;
		}
		assertTrue(String.join("\n", steps), at < rate);
		// The SD card's two downloads: the files written beside the first session's left and counted,
		// then, the layout off, the second's taken with them, and all deleted with their folders.
		String[] card = { "SD card: downloaded under <stamp>/<MAC>/, 2 verified, 2 file(s) written beside them left on the card",
				"SD card: the verified deleted, and their folders",
				"SD card, Consensys backup layout off: down to data/Trial_00/Shimmer_2F31-000, [000, 001]",
				"SD card: downloaded with the files written beside them, 8 at their paths on the card, 8 verified",
				"SD card: the eight deleted, and their folders under data/, events/ and audio/" };
		at = first(steps, "SD card: down to the session");
		for (String step : card) {
			int next = first(steps, step);
			assertTrue(step + " after " + steps.get(at), next > at);
			at = next;
		}
		// The module shown by the library's label, its own text after it in the log's line; the
		// platform that wrote the name record; and the module image named by its size and CRC-32.
		String module = "Bluetooth module: IF820 v1.4.16.16 (CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1)";
		assertEquals(module, steps.get(first(steps, "Bluetooth module: ")));
		boolean logged = false;
		for (String line : said) {
			logged |= line.startsWith("  ") && line.endsWith(module);
		}
		assertTrue(String.join("\n", said), logged);
		String names = steps.get(first(steps, "names: "));
		assertTrue(names, names.endsWith(", Written by: Shimmer3R"));
		int image = first(steps, "the module's image: if820.bin, 1.3 KB, CRC-32 5d8caf24");
		assertTrue(String.join("\n", steps), image < first(steps, "update the Bluetooth module: "));
	}

	private static int first(List<String> steps, String start) {
		for (int i = 0; i < steps.size(); i++) {
			if (steps.get(i).startsWith(start)) {
				return i;
			}
		}
		throw new AssertionError("no step \"" + start + "\" in\n" + String.join("\n", steps));
	}
}
