package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertTrue;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.List;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.Parameterized;
import org.junit.runners.Parameterized.Parameters;

import android.content.res.AssetManager;

import androidx.test.platform.app.InstrumentationRegistry;

/**
 * Every conformance trace replayed through the Java binding on an Android device or emulator, with
 * the library built for its ABI: the same replay as the desktop's {@link TraceReplayTest}, reading
 * the traces from this test app's assets instead of from files.
 */
@RunWith(Parameterized.class)
public class AndroidTraceReplayTest {

	private static AssetManager assets() {
		return InstrumentationRegistry.getInstrumentation().getContext().getAssets();
	}

	@Parameters(name = "{0}/{1}")
	public static Collection<Object[]> traces() throws IOException {
		List<Object[]> traces = new ArrayList<Object[]>();
		String[] families = assets().list("traces");
		assertTrue("no family folders in the test's assets/traces", families != null && families.length > 0);
		Arrays.sort(families);
		for (String family : families) {
			String folder = "traces/" + family;
			String[] names = assets().list(folder);
			assertTrue("no traces in the test's assets/" + folder, names != null && names.length > 0);
			Arrays.sort(names);
			for (String name : names) {
				if (name.endsWith(".trace")) {
					traces.add(new Object[] { folder, name });
				}
			}
		}
		return traces;
	}

	private final String mFolder;
	private final String mName;

	public AndroidTraceReplayTest(String folder, String name) {
		mFolder = folder;
		mName = name;
	}

	@Test
	public void replaysIdentically() throws IOException {
		List<String> lines = new ArrayList<String>();
		try (BufferedReader r = new BufferedReader(
				new InputStreamReader(assets().open(mFolder + "/" + mName), StandardCharsets.UTF_8))) {
			for (String line = r.readLine(); line != null; line = r.readLine()) {
				lines.add(line);
			}
		}
		TraceReplayTest.replay(mName, lines);
	}
}
