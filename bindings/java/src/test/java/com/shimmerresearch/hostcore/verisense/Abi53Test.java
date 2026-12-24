package com.shimmerresearch.hostcore.verisense;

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
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * C ABI 53: a Verisense session's operations for production and service, as a host uses them: their
 * codes, a production configuration built from its fields, what each call refuses, a hardware test's
 * result and the algorithm hub's firmware sent. Every call is replayed by {@link TraceReplayTest}.
 */
public class Abi53Test {

	private static final File HUB_FIRMWARE = new File(
			"../../conformance/traces/verisense/verisense_session_hub_firmware.trace");

	private static final String ID = "E12345672F31";

	@Test
	public void theCodesAreTheHeaders() throws IOException {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		assertEquals(53, NativeLibrary.ABI_VERSION);
		assertEquals(53, NativeLibrary.Holder.LIB.shimmer_host_core_abi_version());
		assertEquals(53, defined(header, "SHIMMER_HOST_CORE_ABI_VERSION"));
		assertEquals(NativeLibrary.EVENT_VERISENSE_THROUGHPUT, defined(header, "SHIMMER_EVENT_VERISENSE_THROUGHPUT"));
		assertEquals(NativeLibrary.EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS,
				defined(header, "SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS"));
		assertEquals(NativeLibrary.EVENT_VERISENSE_HUB_FIRMWARE_VERSION,
				defined(header, "SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_VERSION"));
		assertEquals(VerisenseSession.THROUGHPUT_MAX_DURATION_MS,
				defined(header, "SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS"));
		for (VerisenseSession.Link link : VerisenseSession.Link.values()) {
			assertEquals(link.ordinal(), defined(header, "SHIMMER_VERISENSE_LINK_" + link.name()));
		}
		assertEquals(11, VerisenseSession.HardwareTest.values().length);
		for (VerisenseSession.HardwareTest t : VerisenseSession.HardwareTest.values()) {
			assertEquals(t.name(), t.code, defined(header, "SHIMMER_VERISENSE_HARDWARE_TEST_" + t.name()));
			assertEquals(t, VerisenseSession.HardwareTest.of(t.code));
		}
		// The firmware has no code for this one, and would answer it as passed.
		assertNull(VerisenseSession.HardwareTest.of(0x0A));
		// Every operation's and debug command's code is checked in VerisenseSessionTest, every query's in
		// Abi51Test: here, that the new ones are there.
		assertEquals(11, VerisenseSession.Operation.values().length);
		assertEquals(10, VerisenseSession.Operation.UPLOAD_HUB_FIRMWARE.ordinal());
		assertEquals(VerisenseSession.DebugCommand.ERASE_OPERATIONAL_CONFIG, VerisenseSession.DebugCommand.of(0x07));
		assertEquals(VerisenseSession.DebugCommand.ERASE_PRODUCTION_CONFIG, VerisenseSession.DebugCommand.of(0x08));
		assertEquals(VerisenseSession.DebugCommand.CLEAR_PENDING_EVENTS, VerisenseSession.DebugCommand.of(0x09));
		assertEquals(VerisenseSession.DebugCommand.ERASE_LOGGED_DATA, VerisenseSession.DebugCommand.of(0x0A));
		assertEquals(VerisenseSession.DebugCommand.RETIRE_FLASH_BLOCK, VerisenseSession.DebugCommand.of(0x19));
	}

