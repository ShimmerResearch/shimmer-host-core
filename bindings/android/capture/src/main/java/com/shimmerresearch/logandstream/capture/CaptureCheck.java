package com.shimmerresearch.logandstream.capture;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.Supplier;

import com.shimmerresearch.logandstream.Calibration;
import com.shimmerresearch.logandstream.Configuration;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.Names;
import com.shimmerresearch.logandstream.SdEntry;

/**
 * The check bindings/CAPTURE.md asks of every Capture app ("Checked with no hardware"): every
 * command the app has driven on one device, failing on any error. The instrumented test runs it
 * against the recorded sensor.
 */
final class CaptureCheck {

	private CaptureCheck() {
	}

	/**
	 * Connect and handshake, read the battery and the status, start, record and check the CSV, stop,
	 * write the sampling rate, edit the configuration (a sensor turned on, the gyro's range changed)
	 * and write it, read the calibrations and write one, start and stop logging and update the SD
	 * configuration file, read the names, write, preview and restore them and arm the reboot on
	 * disconnect, read the SD card, go down to a session, download its files and delete them, run the
	 * data-rate test, run the factory test's chips suite and save its report, read the Bluetooth
	 * module's version, the MAC and the clock, set the clock, toggle the red LED twice, measure the
	 * clock drift and save it, update the Bluetooth module (the recorded sensor only), disconnect,
	 * connect again.
	 *
	 * @param links  a new link to the device, open, for each connection
	 * @param folder where the files go
	 * @return what failed, in words; empty if nothing did
	 */
	static List<String> run(Supplier<CaptureLink> links, String name, File folder, double streamSeconds, Consumer<String> say)
			throws InterruptedException {
		List<String> problems = new ArrayList<String>();
		Device.Listener logs = new Device.Listener() {
			@Override
			public void onLog(LogEntry entry) {
				say.accept("  " + entry.line());
			}

			@Override
			public void onSample(double[] values) {
			}
		};
		Step step = (what, ok) -> {
			say.accept((ok ? "ok   " : "FAIL ") + what);
			if (!ok) {
				problems.add(what);
			}
		};
		CaptureLink link = links.get();
		boolean recorded = link instanceof RecordedSensor;
		Device device = new Device(name, link, logs);
		boolean connected = device.connect();
		DeviceFigures f = device.figures();
		step.check("connect and handshake: " + (f.hardware == null ? "-" : f.hardware), connected && f.ready());
		if (!connected) {
			return problems;
		}

		step.check("read battery", device.readBattery() && device.figures().batteryDetail != null);
		step.check("read status", device.readStatus() && device.figures().status != null);

		step.check("start", device.startStreaming());
		File file = null;
		try {
			file = device.startRecording(folder);
		} catch (IOException e) {
			step.check("record: " + e.getMessage(), false);
		}
		Thread.sleep((long) (streamSeconds * 1000));
		f = device.figures();
		device.stopRecording();
		int rows = device.figures().recordedRows;
		step.check("stream " + CsvFiles.number(streamSeconds) + " s: " + f.samples + " samples, " + f.missing + " missing, reception "
				+ Text.number(f.reception, 2) + " %", f.samples > 0 && f.missing == 0);
		step.check("record: " + rows + " rows in " + (file == null ? "no file" : file.getName()),
				file != null && CsvFiles.isWhole(file, rows));
		step.check("stop", device.stopStreaming());

		double rate = device.figures().rateHz;
		boolean written = device.setSamplingRate(rate == 256 ? 51.2 : 256);
		step.check("write the sampling rate: " + device.figures().configurationResult, written);

		try (Configuration c = device.editConfiguration()) {
			if (c == null) {
				step.check("the configuration: none to edit", false);
			} else {
				List<Configuration.Setting> settings = c.getSettings();
				List<String> sensors = c.getSensors();
				step.check("the configuration: " + settings.size() + " settings, " + sensors.size() + " sensors, problems "
						+ c.getProblems(), !settings.isEmpty() && !sensors.isEmpty());
				String off = null;
				for (String k : sensors) {
					if (!c.isSensorEnabled(k)) {
						off = k;
						break;
					}
				}
				List<String> noted = off == null ? new ArrayList<String>() : c.setSensorEnabled(off, true);
				for (Configuration.Setting s : c.getSettings()) {
					if (s.key.equals("gyro_range") && s.readOnly == null) {
						long now = c.get(s.key);
						for (Configuration.SettingOption o : s.options) {
							if (o.value != now) {
								c.set(s.key, o.value);
								break;
							}
						}
					}
				}
				int changed = Text.changedBytes(c.getBytes(), device.deviceConfiguration());
				boolean ok = device.writeConfiguration(c.getBytes());
				f = device.figures();
				step.check("write the configuration (" + (off == null ? "no sensor" : Text.sensorName(off)) + " on"
						+ (noted.isEmpty() ? "" : ", " + String.join("; ", noted)) + ", the gyro's range; " + changed + " bytes): "
						+ f.configurationResult, ok && changed > 0 && Boolean.TRUE.equals(f.configurationComplete));
			}
		}

		List<Calibration> calibrations = device.calibrations();
		int own = 0;
		Calibration gyro = null;
		for (Calibration c : calibrations) {
			own += c.own ? 1 : 0;
			if (gyro == null && c.sensor.equals("gyro")) {
				gyro = c;
			}
		}
		step.check("the calibrations: " + calibrations.size() + ", " + own + " the device's own", !calibrations.isEmpty());
		if (gyro == null && !calibrations.isEmpty()) {
			gyro = calibrations.get(0);
		}
		if (gyro != null) {
			CalibrationEdit edit = new CalibrationEdit(gyro.inForce);
			edit.offset[0] += 1;
			boolean ok = device.writeCalibration(gyro, edit.offset, edit.sensitivity, edit.alignment);
			f = device.figures();
			step.check("write the calibration (" + Text.sensorName(gyro.sensor) + ", " + gyro.rangeLabel + "): " + f.configurationResult,
					ok && Boolean.TRUE.equals(f.configurationComplete));
		}

		step.check("start logging", device.startLogging());
		step.check("stop logging", device.stopLogging());
		step.check("update the SD card's configuration file", device.updateSdLogConfig());

		// The names: read; the Acme names written and read back, the reboot armed, the stock names restored.
		NamesCard names = new NamesCard(device);
		String readProblem = names.read();
		step.check("names: " + (readProblem != null ? readProblem : String.valueOf(names.record)), readProblem == null);
		if (readProblem == null) {
			names.typed = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
			List<String> previews = new ArrayList<String>();
			for (int field : NamesCard.FIELDS) {
				previews.add(names.check(field).preview);
			}
			step.check("names: previewed as " + previews,
					previews.equals(Arrays.asList("Acme-2F31-BT", "AcmeBLE-2F31-BLE", "Acme 2F31", "Acme Health Ltd.")));
			String wrote = names.write();
			step.check("names: written and read back" + (wrote == null ? "" : ": " + wrote),
					wrote == null && names.record != null && names.record.btClassic.equals("Acme"));
			String armed = names.armReboot();
			step.check("names: the reboot on disconnect armed" + (armed == null ? "" : ": " + armed), armed == null);
			String restored = names.restoreStock();
			step.check("names: the stock names restored" + (restored == null ? "" : ": " + restored),
					restored == null && names.stock());
		}

		// The SD card over Bluetooth: down to a session, its files downloaded and verified, then
		// deleted with the folders they leave.
		SdCard card = new SdCard(device);
		String opened = card.open();
		step.check("SD card: " + (opened != null ? opened
				: card.free == null ? "-" : Text.bytes((long) card.free[0] * 1024) + " free, " + card.entries().size() + " entries at its root"),
				opened == null);
		if (opened == null) {
			String trial = "data/DefaultTrial_1790927000";
			String session = trial + "/Shimmer_2F31-000";
			String problem = null;
			for (String path : new String[] { "data", trial, session }) {
				if (problem == null) {
					problem = card.openFolder(path);
				}
			}
			List<String> entries = new ArrayList<String>();
			for (SdEntry e : card.entries()) {
				entries.add(e.name);
			}
			step.check("SD card: down to the session" + (problem == null ? "" : ": " + problem) + ", " + entries,
					problem == null && entries.equals(Arrays.asList("000", "001")));
			for (String n : entries) {
				card.selected.add(SdCard.child(session, n));
			}
			File into = new File(folder, "SD card");
			String downloaded = card.download(into);
			SdCard.Run run = card.run;
			String stamp = run == null ? "-" : run.stamp;
			List<Long> sizes = new ArrayList<Long>();
			for (String n : entries) {
				File p = new File(into, stamp + "/e747aa7d2f31/" + session + "/" + n);
				sizes.add(p.exists() ? p.length() : 0);
			}
			step.check("SD card: downloaded under <stamp>/<MAC>/, " + (run == null ? 0 : run.verified.size()) + " verified"
					+ (downloaded == null ? "" : ": " + downloaded),
					downloaded == null && run != null && run.verified.size() == 2 && sizes.equals(Arrays.asList(3000L, 2500L)));
			String deleted = card.deleteVerified();
			List<String> left = new ArrayList<String>();
			for (SdEntry e : card.entries()) {
				left.add(e.name);
			}
			step.check("SD card: the verified deleted, and their folders" + (deleted == null ? "" : ": " + deleted),
					deleted == null && card.at.equals("data") && left.size() == 18 && !left.contains("DefaultTrial_1790927000"));
		}

		boolean tested = device.dataRateTest(5);
		f = device.figures();
		step.check("data-rate test, 5 s: " + (f.dataRateMessage != null ? f.dataRateMessage : f.lastError),
				tested && f.dataRateMessage != null);

		device.factoryTest(2);
		f = device.figures();
		step.check("factory test: " + (f.factoryTest == null ? f.lastError : Text.factoryTestSummary(f.factoryTest)),
				f.factoryTest != null && (int) f.factoryTest[1] == Event.FACTORY_TEST_COMPLETE);
		try {
			File saved = device.saveFactoryReport(folder);
			step.check("save the report: " + saved.getName(),
					new String(CsvFiles.readAll(saved), StandardCharsets.UTF_8).contains("TEST END"));
		} catch (IOException e) {
			step.check("save the report: " + e.getMessage(), false);
		}

		boolean read = device.readBluetoothModule();
		step.check("Bluetooth module: " + device.figures().bluetoothModule, read && device.figures().bluetoothModule != null);
		step.check("MAC address: " + device.figures().macAddress, device.figures().macAddress != null);

		boolean clocked = device.readClock();
		ClockDrift.Reading clock = device.figures().clock;
		step.check("read the clock: " + (clock == null ? "no answer" : Text.difference(clock.offsetMs())), clocked && clock != null);
		boolean set = device.setClock();
		ClockDrift.Reading after = device.figures().clock;
		step.check("set the clock: " + (after == null ? "no answer" : Text.difference(after.offsetMs())),
				set && after != null && after != clock);
		// Twice, to leave it as it was.
		step.check("toggle the red LED twice", device.toggleLed() && device.toggleLed());

		device.startDrift(0.5);
		boolean measured = device.waitFor(10, x -> x.driftSamples >= 3);
		device.stopDrift();
		device.waitFor(5, x -> !x.measuringDrift && !x.busy);
		f = device.figures();
		step.check("clock drift: " + f.driftSamples + " samples, " + f.drift, measured && f.drift != null && f.drift.contains("ppm"));
		try {
			File saved = device.saveDrift(folder);
			String[] lines = new String(CsvFiles.readAll(saved), StandardCharsets.UTF_8).split("\n");
			step.check("save the clock drift: " + saved.getName(), lines.length == 1 + f.driftSamples);
		} catch (IOException e) {
			step.check("save the clock drift: " + e.getMessage(), false);
		}

		f = device.figures();
		step.check("no errors" + (f.errors > 0 ? ": " + f.errors + ", the last " + f.lastError : ""), f.errors == 0);

		// The Bluetooth module's update: an image taken and verified; the module restarts, which ends
		// the session. Never on a real unit from here.
		if (recorded) {
			byte[] image = new byte[1300];
			for (int i = 0; i < image.length; i++) {
				image[i] = (byte) ((i * 7 + 3) & 0xFF);
			}
			ModuleUpdate.Result r = device.updateModule(image);
			boolean ended = device.waitFor(5, x -> x.ended);
			step.check("update the Bluetooth module: " + (r == null ? device.figures().lastError : r.describe()) + "; the session ended",
					r != null && r.complete && r.chunk == 512 && device.figures().moduleSent == 1300 && ended);
		}
		device.disconnect();
		step.check("disconnect", device.figures().ended);

		if (!recorded) {
			Thread.sleep(8000); // the unit's rest
		}
		Device again = new Device(name, links.get(), logs);
		step.check("connect again", again.connect() && again.figures().ready());
		again.disconnect();
		return problems;
	}

	/** One step's outcome, said and, if it failed, kept. */
	private interface Step {
		void check(String what, boolean ok);
	}
}
