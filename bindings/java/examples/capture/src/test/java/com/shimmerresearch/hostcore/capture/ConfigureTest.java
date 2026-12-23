package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

import org.junit.After;
import org.junit.Test;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.logandstream.Configuration;

/** The configuration editor's words, and a configuration edited and written as bindings/CAPTURE.md has it. */
public class ConfigureTest {

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private Device device;

	@After
	public void disconnect() {
		if (device != null) {
			device.disconnect();
		}
	}

	@Test
	public void theSensorsAreNamedAsTheSpecNamesThemAndByTheirKeyOtherwise() {
		assertEquals("Low-noise accelerometer", Configure.sensorName("accel_ln"));
		assertEquals("Skin temperature probe", Configure.sensorName("skin_temperature_probe"));
		assertEquals("new_sensor", Configure.sensorName("new_sensor"));
		assertEquals(26, Configure.SENSOR_NAMES.size());
	}

	@Test
	public void theJavaDriversHtmlLabelsAreMadePlain() {
		assertEquals("SD Log Recording Only", Configure.plainLabel("<html>SD Log Recording<br>Only</html>"));
		assertEquals("a b", Configure.plainLabel("<html>a<BR/>b</html>"));
		assertEquals("Gyro Range", Configure.plainLabel("Gyro Range"));
	}

	@Test
	public void theBytesAnEditChangesAreCountedWithAnyDifferenceInLength() {
		assertEquals(0, Configure.changedBytes(new byte[] { 1, 2, 3 }, new byte[] { 1, 2, 3 }));
		assertEquals(2, Configure.changedBytes(new byte[] { 9, 2, 9 }, new byte[] { 1, 2, 3 }));
		assertEquals(3, Configure.changedBytes(new byte[] { 1, 9 }, new byte[] { 1, 2, 3, 4 }));
	}

	/** The first field after {@code prefix}'s fields in the first line of a trace that starts with them, as bytes. */
	private static byte[] traceBytes(String trace, int field, String... prefix) throws IOException {
		File file = new File(RecordingTest.TRACES, "logandstream/" + trace + ".trace");
		for (String line : Files.readAllLines(file.toPath(), StandardCharsets.UTF_8)) {
			String[] f = line.split("\t", -1);
			if (f.length > field && Arrays.asList(f).subList(0, prefix.length).equals(Arrays.asList(prefix)) && !f[field].equals("-")) {
				byte[] bytes = new byte[f[field].length() / 2];
				for (int i = 0; i < bytes.length; i++) {
					bytes[i] = (byte) Integer.parseInt(f[field].substring(2 * i, 2 * i + 2), 16);
				}
				return bytes;
			}
		}
		throw new AssertionError("nothing in " + file);
	}

	@Test
	public void theCardsCalibrationFileIsNamedForTheUnitsMac() {
		assertEquals("calib_2F31", Configure.calibrationFileName("E747AA7D2F31"));
		assertEquals("calib_2F31", Configure.calibrationFileName("e7:47:aa:7d:2f:31"));
		assertNull(Configure.calibrationFileName(null));
		assertNull(Configure.calibrationFileName("2F3"));
	}

