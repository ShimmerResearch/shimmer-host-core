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
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A Verisense's session and its operations, its connection's retries, its firmware update and its
 * attempts, and its calibration blob, as a host uses them; every trace and vector of each is replayed
 * by {@link TraceReplayTest} and {@link VerisenseVectorsTest}.
 */
public class VerisenseSessionTest {

	/**
	 * The operations refuse what they cannot take (C ABI 23): a debug command's argument out of its
	 * range and a hardware version or suite out of theirs, each an argument error that leaves the
	 * session as it was. Out of place, an operation fails the session.
	 */
	@Test
	public void theOperationsRefuseWhatTheyCannotTake() {
		try (VerisenseSession s = new VerisenseSession()) {
			assertRefused(() -> s.debugCommand(VerisenseSession.DebugCommand.LED_TEST, 256, 0, 0));
			assertRefused(() -> s.debugCommand(VerisenseSession.DebugCommand.LED_TEST, -1, 0, 0));
			assertRefused(() -> s.debugCommand(VerisenseSession.DebugCommand.IC_POWER_CONSUMPTION_TEST, 65536, 0, 0));
			assertRefused(() -> s.debugCommand(VerisenseSession.DebugCommand.IC_POWER_CONSUMPTION_TEST, 0, 65536, 0));
			assertRefused(() -> s.runFactoryTestReport(256, 9, 0, 0, 0));
			assertRefused(() -> s.runFactoryTestReport(68, 256, 0, 0, 0));
			assertRefused(() -> s.runFactoryTestReport(68, 9, 65536, 0, 0));
			assertRefused(() -> s.runFactoryTestReport(68, 9, 0, 256, VerisenseSession.REPORT_QUIET_MS, 0));
			// Nothing happened: the session is as it was made.
			assertEquals(State.DISCONNECTED, s.getState());
			assertEquals(-1, s.getNextDeadline());
			// Before the bootstrap, an operation is out of place: the session fails.
			VerisenseSession.Output out = s.readCalibration(0);
			assertTrue(out.writes.isEmpty());
			assertEquals(VerisenseSession.Cause.REFUSED, out.events.get(0).cause);
			assertEquals(State.FAILED, s.getState());
		}
	}

	/**
	 * The operations' events, operations, PPG LED test failures and debug commands, and the
	 * operations' constants, are the header's (C ABI 23).
	 */
	@Test
	public void theOperationsCodesAreTheHeaders() throws IOException {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		VerisenseSession.Event.Kind[] kinds = { VerisenseSession.Event.Kind.CALIBRATION,
				VerisenseSession.Event.Kind.PPG_LED_TEST_FAILED, VerisenseSession.Event.Kind.DEBUG_REPLY,
				VerisenseSession.Event.Kind.PAYLOAD_CRC_ERRORS, VerisenseSession.Event.Kind.FACTORY_TEST_REPORT_TEXT,
				VerisenseSession.Event.Kind.FACTORY_TEST_REPORT, VerisenseSession.Event.Kind.OPERATION_RESULT };
		int[] codes = { NativeLibrary.EVENT_VERISENSE_CALIBRATION, NativeLibrary.EVENT_VERISENSE_PPG_LED_TEST_FAILED,
				NativeLibrary.EVENT_VERISENSE_DEBUG_REPLY, NativeLibrary.EVENT_VERISENSE_PAYLOAD_CRC_ERRORS,
				NativeLibrary.EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT, NativeLibrary.EVENT_VERISENSE_FACTORY_TEST_REPORT,
				NativeLibrary.EVENT_VERISENSE_OPERATION_RESULT };
		for (int i = 0; i < kinds.length; i++) {
			assertEquals(kinds[i].name(), codes[i], defined(header, "SHIMMER_EVENT_VERISENSE_" + kinds[i].name()));
		}
		for (VerisenseSession.Operation o : VerisenseSession.Operation.values()) {
			assertEquals(o.name(), o.ordinal(), defined(header, "SHIMMER_VERISENSE_OPERATION_" + o.name()));
		}
		for (VerisenseSession.PpgLedTestFailure f : VerisenseSession.PpgLedTestFailure.values()) {
			assertEquals(f.name(), f.ordinal(), defined(header, "SHIMMER_VERISENSE_PPG_LED_TEST_" + f.name()));
		}
		for (VerisenseSession.DebugCommand c : VerisenseSession.DebugCommand.values()) {
			assertEquals(c.name(), c.code, defined(header, "SHIMMER_VERISENSE_DEBUG_" + c.name()));
			assertEquals(c, VerisenseSession.DebugCommand.of(c.code));
		}
		assertNull(VerisenseSession.DebugCommand.of(0x0E));
		assertEquals(VerisenseSession.PAYLOAD_CRC_CHECK_MOST, defined(header, "SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST"));
		assertEquals(VerisenseSession.REPORT_QUIET_MS, defined(header, "SHIMMER_VERISENSE_REPORT_QUIET_MS"));
		assertEquals(VerisenseSession.REPORT_QUIET_MIN_MS, defined(header, "SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS"));
	}

