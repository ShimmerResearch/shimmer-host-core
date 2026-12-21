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
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.if820.If820Update;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * C ABI 47: an ExG register bank replaced in the configuration under edit, the CRC a module image is
 * checked against, why a module may not be updated as a code, and the platform that wrote a name
 * record. Each on a device a conformance trace connects.
 */
public class Abi47Test {

	private static final byte[] BANK = { 0x02, (byte) 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03 };

	private interface Target {
		void connect(long mono, long wall);

		void receive(byte[] bytes, long mono, long wall);

		void tick(long mono, long wall);
	}

	/** Replays the trace's calls into {@code target}, up to its first {@code until} call. */
	private static void replay(Target target, String trace, String until) throws IOException {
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
				target.connect(mono, wall);
			} else if (call[1].equals("receive")) {
				target.receive(TraceReplayTest.unhex(call[4]), mono, wall);
			} else if (call[1].equals("tick")) {
				target.tick(mono, wall);
			}
		}
	}

	private static Target of(final LogAndStreamProtocol p) {
		return new Target() {
			@Override
			public void connect(long mono, long wall) {
				p.connect(mono, wall);
			}

			@Override
			public void receive(byte[] bytes, long mono, long wall) {
				p.receive(bytes, mono, wall);
			}

			@Override
			public void tick(long mono, long wall) {
				p.tick(mono, wall);
			}
		};
	}

	private static Target of(final DockProtocol d) {
		return new Target() {
			@Override
			public void connect(long mono, long wall) {
				d.connect(mono, wall);
			}

			@Override
			public void receive(byte[] bytes, long mono, long wall) {
				d.receive(bytes, mono, wall);
			}

			@Override
			public void tick(long mono, long wall) {
				d.tick(mono, wall);
			}
		};
	}

	private static void refused(Configuration c, int chip, byte[] registers, String why) {
		try {
			c.setExgRegisters(chip, registers);
			fail("taken: chip " + chip + ", " + (registers == null ? "null" : registers.length + " bytes"));
		} catch (IllegalArgumentException e) {
			assertTrue(e.getMessage(), e.getMessage().contains(why));
		}
	}

	@Test
	public void theBindingIsAtAbi48AndAbi47sCodesAreTheHeaders() throws IOException {
		assertEquals(48, NativeLibrary.ABI_VERSION);
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()), StandardCharsets.UTF_8);
		for (NamePlatform platform : NamePlatform.values()) {
			assertEquals(platform.name(), platform.ordinal(), defined(header, "SHIMMER_LOGANDSTREAM_NAME_PLATFORM_" + platform.name()));
		}
		for (If820Unsupported reason : If820Unsupported.values()) {
			assertEquals(reason.name(), reason.ordinal(), defined(header, "SHIMMER_IF820_REASON_" + reason.name()));
		}
	}

	/** The number the header defines {@code name} as. */
	private static int defined(String header, String name) {
		Matcher m = Pattern.compile("(?m)^#define " + name + " (\\d+)").matcher(header);
		assertTrue(name, m.find());
		return Integer.parseInt(m.group(1));
	}

	@Test
	public void aBankIsReplacedInTheConfigurationUnderEdit() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(of(p), "config_bytes_unchanged", "writeconfig");
			try (Configuration c = p.editConfiguration()) {
				byte[] before = c.getBytes();
				refused(c, 2, BANK, "no ExG chip 2");
				refused(c, -1, BANK, "no ExG chip -1");
				refused(c, 0, Arrays.copyOf(BANK, 9), "10 bytes, not 9");
				refused(c, 0, Arrays.copyOf(BANK, 20), "10 bytes, not 20");
				refused(c, 0, null, "not null");
				assertArrayEquals("a refusal changes nothing", before, c.getBytes());

				c.setExgRegisters(1, BANK);
				byte[] after = c.getBytes();
				assertArrayEquals(BANK, Arrays.copyOfRange(after, 20, 30));
				assertArrayEquals(Arrays.copyOf(before, 20), Arrays.copyOf(after, 20));
				assertArrayEquals(Arrays.copyOfRange(before, 30, before.length), Arrays.copyOfRange(after, 30, after.length));
				c.setExgRegisters(0, BANK);
				assertArrayEquals(BANK, Arrays.copyOfRange(c.getBytes(), 10, 20));
			}
		}
	}

	@Test
	public void anImageIsCheckedAgainstItsCrc() {
		assertEquals(0xCBF43926L, If820Update.crc32("123456789".getBytes(StandardCharsets.US_ASCII)));
		assertEquals(0L, If820Update.crc32(new byte[0]));
	}

	@Test
	public void whyAModuleMayNotBeUpdatedIsACode() throws IOException {
		String[] traces = { "if820_shimmer3r_v1_01_022", "if820_refused_on_shimmer3", "if820_refused_before_v1_01_022" };
		If820Unsupported[] reasons = { If820Unsupported.NONE, If820Unsupported.NOT_SHIMMER3R, If820Unsupported.FIRMWARE_TOO_OLD };
		for (int i = 0; i < traces.length; i++) {
			try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
				assertEquals("before the handshake", If820Unsupported.UNKNOWN, p.getIf820UnsupportedReason());
				replay(of(p), traces[i], "if820unsupported");
				assertEquals(traces[i], reasons[i], p.getIf820UnsupportedReason());
				assertEquals(traces[i], reasons[i] == If820Unsupported.NONE, p.getIf820Unsupported() == null);
			}
		}
	}

	@Test
	public void aNameRecordSaysWhichPlatformWroteIt() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertNull("no record read", p.getNamesPlatform());
		}
		try (DockProtocol d = new DockProtocol()) {
			replay(of(d), "dock_connect_shimmer3r", "");
			assertNull("no record read", d.getNamesPlatform());
			byte[] record = d.buildNames(new Names("Acme", "Acme", "Acme", "Acme"));
			assertTrue(d.readNames(record));
			assertEquals(NamePlatform.SHIMMER3R, d.getNamesPlatform());
			// The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now wrong.
			record[3] = (byte) (NamePlatform.SHIMMER3.ordinal() << 1);
			assertFalse(d.readNames(record));
			assertEquals(NamePlatform.SHIMMER3, d.getNamesPlatform());
		}
	}
}