	@Test
	public void aProductionConfigurationIsBuiltFromItsFields() {
		try (VerisenseMessages m = new VerisenseMessages()) {
			byte[] config = m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, "01", "123456", "Trial", false);
			assertEquals(56, config.length);
			assertArrayEquals(TraceReplayTest.unhex("5a312f674523e1440a020201000100"), Arrays.copyOf(config, 15));
			assertEquals("01123456Trial", new String(config, 15, 13, StandardCharsets.US_ASCII));
			assertEquals(0, config[55]);
			assertEquals(ID,
					m.parsePayload(VerisensePayload.Kind.PRODUCTION_CONFIG, config).fields.text("verisense_id"));

			// The optional fields not set, by default as by null and by empty text; the DFU service on.
			byte[] none = m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1);
			for (int i = 15; i < 55; i++) {
				assertEquals((byte) 0xFF, none[i]);
			}
			assertEquals(1, none[55]);
			assertArrayEquals(none, m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, null, null, null, true));
			assertArrayEquals(none, m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, "", "", "", true));
		}
	}

	@Test
	public void aProductionConfigurationThatDoesNotFitIsRefused() {
		try (VerisenseMessages m = new VerisenseMessages()) {
			assertEquals("the passkey is not six digits",
					refused(() -> m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, "01", "12345", null, true)));
			assertEquals("the ID \"E1234567\" is not 12 hex digits",
					refused(() -> m.buildProductionConfig("E1234567", 68, 10, 1, 2, 2, 1)));
			assertEquals("the passkey ID \"1\" is not two characters",
					refused(() -> m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, "1", null, null, true)));
			assertEquals("the advertising name prefix is not up to 32 plain characters",
					refused(() -> m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, null, null, "Pr\u00fcfung", true)));
			refused(() -> m.buildProductionConfig(null, 68, 10, 1, 2, 2, 1));
			refused(() -> m.buildProductionConfig(ID, 256, 10, 1, 2, 2, 1));
			refused(() -> m.buildProductionConfig(ID, 68, -1, 1, 2, 2, 1));
			refused(() -> m.buildProductionConfig(ID, 68, 10, 65536, 2, 2, 1));
			refused(() -> m.buildProductionConfig(ID, 68, 10, 1, 256, 2, 1));
			refused(() -> m.buildProductionConfig(ID, 68, 10, 1, 2, 256, 1));
			refused(() -> m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 65536));
			// A refusal leaves the messages as they were.
			assertEquals(56, m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1).length);
		}
	}

	@Test
	public void whatACallCannotTakeLeavesTheSessionAsItWas() {
		try (VerisenseSession s = new VerisenseSession()) {
			VerisenseSession.HardwareTest eeprom = VerisenseSession.HardwareTest.EEPROM;
			refused(() -> s.runHardwareTest(eeprom, 256, 10, 1, 0));
			refused(() -> s.runHardwareTest(eeprom, 68, 256, 1, 0));
			refused(() -> s.runHardwareTest(eeprom, 68, 10, 65536, 0));
			refused(() -> s.runHardwareTest(eeprom, 68, 10, -1, 0));
			refused(() -> s.runThroughputTest(65536, 0));
			refused(() -> s.runThroughputTest(-1, 0));
			assertEquals(State.DISCONNECTED, s.getState());
			// With no report under way, a stop does nothing.
			VerisenseSession.Output out = s.stopFactoryTestReport(0);
			assertTrue(out.writes.isEmpty());
			assertTrue(out.events.isEmpty());
			assertEquals(State.DISCONNECTED, s.getState());
			// Before the bootstrap, any other is out of place: the session fails.
			assertEquals(VerisenseSession.Cause.REFUSED,
					s.enterDfuMode(VerisenseSession.Link.USB, 0).events.get(0).cause);
			assertEquals(State.FAILED, s.getState());
		}
	}

	@Test
	public void whatWouldNotWorkIsNotSent() throws IOException {
		try (VerisenseSession s = new VerisenseSession()) {
			Abi51Test.ready(s);
			for (int ms : new int[] { 0, VerisenseSession.THROUGHPUT_MAX_DURATION_MS + 1 }) {
				assertNotSent(s.runThroughputTest(ms, 1040), VerisenseSession.Operation.THROUGHPUT_TEST);
			}
			// A passkey that is set, as a read gives it: written back, nobody could pair with the device.
			byte[] readBack;
			try (VerisenseMessages m = new VerisenseMessages()) {
				readBack = m.buildProductionConfig(ID, 68, 10, 1, 2, 2, 1, "01", "123456", null, true);
			}
			Arrays.fill(readBack, 17, 23, (byte) 0);
			assertNotSent(s.writeProductionConfig(readBack, 1040), VerisenseSession.Operation.WRITE_PRODUCTION_CONFIG);
			assertNotSent(s.writeProductionConfig(new byte[0], 1040),
					VerisenseSession.Operation.WRITE_PRODUCTION_CONFIG);
			assertNotSent(s.uploadHubFirmware(new byte[12], VerisenseSession.Link.BLE, 1040),
					VerisenseSession.Operation.UPLOAD_HUB_FIRMWARE);
			assertEquals(State.READY, s.getState());
		}
	}

	@Test
	public void aHardwareTestsResultSaysWhichTest() throws IOException {
		try (VerisenseSession s = new VerisenseSession()) {
			Abi51Test.ready(s);
			for (VerisenseSession.HardwareTest test : VerisenseSession.HardwareTest.values()) {
				VerisenseSession.Output out = s.runHardwareTest(test, 68, 10, 1, 1040);
				assertArrayEquals(TraceReplayTest.unhex(String.format("280500%02x440a0100", test.code)),
						out.writes.get(0).bytes);
				List<VerisenseSession.Event> events = s.receive(TraceReplayTest.unhex("480000"), 1060).events;
				assertEquals(1, events.size());
				VerisenseSession.Event e = events.get(0);
				assertEquals(VerisenseSession.Event.Kind.OPERATION_RESULT, e.kind);
				assertEquals(VerisenseSession.Operation.HARDWARE_TEST, e.operation);
				assertEquals(test, e.hardwareTest);
				assertNull(e.debugCommand);
				assertTrue(e.complete);
				assertEquals("the hardware test " + test.libraryName + " passed", e.message);
			}
			// A debug command's result has its command, and no test.
			s.debugCommand(VerisenseSession.DebugCommand.CLEAR_PENDING_EVENTS, 1080);
			VerisenseSession.Event e = s.receive(TraceReplayTest.unhex("490000"), 1100).events.get(0);
			assertEquals(VerisenseSession.DebugCommand.CLEAR_PENDING_EVENTS, e.debugCommand);
			assertNull(e.hardwareTest);
		}
	}

	@Test
	public void theHubsFirmwareIsSentPageByPage() throws IOException {
		List<VerisenseSession.Event> events = new ArrayList<VerisenseSession.Event>();
		try (VerisenseSession s = new VerisenseSession()) {
			s.connect(1000);
			boolean uploading = false;
			for (String line : Files.readAllLines(HUB_FIRMWARE.toPath(), StandardCharsets.UTF_8)) {
				String[] call = line.split("\t");
				if (!call[0].equals("call")) {
					continue;
				}
				VerisenseSession.Output out;
				if (call[1].equals("uploadhubfirmware")) {
					if (uploading) {
						break; // The trace's next is a file that is not the hub's.
					}
					uploading = true;
					out = s.uploadHubFirmware(TraceReplayTest.unhex(call[4]), VerisenseSession.Link.USB,
							Long.parseLong(call[2]));
				} else if (call[1].equals("receive")) {
					out = s.receive(TraceReplayTest.unhex(call[3]), Long.parseLong(call[2]));
				} else if (call[1].equals("tick")) {
					out = s.tick(Long.parseLong(call[2]));
				} else {
					continue;
				}
				if (uploading) {
					for (VerisenseSession.Write w : out.writes) {
						assertTrue(w.withResponse);
					}
					events.addAll(out.events);
				}
			}
			assertEquals(State.READY, s.getState());
		}
		assertEquals(4, events.size());
		for (int page = 1; page <= 2; page++) {
			VerisenseSession.Event e = events.get(page - 1);
			assertEquals(VerisenseSession.Event.Kind.HUB_FIRMWARE_PROGRESS, e.kind);
			assertEquals(page, e.page);
			assertEquals(2, e.pages);
		}
		assertEquals(VerisenseSession.Event.Kind.HUB_FIRMWARE_VERSION, events.get(2).kind);
		assertEquals("50.4.4", events.get(2).message);
		assertEquals(VerisenseSession.Operation.UPLOAD_HUB_FIRMWARE, events.get(3).operation);
		assertTrue(events.get(3).complete);
		assertNull(events.get(3).hardwareTest);
		assertNull(events.get(3).debugCommand);
	}

	/** Nothing written, and one result that says why. */
	private static void assertNotSent(VerisenseSession.Output out, VerisenseSession.Operation operation) {
		assertTrue(out.writes.isEmpty());
		assertEquals(1, out.events.size());
		assertEquals(operation, out.events.get(0).operation);
		assertFalse(out.events.get(0).complete);
		assertTrue(out.events.get(0).message, out.events.get(0).message.startsWith("not sent"));
	}

	private static int defined(String header, String name) {
		return VerisenseSessionTest.defined(header, name);
	}

	/** What a refused call says. */
	private static String refused(Runnable call) {
		try {
			call.run();
		} catch (IllegalArgumentException expected) {
			return expected.getMessage();
		}
		fail("not refused");
		return null;
	}
}
