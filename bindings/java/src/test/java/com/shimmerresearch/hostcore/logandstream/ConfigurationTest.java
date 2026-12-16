package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.TraceReplayTest;

/**
 * The configuration editor, on the configuration the config_bytes_unchanged trace's handshake leaves
 * (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off): each edit as the core makes
 * it.
 */
public class ConfigurationTest {

	/** Replays the trace's handshake into {@code p}; the configuration it then writes back unchanged. */
	static byte[] handshake(LogAndStreamProtocol p) throws IOException {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		List<String> lines = Files.readAllLines(new File(dir, "logandstream/config_bytes_unchanged.trace").toPath(),
				StandardCharsets.UTF_8);
		for (String line : lines) {
			String[] call = line.split("\t", -1);
			if (!call[0].equals("call")) {
				continue;
			}
			long mono = Long.parseLong(call[2]);
			long wall = Long.parseLong(call[3]);
			if (call[1].equals("writeconfig")) {
				return TraceReplayTest.unhex(call[4]);
			} else if (call[1].equals("connect")) {
				p.connect(mono, wall);
			} else if (call[1].equals("receive")) {
				p.receive(TraceReplayTest.unhex(call[4]), mono, wall);
			} else if (call[1].equals("tick")) {
				p.tick(mono, wall);
			}
		}
		throw new AssertionError("the trace writes no configuration");
	}

	private static Setting setting(Configuration c, String key) {
		for (Setting s : c.getSettings()) {
			if (s.key.equals(key)) {
				return s;
			}
		}
		throw new AssertionError("no setting " + key);
	}

