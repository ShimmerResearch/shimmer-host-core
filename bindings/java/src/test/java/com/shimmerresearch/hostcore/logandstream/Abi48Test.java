package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

import org.junit.Test;

import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.if820.If820Update;

/**
 * C ABI 48: an Infineon test build's image (the build a module runs, which modules it is offered to,
 * when it has taken, and the sensor firmware it needs), and the Bluetooth module's label.
 */
public class Abi48Test {

	private static final String V16 = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1";
	private static final String V18 = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
	private static final String V18_TEST_254 = V18 + ", build=test_254";
	private static final String V18_TEST_249 = V18 + ", build=test_249";
	private static final String RN4678 = "RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc";

	@Test
	public void theModuleHasOneLabel() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals("IF820 v1.4.18.18 test_249", p.bluetoothModuleLabel(V18_TEST_249));
			assertEquals("IF820 v1.4.16.16", p.bluetoothModuleLabel(V16));
			assertEquals("RN4678 v1.23", p.bluetoothModuleLabel(RN4678));
			assertEquals("RN42 v4.77", p.bluetoothModuleLabel("Ver 4.77 RN-42 01/05/10 \r\n(c) Roving Networks"));
			assertEquals("RN4678 V1.24 (c)Someone", p.bluetoothModuleLabel("RN4678 V1.24\r\n(c)Someone\0\0"));
			assertNull(p.bluetoothModuleLabel(""));
			assertNull(p.bluetoothModuleLabel(null));
		}
		try (DockProtocol d = new DockProtocol()) {
			assertEquals("IF820 v1.4.18.18", d.bluetoothModuleLabel(V18));
			assertNull(d.bluetoothModuleLabel("\0\0\0"));
		}
	}

	@Test
	public void aTestBuildIsNamedByTheBanner() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals("test_249", p.if820ModuleBuild(V18_TEST_249));
			assertEquals("1.4.18.18", p.if820ModuleVersion(V18_TEST_249));
			assertNull(p.if820ModuleBuild(V18));
			assertNull(p.if820ModuleBuild(RN4678));
		}
	}

	@Test
	public void aSameVersionModuleIsOfferedABuildOnlyWhereTheImageReplacesIt() {
		String[] replaces = { "release", "test_254" };
		assertTrue("older", If820Update.updateOffered(V16, "1.4.18.18", "test_249", replaces));
		assertTrue("the public release", If820Update.updateOffered(V18, "1.4.18.18", "test_249", replaces));
		assertTrue("test_254", If820Update.updateOffered(V18_TEST_254, "1.4.18.18", "test_249", replaces));
		assertFalse("its own build", If820Update.updateOffered(V18_TEST_249, "1.4.18.18", "test_249", replaces));
		assertFalse("not listed", If820Update.updateOffered(V18, "1.4.18.18", "test_249"));
		assertFalse("another module", If820Update.updateOffered(RN4678, "1.4.18.18", "test_249", replaces));
		assertFalse(If820Update.updateOffered(null, "1.4.18.18", null));
		assertTrue("a public release replacing a test build",
				If820Update.updateOffered(V18_TEST_254, "1.4.18.18", null, "test_254"));
	}

	@Test
	public void anUpdateHasTakenWhenTheModuleRunsTheImagesVersionAndBuild() {
		assertTrue(If820Update.updateInstalled(V18_TEST_249, "1.4.18.18", "test_249"));
		assertFalse(If820Update.updateInstalled(V18_TEST_254, "1.4.18.18", "test_249"));
		assertFalse(If820Update.updateInstalled(V18, "1.4.18.18", "test_249"));
		assertTrue(If820Update.updateInstalled(V18, "1.4.18.18", null));
		assertFalse(If820Update.updateInstalled(V16, "1.4.18.18", null));
		assertFalse(If820Update.updateInstalled(null, "1.4.18.18", null));
	}

	/** The recorded Shimmer3R is on v1.01.022: a public release's image, not a test build's. */
	@Test
	public void aTestBuildNeedsASensorThatNamesTheBuild() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals(If820Unsupported.UNKNOWN, p.getIf820UnsupportedReason(true));
			replay(p, "if820_shimmer3r_v1_01_022", "if820unsupported");
			assertEquals(If820Unsupported.NONE, p.getIf820UnsupportedReason(false));
			assertNull(p.getIf820Unsupported(false));
			assertEquals(If820Unsupported.BUILD_NOT_REPORTED, p.getIf820UnsupportedReason(true));
			assertEquals("the module update needs LogAndStream v1.01.027 or later on the sensor, "
					+ "the first that names the module's test build", p.getIf820Unsupported(true));
		}
	}

	/** Replays the trace's calls into {@code p}, up to its first {@code until} call. */
	private static void replay(LogAndStreamProtocol p, String trace, String until) throws IOException {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		for (String line : Files.readAllLines(new File(dir, "logandstream/" + trace + ".trace").toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (!call[0].equals("call")) {
				continue;
			}
			if (call[1].equals(until)) {
				return;
			}
			long mono = Long.parseLong(call[2]);
			long wall = Long.parseLong(call[3]);
			if (call[1].equals("connect")) {
				p.connect(mono, wall);
			} else if (call[1].equals("receive")) {
				p.receive(TraceReplayTest.unhex(call[4]), mono, wall);
			} else if (call[1].equals("tick")) {
				p.tick(mono, wall);
			}
		}
	}
}