	/** A number the header defines, decimal or hex. */
	static int defined(String header, String name) {
		Matcher m = Pattern.compile("#define " + name + "\\s+(\\S+)").matcher(header);
		assertTrue(name, m.find());
		return Integer.decode(m.group(1));
	}

	private static void assertRefused(Runnable call) {
		try {
			call.run();
			fail("not refused");
		} catch (IllegalArgumentException expected) {
			// An argument error.
		}
	}

	@Test
	public void theBootstrapReadsTheProductionConfigurationFirst() {
		try (VerisenseSession s = new VerisenseSession()) {
			assertEquals(State.DISCONNECTED, s.getState());
			assertNull(s.getProductionConfig());
			assertNull(s.getOperationalConfig());
			VerisenseSession.Output out = s.connect(1000);
			assertEquals(1, out.writes.size());
			assertArrayEquals(new byte[] { 0x13, 0, 0 }, out.writes.get(0).bytes);
			assertFalse(out.writes.get(0).withResponse);
			assertEquals(VerisenseSession.Event.Kind.STATE_CHANGED, out.events.get(0).kind);
			assertEquals(State.CONNECTING, s.getState());
			assertEquals(4000, s.getNextDeadline());
			out = s.linkLost(1010);
			assertEquals(VerisenseSession.Cause.LINK_LOST, out.events.get(0).cause);
			assertEquals(State.FAILED, s.getState());
		}
	}

	@Test
	public void aCallOutOfPlaceFailsTheSession() {
		try (VerisenseSession s = new VerisenseSession()) {
			VerisenseSession.Output out = s.sync(1000);
			assertTrue(out.writes.isEmpty());
			assertEquals(VerisenseSession.Cause.REFUSED, out.events.get(0).cause);
			assertEquals("sync() called in state Disconnected", out.events.get(0).message);
		}
	}

	@Test
	public void aClosedSessionRefusesEveryCall() {
		VerisenseSession s = new VerisenseSession();
		s.close();
		s.close();
		try {
			s.connect(0);
			fail("a closed session");
		} catch (IllegalStateException e) {
			assertEquals("this VerisenseSession is closed", e.getMessage());
		}
	}

	@Test
	public void aConnectionIsRetriedAfterATimeoutAndNotOnceTheHostCancels() {
		try (VerisenseConnectRetry r = new VerisenseConnectRetry(VerisenseConnectRetry.DEFAULT_RETRIES)) {
			r.begin();
			assertEquals(VerisenseConnectRetry.Decision.AGAIN, r.failed(VerisenseSession.Cause.TIMEOUT));
			assertEquals(1, r.getRetry());
			assertEquals("request-timeout", r.getReason());
			assertEquals(VerisenseConnectRetry.Decision.GIVE_UP, r.failed(VerisenseSession.Cause.REFUSED));
			assertNull(r.getReason());
			assertEquals(VerisenseConnectRetry.Decision.GIVE_UP, r.failed(null));
			r.cancel();
			assertEquals(VerisenseConnectRetry.Decision.CANCELLED, r.failed(VerisenseSession.Cause.LINK_LOST));
		}
		try {
			new VerisenseConnectRetry(-1);
			fail("negative retries");
		} catch (IllegalArgumentException e) {
			// As it should be.
		}
	}

	@Test
	public void aPackageThatIsNotApplicationOnlyIsRefusedAtTheStart() {
		// An init packet that is not one at all: refused at the start, nothing sent.
		try (VerisenseDfu d = VerisenseDfu.serial(new byte[] { 1, 2, 3 }, new byte[10], 7, 0, 0)) {
			assertEquals(0, d.getWriteSize());
			List<VerisenseDfu.Step> steps = d.start(0);
			assertEquals(1, steps.size());
			VerisenseDfu.Outcome o = steps.get(0).outcome;
			assertFalse(o.complete || o.transient_ || o.cancelled);
			assertEquals(-1, o.result);
			assertEquals(-1, d.getNextDeadline());
		}
	}

