package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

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
