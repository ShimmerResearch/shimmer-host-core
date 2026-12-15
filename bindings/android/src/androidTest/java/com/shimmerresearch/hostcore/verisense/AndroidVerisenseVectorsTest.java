package com.shimmerresearch.hostcore.verisense;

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
 * Every Verisense vector file replayed through the Java binding on an Android device or emulator,
 * with the library built for its ABI: the same replay as the desktop's {@link VerisenseVectorsTest},
 * reading the files from this test app's assets instead of from files.
 */
@RunWith(Parameterized.class)
public class AndroidVerisenseVectorsTest {

	private static AssetManager assets() {
		return InstrumentationRegistry.getInstrumentation().getContext().getAssets();
	}

	@Parameters(name = "{0}")
	public static Collection<Object[]> vectors() throws IOException {
		String[] names = assets().list("verisense");
		assertTrue("no Verisense vectors in the test's assets", names != null && names.length > 0);
		Arrays.sort(names);
		List<Object[]> vectors = new ArrayList<Object[]>();
		for (String name : names) {
			if (name.endsWith(".vectors")) {
				vectors.add(new Object[] { name });
			}
		}
		return vectors;
	}

	private final String mName;

	public AndroidVerisenseVectorsTest(String name) {
		mName = name;
	}

	@Test
	public void replaysIdentically() throws IOException {
		List<String> lines = new ArrayList<String>();
		try (BufferedReader r = new BufferedReader(
				new InputStreamReader(assets().open("verisense/" + mName), StandardCharsets.UTF_8))) {
			for (String line = r.readLine(); line != null; line = r.readLine()) {
				lines.add(line);
			}
		}
		VerisenseVectorsTest.replay(mName, lines);
	}
}
