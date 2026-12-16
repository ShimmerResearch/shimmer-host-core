package com.shimmerresearch.hostcore.verisense;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.util.Arrays;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.logandstream.Configuration;

/**
 * What the Verisense vectors do not show of the Java API: the refusals it adds, and a host's use of
 * the classes together (VerisenseVectorsTest replays every call's behaviour).
 */
public class VerisenseTest {

	/** The Java driver's default operational configuration, with Bluetooth, USB, the device and recording on. */
	private static final byte[] DEFAULTS = TraceReplayTest.unhex(
			"5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00"
					+ "183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001");

	@Test
	public void aHostReadsTheProductionConfigurationAndEditsTheOperationalOneOnItsBoard() {
		try (VerisenseMessages m = new VerisenseMessages()) {
			assertArrayEquals(new byte[] { 0x13, 0, 0 }, m.request(VerisenseMessages.Request.READ_PRODUCTION_CONFIG));
			List<VerisenseMessages.Received> received = m
					.receive(TraceReplayTest.unhex("330d005a985801260918400101025b00"));
			assertEquals(1, received.size());
			assertEquals(0x33, received.get(0).header);
			VerisensePayload p = m.parsePayload(VerisensePayload.Kind.PRODUCTION_CONFIG, received.get(0).payload);
			assertEquals("180926015898", p.fields.text("verisense_id"));
			assertTrue(p.entries.isEmpty());
			assertFalse(p.fields.has("charger_chip"));
			try (VerisenseOperationalConfig c = new VerisenseOperationalConfig(DEFAULTS,
					(int) p.fields.number("hardware_major"), (int) p.fields.number("hardware_minor"),
					(int) p.fields.number("firmware_major"), (int) p.fields.number("firmware_minor"),
					(int) p.fields.number("firmware_internal"))) {
				assertEquals(92, c.getBytes().length);
				for (Setting s : c.getSettings()) {
					assertFalse(s.isText);
					assertNull(s.readOnly);
				}
				assertEquals(Arrays.asList("accel1_rate set to 4"), c.setSensorEnabled("accel1", true));
				byte[] write = m.writeOperationalConfig(c.getBytes());
				assertEquals(0x24, write[0]);
				assertEquals(95, write.length);
			}
			// Firmware v1.02.091 has no BLE link reads.
			try {
				m.readBleLinkParameters(TraceReplayTest.unhex("5a985801260918400101025b00"));
				fail("refused");
			} catch (IllegalArgumentException e) {
				assertTrue(e.getMessage(), e.getMessage().contains("1.4.23"));
			}
		}
	}

	@Test
	public void aRequestThatTakesSomethingIsBuiltByItsOwnMethod() {
		try (VerisenseMessages m = new VerisenseMessages()) {
			for (VerisenseMessages.Request r : Arrays.asList(VerisenseMessages.Request.WRITE_TIME,
					VerisenseMessages.Request.WRITE_OPERATIONAL_CONFIG,
					VerisenseMessages.Request.READ_BLE_LINK_PARAMETERS)) {
				try {
					m.request(r);
					fail(r.toString());
				} catch (IllegalArgumentException expected) {
				}
			}
			assertEquals(10, m.writeTime(0).length);
		}
	}

	@Test
	public void aClosedObjectRefusesEveryCall() {
		VerisenseMessages m = new VerisenseMessages();
		m.close();
		m.close();
		try {
			m.reset();
			fail("closed");
		} catch (IllegalStateException expected) {
		}
		VerisenseOperationalConfig c = new VerisenseOperationalConfig(DEFAULTS, 61, 1, 2, 1, 3);
		c.close();
		try {
			c.getBytes();
			fail("closed");
		} catch (IllegalStateException expected) {
		}
		try {
			new VerisenseOperationalConfig(DEFAULTS, 65, 1, 2, 1, 3).close();
			fail("not a Verisense board");
		} catch (IllegalArgumentException expected) {
		}
	}

	/** A stream payload of the LIS2DW12's whole FIFO, 32 samples of zeros, its last at these ticks. */
	private static byte[] accel1Payload(int ticks) {
		byte[] p = new byte[4 + 192 + 2];
		p[0] = 0x02;
		p[1] = (byte) ticks;
		p[2] = (byte) (ticks >> 8);
		p[3] = (byte) (ticks >> 16);
		return p;
	}

	@Test
	public void aHostDecodesAStreamWithTheConfigurationItWasMadeWith() {
		try (VerisenseOperationalConfig c = new VerisenseOperationalConfig(DEFAULTS, 61, 4, 1, 2, 110)) {
			c.setSensorEnabled("accel1", true);
			try (VerisenseDataStream s = new VerisenseDataStream(c)) {
				// The stream holds a copy: turning the sensor off afterwards does not reach it.
				c.setSensorEnabled("accel1", false);
				VerisenseDataBlock first = s.decode(accel1Payload(32768));
				assertEquals(2.0, first.fields.number("sensor_id"), 0);
				assertEquals(1000.0, first.fields.number("end_time_ms"), 0);
				assertFalse(first.fields.has("continuous"));
				assertEquals(32, first.times.length);
				assertEquals(1000.0, first.times[31], 0);
				assertEquals(Arrays.asList("Accel1_X", "Accel1_Y", "Accel1_Z"),
						Arrays.asList(first.channels.get(0).name, first.channels.get(1).name, first.channels.get(2).name));
				assertEquals("m/(s^2)", first.channels.get(0).units);
				assertTrue(first.channels.get(0).hasRaw);
				assertArrayEquals(first.calibrated(1), first.calibrated("Accel1_Y"), 0);
				assertArrayEquals(new double[32], first.raw("Accel1_Z"), 0);
				VerisenseDataBlock next = s.decode(accel1Payload(32768 + 1311));
				assertTrue(next.fields.has("continuous"));
				try {
					first.calibrated("Gyro_X");
					fail("no such channel");
				} catch (IllegalArgumentException expected) {
				}
				try {
					s.decode(new byte[] { 0x02, 0, 0, 0, 0 });
					fail("too short");
				} catch (IllegalArgumentException e) {
					assertTrue(e.getMessage(), e.getMessage().contains("at least 6 bytes"));
				}
				s.close();
				try {
					s.decode(accel1Payload(0));
					fail("closed");
				} catch (IllegalStateException expected) {
				}
			}
		}
	}

	@Test
	public void aFileIsAlwaysReadWithWhatItCannotReadAsItsProblems() {
		VerisenseDataFile none = VerisenseDataFile.read(new byte[0]);
		assertTrue(none.payloads.isEmpty() && none.problems.isEmpty());
		VerisenseDataFile cut = VerisenseDataFile.read(new byte[] { 0, 0, 10, 0 });
		assertTrue(cut.payloads.isEmpty());
		assertEquals(1, cut.problems.size());
		assertEquals("CUT_SHORT", cut.problems.get(0).text("kind"));
		assertEquals(4.0, cut.problems.get(0).number("available"), 0);
		assertTrue(VerisenseDataFile.recoverRtc(Arrays.<byte[]> asList()).isEmpty());
		assertEquals(2, VerisenseDataFile.recoverRtc(Arrays.asList(new byte[0], new byte[0])).size());
	}
}