	@Test
	public void aDockedUnitsCardCalibrationFileIsGivenToTheEdit() throws Exception {
		device = new Device(RecordedSensor.USB_NAME, RecordedSensor.forUsb(RecordingTest.TRACES), true, log::add);
		assertTrue("connected: " + log, device.connect());
		String mac = device.figures().macAddress;
		String own = Configure.calibrationFileName(mac);
		assertNotNull(mac, own);
		// A recorded Shimmer3R's dump, as its card's file holds it, and a Shimmer3's.
		byte[] shimmer3r = traceBytes("calibration_dump_read_again", 1, "calibdump");
		byte[] shimmer3 = traceBytes("dock_range_change_with_the_cards_calibration_file", 4, "call", "hostcalibrations");
		try (Configuration c = device.editConfiguration()) {
			assertNotNull(log.toString(), c);
			byte[] before = c.getBytes();
			List<String> lines = new ArrayList<String>();
			assertEquals(0, Configure.giveCalibrationFile(c, own, shimmer3, mac, lines));
			assertEquals(Arrays.asList("Calibration file " + own + " is not this device's calibration dump: nothing taken"), lines);
			assertNull("nothing taken", c.getCalibrationDump());

			lines.clear();
			String lower = own.toLowerCase(Locale.ROOT);
			int taken = Configure.giveCalibrationFile(c, lower, shimmer3r, mac, lines);
			assertTrue(taken + " records", taken > 0);
			assertEquals("its name, whatever its case: no warning", Arrays.asList("Calibration file " + lower + ": " + taken + " records taken"),
					lines);

			lines.clear();
			assertEquals(taken, Configure.giveCalibrationFile(c, "calib_0000", shimmer3r, mac, lines));
			assertEquals(Arrays.asList("WARN calib_0000 is not named for this unit (" + own + ")",
					"Calibration file calib_0000: " + taken + " records taken"), lines);
			assertArrayEquals("the file changes no byte", before, c.getBytes());
			assertNotNull(c.getCalibrationDump());
		}
	}

	@Test
	public void aSensorTurnedOnAndTheGyrosRangeChangedAreWrittenAndReadBack() throws Exception {
		device = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), false, log::add);
		assertTrue(device.connect());
		byte[] bytes;
		int changed;
		try (Configuration c = device.editConfiguration()) {
			assertNotNull(c);
			assertFalse(c.getSettings().isEmpty());
			String off = null;
			for (String key : c.getSensors()) {
				if (!c.isSensorEnabled(key)) {
					off = key;
					break;
				}
			}
			assertNotNull("a sensor that is off", off);
			c.setSensorEnabled(off, true);
			long range = c.get("gyro_range");
			for (Setting s : c.getSettings()) {
				if (s.key.equals("gyro_range")) {
					for (SettingOption o : s.options) {
						if (o.value != range) {
							c.set("gyro_range", o.value);
							break;
						}
					}
				}
			}
			bytes = c.getBytes();
			changed = Configure.changedBytes(bytes, device.deviceConfiguration());
		}
		assertTrue("bytes changed: " + changed, changed > 0);
		int writes = device.figures().configurationWrites;
		assertTrue(device.writeConfiguration(bytes));
		Figures f = device.figures();
		assertEquals(Boolean.TRUE, f.configurationComplete);
		assertEquals(writes + 1, f.configurationWrites);
		assertEquals(log.toString(), 0, f.errors);
		// The recorded sensor says what it is when it connects, and after the write that it kept nothing.
		assertTrue(device.recorded());
		assertTrue(log.toString(), log.contains(Device.RECORDED_NOTE));
		assertTrue(log.toString(), Device.await(() -> log.contains(Device.RECORDED_WRITE_NOTE), 2000));
	}

	@Test
	public void changedExgRegistersAreWrittenFirstByTheirOwnCommand() throws Exception {
		// The trace that wrote them, with the answer to the event markers' probe asked at READY.
		RecordedSensor sensor = new RecordedSensor(
				RecordedSensor.read(RecordingTest.TRACES, Arrays.asList("exg_registers_written", "events_and_audio_view")),
				"Recorded");
		device = new Device(RecordedSensor.NAME, sensor, false, log::add);
		assertTrue(device.connect());
		assertTrue(log.toString(), device.figures().ready());
		byte[] bytes = device.deviceConfiguration();
		// The two chips' registers the trace wrote (configuration bytes 10-29).
		byte[] registers = RecordedSensor.unhex("00a81040402d00000203" + "00a01040470000000201");
		System.arraycopy(registers, 0, bytes, 10, 20);
		int before = sensor.writes().size();
		assertTrue(device.writeConfiguration(bytes));
		List<byte[]> writes = sensor.writes().subList(before, sensor.writes().size());
		assertEquals("6100000a00a81040402d00000203", RecordedSensor.hex(writes.get(0)));
		assertEquals("6101000a00a01040470000000201", RecordedSensor.hex(writes.get(1)));
		assertEquals(log.toString(), 0, device.figures().errors);
	}
}