	@Test
	public void aConnectedDevicesConfigurationIsTheBytesItHolds() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertNull("nothing before the handshake", p.editConfiguration());
			byte[] held = handshake(p);
			try (Configuration c = p.editConfiguration()) {
				assertEquals(384, c.getBytes().length);
				assertArrayEquals(held, c.getBytes());
				assertEquals(51.2, c.getSamplingRate(), 0);
				assertTrue(c.getProblems().isEmpty());
			}
		}
	}

	@Test
	public void aRangeSetReadsBack() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			handshake(p);
			try (Configuration c = p.editConfiguration()) {
				Setting gsrRange = setting(c, "gsr_range");
				assertEquals("GSR Range", gsrRange.label);
				assertFalse(gsrRange.isText);
				assertNull(gsrRange.readOnly);
				// The Java driver's labels, with the ohm sign (U+2126).
				assertEquals("[0 8kΩ to 63kΩ, 1 63kΩ to 220kΩ, 2 220kΩ to 680kΩ,"
						+ " 3 680kΩ to 4.7MΩ, 4 Auto Range]", gsrRange.options.toString());
				assertEquals(4, c.get("gsr_range"));
				byte[] before = c.getBytes();
				c.set("gsr_range", 1);
				assertEquals(1, c.get("gsr_range"));
				assertFalse(Arrays.equals(before, c.getBytes()));
				assertEquals(384, c.getBytes().length);
			}
		}
	}

	@Test
	public void aSensorTurnedOnSaysWhatElseItChanged() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			handshake(p);
			try (Configuration c = p.editConfiguration()) {
				assertTrue(c.getSensors().contains("gsr"));
				assertFalse(c.isSensorEnabled("gsr"));
				assertEquals(0, c.get("internal_exp_power"));
				assertEquals(Collections.singletonList("internal_exp_power turned on: gsr needs it"),
						c.setSensorEnabled("gsr", true));
				assertTrue(c.isSensorEnabled("gsr"));
				assertEquals(1, c.get("internal_exp_power"));
				assertEquals("nothing else to change", Collections.emptyList(), c.setSensorEnabled("gsr", true));
			}
		}
	}

	@Test
	public void aRefusedChangeThrowsWhyAndChangesNothing() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			handshake(p);
			try (Configuration c = p.editConfiguration()) {
				byte[] before = c.getBytes();
				assertRefused("gyro_range does not take 9", () -> c.set("gyro_range", 9));
				assertEquals("the part has one range", setting(c, "mag_range").readOnly);
				assertRefused("mag_range cannot be set: the part has one range", () -> c.set("mag_range", 0));
				assertRefused("device_name is text; set it with set_text", () -> c.set("device_name", 1));
				assertRefused("no number setting no_such_setting", () -> c.get("no_such_setting"));
				assertRefused("this device has no sensor ecg", () -> c.setSensorEnabled("ecg", true));
				assertRefused("this device has no sensor ecg", () -> c.isSensorEnabled("ecg"));
				assertArrayEquals(before, c.getBytes());
			}
		}
	}

	@Test
	public void bytesReadSomeOtherWayAreEditedTheSame() throws IOException {
		byte[] held;
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			held = handshake(p);
		}
		try (Configuration c = new Configuration(held, 10, 1, 1, 16, 48, 8, 1)) {
			assertTrue(setting(c, "device_name").isText);
			assertEquals("Shimmer_2F31", c.getText("device_name"));
			c.setText("device_name", "Bench_2F31");
			assertEquals("Bench_2F31", c.getText("device_name"));
			assertRefused("no text setting gyro_range", () -> c.getText("gyro_range"));
			c.setSamplingRate(102.4);
			assertEquals(102.4, c.getSamplingRate(), 0);
			assertEquals(384, c.getBytes().length);
		}
		try {
			new Configuration(held, 2, 1, 1, 16, 48, 8, 1).close();
			fail("a Shimmer2's bytes were taken");
		} catch (IllegalArgumentException expected) {
			assertTrue(expected.getMessage().contains("does not support"));
		}
	}

	@Test
	public void aClosedConfigurationRefusesCalls() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			handshake(p);
			Configuration c = p.editConfiguration();
			c.close();
			c.close(); // a second close does nothing
			try {
				c.getBytes();
				fail("a closed configuration was used");
			} catch (IllegalStateException expected) {
				assertTrue(expected.getMessage().contains("closed"));
			}
		}
	}

	/**
	 * Byte 232's button mode as its two parts (C ABI 23): a recorded double press splits and joins
	 * back, recording goes with no press or a double press only, and a value that is not a byte is an
	 * argument error, as audioModeRecordsSpeech's is.
	 */
	@Test
	public void theButtonModeSplitsIntoItsTwoParts() {
		Configuration.ButtonModeParts parts = Configuration.splitButtonMode(Configuration.BUTTON_MODE_DOUBLE_RECORDED);
		assertTrue(parts.recordsPresses);
		assertEquals(Configuration.ButtonLogging.DOUBLE_PRESS, parts.logging);
		assertEquals(Integer.valueOf(Configuration.BUTTON_MODE_DOUBLE_RECORDED),
				Configuration.joinButtonMode(true, Configuration.ButtonLogging.DOUBLE_PRESS));
		assertEquals(Integer.valueOf(Configuration.BUTTON_MODE_RECORDED),
				Configuration.joinButtonMode(true, Configuration.ButtonLogging.NONE));
		// No mode records presses with a single press, nor as before.
		assertNull(Configuration.joinButtonMode(true, Configuration.ButtonLogging.SINGLE_PRESS));
		assertFalse(Configuration.canRecordPressesWith(Configuration.ButtonLogging.AS_BEFORE));
		// Recording turned on moves a single press to a double press.
		assertEquals(Configuration.BUTTON_MODE_DOUBLE_RECORDED,
				Configuration.withPressRecording(Configuration.BUTTON_MODE_SINGLE_PRESS, false));
		List<Configuration.ButtonLoggingOption> options = Configuration.buttonLoggingOptions();
		assertEquals(4, options.size());
		assertEquals(Configuration.ButtonLogging.AS_BEFORE, options.get(0).logging);
		assertEquals("Double press", options.get(3).label);
		assertRefused("a button mode is a byte, not 256", () -> Configuration.splitButtonMode(256));
		assertRefused("a button mode is a byte, not -1", () -> Configuration.splitButtonMode(-1));
		assertRefused("a button mode is a byte, not 256", () -> Configuration.withPressRecording(256, true));
	}

	/** The button mode's codes are the header's (C ABI 23). */
	@Test
	public void theButtonModeCodesAreTheHeaders() throws IOException {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		for (Configuration.ButtonLogging logging : Configuration.ButtonLogging.values()) {
			assertTrue(logging.name(),
					header.contains("#define SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_" + logging.name() + " " + logging.code + " "));
		}
		String[] modes = { "LEGACY", "DISABLED", "SINGLE_PRESS", "DOUBLE_PRESS", "DOUBLE_RECORDED", "RECORDED" };
		int[] values = { Configuration.BUTTON_MODE_LEGACY, Configuration.BUTTON_MODE_DISABLED,
				Configuration.BUTTON_MODE_SINGLE_PRESS, Configuration.BUTTON_MODE_DOUBLE_PRESS,
				Configuration.BUTTON_MODE_DOUBLE_RECORDED, Configuration.BUTTON_MODE_RECORDED };
		for (int i = 0; i < modes.length; i++) {
			assertTrue(modes[i], header.contains("#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_" + modes[i] + " " + values[i]));
		}
	}

	private static void assertRefused(String why, Runnable change) {
		try {
			change.run();
			fail("not refused: " + why);
		} catch (IllegalArgumentException expected) {
			assertEquals(why, expected.getMessage());
		}
	}
}
