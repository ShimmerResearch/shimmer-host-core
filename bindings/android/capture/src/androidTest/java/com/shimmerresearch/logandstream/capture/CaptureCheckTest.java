package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.Test;

import android.content.Context;
import android.util.Log;

import androidx.test.platform.app.InstrumentationRegistry;

/**
 * bindings/CAPTURE.md's check with no hardware, on the phone: every command the app has, driven
 * through the app's {@link Device} against the recorded sensor, with the traces the app carries. No
 * Bluetooth: nothing scans or connects. The files it writes go to the app's files, under check/.
 *
 * <pre>
 * ./gradlew :capture:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=com.shimmerresearch.logandstream.capture.CaptureCheckTest
 * </pre>
 */
public class CaptureCheckTest {

	private static final String TAG = "LogAndStreamCheck";

	@Test
	public void everyCommandRunsAgainstTheRecordedSensorWithoutAnError() throws Exception {
		Context app = InstrumentationRegistry.getInstrumentation().getTargetContext();
		List<String> traces = CaptureActivity.recordedTraces(app);
		File folder = new File(app.getFilesDir(), "check");
		delete(folder);
		List<String> said = Collections.synchronizedList(new ArrayList<String>());
		List<String> problems = CaptureCheck.run(() -> new RecordedSensor(traces), RecordedSensor.NAME, folder, 3, line -> {
			said.add(line);
			Log.i(TAG, line);
		});
		assertEquals(String.join("\n", said), Collections.emptyList(), problems);
	}

	private static void delete(File file) throws IOException {
		File[] children = file.listFiles();
		if (children != null) {
			for (File c : children) {
				delete(c);
			}
		}
		if (file.exists() && !file.delete()) {
			throw new IOException("cannot delete " + file);
		}
	}
}
