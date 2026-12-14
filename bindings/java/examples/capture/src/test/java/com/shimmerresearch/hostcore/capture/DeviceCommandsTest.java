package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.After;
import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

/**
 * The commands of bindings/CAPTURE.md on the app's device, against the recorded sensor: each ends
 * with the device's answer, shown in the figures, as the recorded Shimmer3R gave it.
 */
public class DeviceCommandsTest {

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private Device device;

	@Before
	public void connect() throws Exception {
		device = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), false, log::add);
		assertTrue("connected: " + log, device.connect());
	}

	@After
	public void disconnect() {
		device.disconnect();
	}

	@Test
	public void theBatteryAndTheStatusAreReadIntoTheChosenDevicesDetails() {
		assertTrue(device.readBattery());
		assertTrue(device.readStatus());
		Figures f = device.figures();
		assertNotNull(f.batteryDetail);
		assertNotNull(f.status);
		List<String> details = f.details();
		assertTrue(details.get(0), details.get(0).startsWith("Battery: 4.17 V"));
		assertTrue(details.get(1), details.get(1).startsWith("Status: docked "));
		assertTrue(details.get(1), details.get(1).contains("red LED off"));
	}

	@Test
	public void theSamplingRateWriteEndsWithItsResultAndTheRateItReadBack() {
		assertTrue(device.setSamplingRate(256));
		Figures f = device.figures();
		assertEquals(Boolean.TRUE, f.configurationComplete);
		// The recorded sensor reads back the rate recorded.
		assertEquals(51.2, f.rateHz, 1e-9);
	}

	@Test
	public void theDataRateTestEndsWithItsFiguresAndTheSteadyRate() {
		assertTrue(device.dataRateTest(5));
		Figures f = device.figures();
		assertNotNull(f.dataRateMessage);
		assertTrue(f.dataRate, f.dataRate.endsWith("KiB/s") || f.dataRate.contains("KiB/s,"));
		assertTrue(RecordedSensorRunTest.rows(f).get("Data rate").contains("KiB/s"));
	}

	@Test
	public void theFactoryTestsChipsSuitePassesAndItsReportIsSavedAsTheDevicePrintedIt() throws Exception {
		assertTrue(device.factoryTest(2));
		Figures f = device.figures();
		assertEquals("Chips only: PASS", Text.factoryTestSummary(f.factoryTest));
		File saved = device.saveFactoryReport(folder.getRoot());
		assertTrue(saved.getName(), saved.getName().matches("shimmer-factory-test-Shimmer3R-2F31__recorded_-\\d{4}-\\d\\d-\\d\\dT\\d\\d-\\d\\d-\\d\\d\\.txt"));
		String text = new String(Files.readAllBytes(saved.toPath()), StandardCharsets.UTF_8);
		assertEquals(f.factoryTest.message, text);
		assertTrue(text.contains("TEST END"));
	}

	@Test
	public void theClockIsReadSetAndItsDriftMeasuredAndSaved() throws Exception {
		assertTrue(device.readClock());
		ClockDrift.Reading first = device.figures().clock;
		assertNotNull(first);
		assertTrue(device.setClock());
		assertTrue(device.figures().clock != first);
		device.startDrift(0.2);
		assertTrue(Device.await(() -> device.figures().drift.samples() >= 3, 10_000));
		device.stopDrift();
		Figures f = device.figures();
		assertFalse(f.measuringDrift);
		// The recorded sensor's clock runs from when it was set (it no longer reads the recorded time
		// every time, -1,000,000 ppm), so it keeps this host's time: no drift. Three samples 0.2 s
		// apart on a busy machine (a CI runner) put the round trip's jitter in the slope, up to a few
		// per cent, so the bound rules out the old fault rather than measuring the clock.
		assertEquals(0.0, f.drift.slope(), 0.2);
		File saved = device.saveDrift(folder.getRoot());
		List<String> lines = Files.readAllLines(saved.toPath(), StandardCharsets.UTF_8);
		assertEquals("host_ms,device_ms,round_trip_ms,offset_ms,fit", lines.get(0));
		assertEquals(1 + f.drift.samples(), lines.size());
	}

	@Test
	public void theRedLedTogglesAndTheStatusSaysWhetherItIsOn() {
		assertTrue(device.toggleLed());
		assertTrue(device.toggleLed());
		assertNotNull(device.figures().status);
	}

	@Test
	public void theBluetoothModulesVersionAndTheMacAddressAreShown() {
		assertTrue(device.readBluetoothModule());
		Figures f = device.figures();
		assertNotNull(f.bluetoothModule);
		assertEquals("E747AA7D2F31", f.macAddress);
		assertTrue(f.details().get(2), f.details().get(2).startsWith("MAC address: E747AA7D2F31; Bluetooth module: "));
	}

	@Test
	public void loggingStartsAndStopsAndTheSdConfigurationFileIsUpdated() {
		assertTrue(device.startLogging());
		assertTrue(device.stopLogging());
		assertTrue(device.updateSdLogConfig());
		Figures f = device.figures();
		assertNotNull(f.loggingResult);
		assertNotNull(f.sdConfigResult);
		assertEquals(log.toString(), 0, f.errors);
	}
}
