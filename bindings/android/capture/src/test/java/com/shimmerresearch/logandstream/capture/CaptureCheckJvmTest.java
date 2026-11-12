package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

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
		List<String> problems = CaptureCheck.run(() -> new RecordedSensor(texts), RecordedSensor.NAME, mFolder.getRoot(), 3,
				said::add);
		System.out.println(String.join("\n", said));
		assertEquals(String.join("\n", said), Collections.emptyList(), problems);
	}
}
