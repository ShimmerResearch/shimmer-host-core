package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.function.Function;

import org.junit.After;
import org.junit.Test;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.DeviceIdentity;

/**
 * The ExG card's logic (bindings/CAPTURE.md, "The ExG card") and the editor's held rows, on the
 * recorded sensor's configuration taken as a Shimmer3R with an ECG/EMG/Resp board (SR47: expansion
 * board 47, revision 8, special 1), which the recording lacks, as the TypeScript app's check takes it.
 * Nothing is written.
 */
public class ExgCardTest {

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private Device device;

	@After
	public void disconnect() {
		if (device != null) {
			device.disconnect();
		}
	}

	/** The recorded sensor, connected: its identity. */
	private DeviceIdentity connect() throws IOException {
		device = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), false, log::add);
		assertTrue(device.connect());
		DeviceIdentity id = device.identity();
		assertNotNull(id);
		return id;
	}

	/** Configuration bytes taken as this device's with an SR47 board (47, revision 8, special 1), the event channel and audio said. */
	private static Function<byte[], Configuration> sr47(DeviceIdentity id) {
		return bytes -> ExgCard.taken(bytes, id.hardwareVersion, id.firmwareMajor, id.firmwareMinor, id.firmwareInternal, 47, 8, 1, true, true);
	}

	private static String gain(Configuration c) {
		for (Setting s : ExgCard.front(c)) {
			if (s.key.equals("exg_gain")) {
				return ExgCard.shownValue(c, s);
			}
		}
		throw new AssertionError("no exg_gain");
	}

	private static String sensors(Configuration c) {
		List<String> on = new ArrayList<String>();
		for (String key : c.getSensors()) {
			if (ExgCard.isExgSensor(key) && c.isSensorEnabled(key)) {
				on.add(key);
			}
		}
		return String.join(",", on);
	}

	@Test
	public void theRecordingsOwnBoardHasNoCardAndHoldsTheExgSensorsWithTheBoardsThatCarryThem() throws IOException {
		DeviceIdentity id = connect();
		try (Configuration c = device.editConfiguration()) {
			assertFalse(ExgCard.shown(c));
			assertFalse(ExgCard.onCard(false, "exg_gain"));
			FormRows.Held ecg = null;
			for (FormRows.Held h : FormRows.heldSensors(c, false, Configure::sensorName)) {
				assertFalse(h.key + " is on the board", c.getSensors().contains(h.key));
				if (h.key.equals("ecg")) {
					ecg = h;
				}
			}
			assertNotNull("ECG held on " + id.expansionBoardId, ecg);
			assertEquals("ECG", ecg.name);
			assertTrue(ecg.why, ecg.why.contains("ECG/EMG/Resp (SR47)"));
			// The TCXO is always held, with why; a held setting is never also listed.
			boolean tcxo = false;
			for (FormRows.Held h : FormRows.heldSettings(c)) {
				tcxo |= h.key.equals("tcxo") && h.why.contains("firmware clears");
				for (Setting s : c.getSettings()) {
					assertFalse(h.key, s.key.equals(h.key));
				}
			}
			assertTrue(tcxo);
			for (String row : FormRows.rates(c, Configure::sensorName)) {
				assertTrue(row, row.matches(".+: [0-9.]+ Hz, (keeps up with|slower than) the [0-9.]+ Hz stream"));
			}
		}
	}

	@Test
	public void onAnSr47TheCardOffersOffAndEachModeAndTheBanksFollowTheEdit() throws IOException {
		Function<byte[], Configuration> id = sr47(connect());
		Configuration c = id.apply(device.deviceConfiguration());
		try {
			assertTrue(ExgCard.shown(c));
			List<String> keys = new ArrayList<String>();
			List<String> labels = new ArrayList<String>();
			for (ExgCard.Choice m : ExgCard.choices(c)) {
				keys.add(m.sensor + (m.chosen ? "*" : ""));
				labels.add(m.label);
			}
			assertEquals("*,ecg,emg,exg_test,exg_respiration,exg_three_unipolar", String.join(",", keys));
			assertEquals("Off,ECG,EMG,Test signal,Respiration,Three unipolar inputs", String.join(",", labels));
			assertEquals("The chips hold: Off.", ExgCard.holds(c, Configure::sensorName));
			// The gain and resolution up front, the rest under Advanced, none of them in the settings list.
			List<String> front = new ArrayList<String>();
			for (Setting s : ExgCard.front(c)) {
				front.add(s.key);
			}
			assertEquals("exg_gain,exg_resolution", String.join(",", front));
			List<String> advanced = new ArrayList<String>();
			for (Setting s : ExgCard.advanced(c)) {
				advanced.add(s.key);
			}
			assertTrue(advanced.toString(), advanced.contains("exg_rate") && advanced.contains("exg_reference_electrode")
					&& advanced.contains("exg_respiration_detect_freq") && !advanced.contains("exg_gain"));
			assertTrue(ExgCard.onCard(true, "exg_rate"));
			assertFalse(ExgCard.onCard(true, "gyro_range"));
			for (FormRows.Held h : FormRows.heldSensors(c, true, Configure::sensorName)) {
				assertFalse(h.key + " is the card's", ExgCard.isExgSensor(h.key));
			}

			c.setExgMode(keys.indexOf("ecg") - 1);
			assertEquals("ecg", sensors(c));
			c.setExgMode(keys.indexOf("emg") - 1);
			assertEquals("emg", sensors(c));
			assertEquals("emg", ExgCard.holdsSensor(c));
			assertEquals("The chips hold: EMG.", ExgCard.holds(c, Configure::sensorName));
			assertTrue(ExgCard.choices(c).get(2).chosen);

			// The test signal at the Java driver's gain 1: 0x15 in CH1SET and CH2SET, bytes 3 and 4 of each bank.
			c.setExgMode(keys.indexOf("exg_test") - 1);
			byte[] now = c.getBytes();
			String[] test = { ExgCard.bankHex(now, 0), ExgCard.bankHex(now, 1) };
			for (String bank : test) {
				String[] b = bank.split(" ");
				assertEquals(bank, 10, b.length);
				assertEquals(bank, "15", b[3]);
				assertEquals(bank, "15", b[4]);
			}
			assertEquals("1", gain(c));

			// Chip 1's bank edited by hand: CH1SET and CH2SET at 0x05 is gain 6, and the card follows.
			String[] edited = test[0].split(" ");
			edited[3] = "05";
			edited[4] = "0x05";
			Configuration next = ExgCard.withBank(c, 0, String.join(" ", edited), id);
			c.close();
			c = next;
			assertEquals("6", gain(c));
			assertEquals("05", ExgCard.bankHex(c.getBytes(), 0).split(" ")[3]);
			assertEquals(test[1], ExgCard.bankHex(c.getBytes(), 1));
			// The event channel and audio said again, so their settings are listed as the device's edit lists them.
			assertTrue(FormRows.heldSettings(c).toString(), c.settingGate("button_mode") == null);

			// A bank that is not 10 bytes of hex is refused, and changes nothing.
			byte[] before = c.getBytes();
			for (String bad : new String[] { "zz", "", "00 11 22", "00 11 22 33 44 55 66 77 88 99 aa", "000 11 22 33 44 55 66 77 88 99" }) {
				try {
					ExgCard.withBank(c, 1, bad, id).close();
					fail("taken: " + bad);
				} catch (IllegalArgumentException e) {
					assertEquals(ExgCard.BANK_FORM, e.getMessage());
				}
			}
			assertArrayEquals(before, c.getBytes());

			c.setExgMode(-1);
			assertEquals("", sensors(c));
			assertEquals("The chips hold: Off.", ExgCard.holds(c, Configure::sensorName));
		} finally {
			c.close();
		}
	}

	@Test
	public void customShowsOnlyWhileHeld() throws IOException {
		try (Configuration c = sr47(connect()).apply(device.deviceConfiguration())) {
			List<Configuration.ExgMode> modes = c.getExgModes();
			for (int i = 0; i < modes.size(); i++) {
				if (!ExgCard.HELD_ONLY.contains(modes.get(i).sensor)) {
					continue;
				}
				c.setExgMode(i);
				boolean offered = false;
				for (ExgCard.Choice m : ExgCard.choices(c)) {
					offered |= m.sensor.equals(modes.get(i).sensor) && m.chosen;
				}
				assertTrue(modes.get(i).sensor + " shown while held", offered);
				c.setExgMode(-1);
				for (ExgCard.Choice m : ExgCard.choices(c)) {
					assertFalse(m.sensor + " not offered", m.sensor.equals(modes.get(i).sensor));
				}
			}
		}
	}

	@Test
	public void banksAreHexOfConfigurationBytesTenToTwentyNine() {
		byte[] bytes = new byte[40];
		for (int i = 0; i < bytes.length; i++) {
			bytes[i] = (byte) (i * 9);
		}
		assertEquals("5a 63 6c 75 7e 87 90 99 a2 ab", ExgCard.bankHex(bytes, 0));
		assertEquals("b4 bd c6 cf d8 e1 ea f3 fc 05", ExgCard.bankHex(bytes, 1));
		assertArrayEquals(new byte[] { 2, (byte) 0xa0, 0x10, 0x40, 0x40, 0x2d, 0, 0, 2, 3 }, ExgCard.parseBank("02 a0 10 40 40 2d 00 00 02 03"));
		assertArrayEquals(new byte[] { 2, (byte) 0xa0, 0x10, 0x40, 0x40, 0x2d, 0, 0, 2, 3 }, ExgCard.parseBank("0x02,0xA0,10;40 40-2D 0 0 2 3"));
	}

	@Test
	public void ratesAreShownAsTheyAre() {
		assertEquals("51.2", FormRows.number(51.2));
		assertEquals("1000", FormRows.number(1000));
		assertEquals("8.533", FormRows.number(8.533333));
	}
}