	@Test
	public void theButtonlessEntryWritesItsRequestAndIsDoneWhenTheUnitDropsTheLink() {
		try (VerisenseDfu d = VerisenseDfu.buttonless()) {
			List<VerisenseDfu.Step> steps = d.start(0);
			assertEquals(VerisenseDfu.Step.Kind.WRITE, steps.get(0).kind);
			assertEquals(VerisenseDfu.Channel.BUTTONLESS, steps.get(0).channel);
			assertArrayEquals(new byte[] { 1 }, steps.get(0).bytes);
			assertTrue(d.written(steps.get(0).id, true, 5).isEmpty());
			assertTrue(d.cancel(6).isEmpty());
			VerisenseDfu.Outcome o = d.linkLost(10).get(0).outcome;
			assertTrue(o.complete);
			assertEquals("rebooting into its bootloader", o.message);
		}
	}

	@Test
	public void aDfuRefusesSettingsItCannotTake() {
		try {
			VerisenseDfu.serial(new byte[1], new byte[1], 256, 0, 0);
			fail("a PING id past a byte");
		} catch (IllegalArgumentException e) {
			// As it should be.
		}
	}

	@Test
	public void anotherAttemptIsMadeOnlyAfterOneWorthIt() {
		try (VerisenseDfuAttempts a = new VerisenseDfuAttempts(VerisenseDfuAttempts.Stage.TRANSFER,
				VerisenseDfuAttempts.DEFAULT_ATTEMPTS)) {
			assertEquals(1, a.getAttempt());
			assertEquals(3, a.getTotal());
			assertEquals(2, a.failed(false, false, true));
			assertEquals("Reconnecting to bootloader (attempt 2 of 3)...", a.getStatus());
			assertEquals(0, a.failed(false, false, false));
			assertNull(a.getStatus());
		}
	}

	@Test
	public void aUsbNackOfDfuModeSaysTheUpdateGoesOverBle() {
		assertTrue(VerisenseMessages.usbDfuRefused(0x76));
		assertFalse(VerisenseMessages.usbDfuRefused(0x46));
		try {
			VerisenseMessages.usbDfuRefused(256);
			fail("a header past a byte");
		} catch (IllegalArgumentException e) {
			// As it should be.
		}
		try (VerisenseMessages m = new VerisenseMessages()) {
			assertArrayEquals(new byte[] { 0x26, 0, 0 }, m.request(VerisenseMessages.Request.WRITE_DFU_MODE));
		}
	}

	@Test
	public void aSeededBlobReadsBackAsItsBytes() {
		try (VerisenseCalibration seed = VerisenseCalibration.seed(68, 9, 2, 0, 4)) {
			assertEquals(14, seed.blocks.size());
			assertEquals(1020, seed.getBytes().length);
			assertEquals(68, seed.hardwareMajor);
			assertTrue(seed.blocks.get(0).isDefault());
			assertEquals(VerisenseCalibration.LSM6DSV_ACCEL, seed.blocks.get(0).sensorId);
			try (VerisenseCalibration read = VerisenseCalibration.parse(seed.getBytes())) {
				assertArrayEquals(seed.getBytes(), read.getBytes());
				assertEquals(1, read.imu(VerisenseCalibration.LSM6DSV_ACCEL, 0).alignment[0][1], 0);
				assertNull(read.imu(VerisenseCalibration.LSM6DS3_ACCEL, 0));
			}
		}
		assertArrayEquals(new int[] { 39, 40, 41 }, VerisenseCalibration.calibrationSensors(61, 4));
		assertTrue(VerisenseCalibration.firmwareHasBlob(2, 0, 4));
		assertFalse(VerisenseCalibration.firmwareHasBlob(2, 0, 3));
		assertEquals(0x29B1, VerisenseCalibration.crc("123456789".getBytes()));
	}

	@Test
	public void aBlobWhoseLengthsDoNotAddUpIsRefused() {
		try {
			VerisenseCalibration.parse(new byte[4]);
			fail("too short");
		} catch (IllegalArgumentException e) {
			assertEquals("a calibration blob is at least 12 bytes; this is 4", e.getMessage());
		}
		try {
			VerisenseCalibration.seed(256, 0, 2, 0, 4);
			fail("a board past its field");
		} catch (IllegalArgumentException e) {
			// As it should be.
		}
	}
}
