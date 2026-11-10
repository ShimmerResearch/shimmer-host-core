package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.util.List;

import org.junit.Test;

/**
 * A Verisense's session, its connection's retries, its firmware update and its attempts, and its
 * calibration blob, as a host uses them; every trace and vector of each is replayed by
 * {@link TraceReplayTest} and {@link VerisenseVectorsTest}.
 */
public class VerisenseSessionTest {

	@Test
	public void theBootstrapReadsTheProductionConfigurationFirst() {
		try (VerisenseSession s = new VerisenseSession()) {
			assertEquals(LogAndStreamProtocol.State.DISCONNECTED, s.getState());
			assertNull(s.getProductionConfig());
			assertNull(s.getOperationalConfig());
			VerisenseSession.Output out = s.connect(1000);
			assertEquals(1, out.writes.size());
			assertArrayEquals(new byte[] { 0x13, 0, 0 }, out.writes.get(0).bytes);
			assertFalse(out.writes.get(0).withResponse);
			assertEquals(VerisenseSession.Event.Kind.STATE_CHANGED, out.events.get(0).kind);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, s.getState());
			assertEquals(4000, s.getNextDeadline());
			out = s.linkLost(1010);
			assertEquals(VerisenseSession.Cause.LINK_LOST, out.events.get(0).cause);
			assertEquals(LogAndStreamProtocol.State.FAILED, s.getState());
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
