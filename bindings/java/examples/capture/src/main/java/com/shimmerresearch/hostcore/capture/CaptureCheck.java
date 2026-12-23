package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.Names;
import com.shimmerresearch.hostcore.logandstream.SdEntry;

/**
 * The check bindings/CAPTURE.md asks of every Capture app ("Checked with no hardware"): every command
 * driven on one device, failing on any error. The tests run it against the recorded sensor, over
 * Bluetooth and on USB; the app runs it with {@code --check}, on real units too, where it leaves out
 * what changes the unit.
 */
final class CaptureCheck {

	/** Where the check says each step, and what the device logs. */
	interface Say {
		void line(String text);
	}

	private final Say say;
	private final List<String> problems = new ArrayList<String>();

	private CaptureCheck(Say say) {
		this.say = say;
	}

	private void step(String what, boolean ok) {
		say.line((ok ? "ok   " : "FAIL ") + what);
		if (!ok) {
			problems.add(what);
		}
	}

	/**
	 * Over Bluetooth: connect and handshake, read the battery and the status, start, record and check
	 * the CSV, stop, run the event markers and audio view as the recorded sensor holds it (the probes'
	 * answers, the three settings written and read back, the markers on, the records listed, both
	 * statuses read, the markers off), write the sampling rate, edit the
	 * configuration (a sensor turned on, the gyro's range changed) and write it, read the calibrations
	 * and write one (the gyro's, its offset changed), start and stop logging and update the SD
	 * configuration file, read the names, type the Acme names (each previewed), write them, arm the
	 * reboot on disconnect and restore the stock names,
	 * read the SD card, go down to a session, download its files (verified, in Consensys' layout, the
	 * view saying it left the session's 2 event files on the card) and delete them and their folders,
	 * turn Consensys' layout off, go down to another session, download its files with their event
	 * files, WAVs and fingerprint files (eight, each verified, at its path on the card), delete the
	 * eight and the folders under data/, events/ and audio/, and turn the layout on again, run the
	 * data-rate test, run the factory test's chips suite and save
	 * its report, read the Bluetooth module's version and the MAC, read the clock, set it, toggle the
	 * red LED twice, measure the clock drift over 3 samples and save it, disconnect, connect again.
	 *
	 * @param connect  makes the device afresh, not yet connected (it is connected twice)
	 * @param changes  without it, what changes a unit is left out: the sampling rate, the configuration's
	 *                 write (it is only listed), the calibration's write (they are only read), SD
	 *                 logging and the configuration file, the names past their read, the event
	 *                 markers and audio view past its probes and its two status reads, the SD card past
	 *                 its free space and root, the factory test, the clock's setting and the LED
	 * @param recorded the recorded sensor: the SD card's session and its files are known
	 * @return what failed, in words; empty if nothing did
	 */
	static List<String> bluetooth(Supplier<Device> connect, File folder, double streamSeconds, boolean changes,
			boolean recorded, Say say) throws InterruptedException {
		CaptureCheck check = new CaptureCheck(say);
		Device device = connect.get();
		if (!device.connect()) {
			check.step("connect and handshake: " + device.figures().lastError, false);
			return check.problems;
		}
		Figures f = device.figures();
		check.step("connect and handshake: " + f.hardware, f.ready());
		check.step("read battery", device.readBattery() && device.figures().batteryDetail != null);
		check.step("read status", device.readStatus() && device.figures().status != null);

		check.step("start", device.start());
		File file = null;
		try {
			file = device.startRecording(folder);
		} catch (IOException e) {
			check.step("record: " + e.getMessage(), false);
		}
		Thread.sleep((long) (streamSeconds * 1000));
		f = device.figures();
		device.stopRecording();
		long rows = device.figures().recordedRows;
		check.step("stream " + Recording.number(streamSeconds) + " s: " + f.samples + " samples, " + f.missing
				+ " missing, reception " + Text.number(f.reception, 2) + " %", f.samples > 0 && f.missing == 0);
		String csv = file == null ? "no file" : Recording.problem(file, rows);
		check.step("record: " + rows + " rows in " + (file == null ? "no file" : file.getName()) + (csv == null ? "" : ": " + csv),
				csv == null);
		check.step("stop", device.stop());
		check.markersAndAudio(device, changes);

		if (changes) {
			double rate = device.figures().rateHz;
			boolean written = device.setSamplingRate(rate == 256 ? 51.2 : 256);
			check.step("write the sampling rate: " + device.figures().configurationResult, written);
		}
		check.configure(device, changes);

		List<Calibration> calibrations = device.calibrations();
		int own = 0;
		Calibration gyro = null;
		for (Calibration c : calibrations) {
			own += c.own ? 1 : 0;
			if (gyro == null && c.sensor.equals("gyro")) {
				gyro = c;
			}
		}
		check.step("the calibrations: " + calibrations.size() + ", " + own + " the device's own", !calibrations.isEmpty());
		if (gyro == null && !calibrations.isEmpty()) {
			gyro = calibrations.get(0);
		}
		if (changes && gyro != null) {
			double[] values = gyro.inForce.clone();
			values[0] += 1;
			boolean written = device.writeCalibration(gyro, values);
			f = device.figures();
			check.step("write the calibration (" + Configure.sensorName(gyro.sensor) + ", " + gyro.rangeLabel + "): "
					+ f.configurationResult, written && Boolean.TRUE.equals(f.configurationComplete));
		}

		if (changes) {
			check.step("start logging", device.startLogging());
			check.step("stop logging", device.stopLogging());
			check.step("update the SD card's configuration file", device.updateSdLogConfig());
		}
		check.names(device, changes);
		check.sdCard(device, folder, changes, recorded);

		boolean tested = device.dataRateTest(5);
		f = device.figures();
		check.step("data-rate test, 5 s: " + (f.dataRateMessage != null ? f.dataRateMessage : f.lastError),
				tested && f.dataRateMessage != null);

		if (changes) {
			check.factoryTest(device, folder);
		}
		boolean read = device.readBluetoothModule();
		check.step("Bluetooth module: " + device.figures().bluetoothModuleShown, read && device.figures().bluetoothModuleShown != null);
		check.step("MAC address: " + device.figures().macAddress, device.figures().macAddress != null);
		check.clock(device, changes);
		if (changes) {
			check.step("toggle the red LED twice", device.toggleLed() && device.toggleLed());
		}
		check.drift(device, folder);

		f = device.figures();
		check.step("no errors" + (f.errors > 0 ? ": " + f.errors + ", the last " + f.lastError : ""), f.errors == 0);
		device.disconnect();
		check.step("disconnect", device.figures().ended);

		if (!recorded) {
			Thread.sleep(8000); // the unit's rest between links
		}
		Device again = connect.get();
		check.step("connect again", again.connect() && again.figures().ready());
		again.disconnect();
		return check.problems;
	}

	/**
	 * Over USB, through the dock protocol: connect (the MAC, the firmware, the board), what the dock
	 * protocol cannot do refused saying why, read the battery, read the clock, set it, read the
	 * Bluetooth module's version, edit the configuration (a sensor turned on, the gyro's range) and
	 * write it, read the names, write the Acme names (each previewed) and restore the stock names, run
	 * the chips suite and save its report, measure the clock drift, disconnect. Without
	 * {@code changes}, the clock's setting, the configuration's write, the names past their read and
	 * the factory test are left out.
	 */
	static List<String> usb(Device device, File folder, boolean changes, Say say) throws InterruptedException {
		CaptureCheck check = new CaptureCheck(say);
		if (!device.connect()) {
			check.step("connect over USB: " + device.figures().lastError, false);
			return check.problems;
		}
		Figures f = device.figures();
		check.step("connect over USB: " + f.hardware, f.ready() && f.macAddress != null && device.usb());
		check.step("no channels and no stream over USB; the configuration's rate " + Recording.number(f.rateHz) + " Hz",
				device.channels().isEmpty() && !Double.isNaN(f.rateHz));
		boolean refused = !device.start() && !device.readStatus() && !device.setSamplingRate(256) && !device.dataRateTest(5)
				&& !device.startLogging() && !device.stopLogging() && !device.updateSdLogConfig() && !device.toggleLed()
				&& !device.setEventMarkers(true) && !device.readEventStatus() && !device.readAudioStatus()
				&& device.armRebootOnDisconnect() != null && device.figures().errors == 0;
		try {
			device.startRecording(folder);
			refused = false;
		} catch (IOException expected) {
			// Refused, saying why.
		}
		check.step("what the dock protocol cannot do refused, saying why (" + Device.NOT_OVER_USB.size() + " commands)", refused);
		check.step("read battery", device.readBattery() && device.figures().batteryDetail != null);
		check.clock(device, changes);
		boolean read = device.readBluetoothModule();
		check.step("Bluetooth module: " + device.figures().bluetoothModuleShown, read && device.figures().bluetoothModuleShown != null);
		check.configure(device, changes);
		check.names(device, changes);
		if (changes) {
			check.factoryTest(device, folder);
		}
		check.drift(device, folder);
		f = device.figures();
		check.step("no errors" + (f.errors > 0 ? ": " + f.errors + ", the last " + f.lastError : ""), f.errors == 0);
		device.disconnect();
		check.step("disconnect", device.figures().ended);
		return check.problems;
	}

	// --- The steps both links share ---------------------------------------------------------------------

	private void configure(Device device, boolean changes) {
		try (Configuration c = device.editConfiguration()) {
			if (c == null) {
				step("the configuration: none to edit", false);
				return;
			}
			List<Setting> settings = c.getSettings();
			List<String> sensors = c.getSensors();
			step("the configuration: " + settings.size() + " settings, " + sensors.size() + " sensors, problems ["
					+ String.join("; ", c.getProblems()) + "]", !settings.isEmpty() && !sensors.isEmpty());
			if (!changes) {
				return;
			}
			String off = null;
			for (String key : sensors) {
				if (!c.isSensorEnabled(key)) {
					off = key;
					break;
				}
			}
			List<String> noted = off == null ? new ArrayList<String>() : c.setSensorEnabled(off, true);
			for (Setting s : c.getSettings()) {
				if (s.key.equals("gyro_range") && s.readOnly == null) {
					long now = c.get(s.key);
					for (SettingOption o : s.options) {
						if (o.value != now) {
							c.set(s.key, o.value);
							break;
						}
					}
				}
			}
			int changed = Configure.changedBytes(c.getBytes(), device.deviceConfiguration());
			boolean written = device.writeEdit(c, NO_RAW_AUDIO);
			Figures f = device.figures();
			step("write the configuration (" + (off == null ? "no sensor" : Configure.sensorName(off)) + " on"
					+ (noted.isEmpty() ? "" : ", " + String.join("; ", noted)) + ", the gyro's range; " + changed + " bytes"
					+ checks(f) + "): " + f.configurationResult,
					written && changed > 0 && Boolean.TRUE.equals(f.configurationComplete));
		}
	}

	/** The check writes no Audio Recording that keeps raw audio: were it asked, the answer is no. */
	private static final Device.Confirm NO_RAW_AUDIO = question -> false;

	/** How many bytes the firmware's checks changed of the edit just written; nothing over USB, which has none. */
	private static String checks(Figures f) {
		return f.usb || f.firmwareChecks == null ? "" : "; the firmware's checks changed " + f.firmwareChecks;
	}

	/** The settings the recorded sensor's view sets, in its order: presses recorded only, the TTL input recorded, the audio fingerprint. */
	private static final String[] VIEW_KEYS = { "button_mode", "ttl_input", "audio_mode" };
	private static final long[] VIEW_VALUES = { 5, 1, 1 };

	/**
	 * Event markers and audio recording: what the two probes, asked when it connected, said. With
	 * changes, the view as the recorded sensor holds it: the three settings set on the configuration
	 * taken after the probes, the firmware's checks made (they change nothing) and the edit written
	 * and read back; the markers on, the inputs' state and a press and its release arriving; both
	 * statuses read; the markers off. On a unit, the probes, and each status its probe said yes to.
	 */
	private void markersAndAudio(Device device, boolean changes) {
		Figures f = device.figures();
		boolean markers = Boolean.TRUE.equals(f.eventMarkers);
		boolean audio = Boolean.TRUE.equals(f.audio);
		step("event markers and audio: the firmware has the event markers " + Text.asked(f.eventMarkers)
				+ ", audio recording " + Text.asked(f.audio), changes ? markers && audio : f.eventMarkers != null && f.audio != null);
		if (changes) {
			try (Configuration c = device.editConfiguration()) {
				String refused = c == null ? "no configuration to edit" : null;
				int changed = 0;
				boolean written = false;
				boolean[] asked = new boolean[1];
				if (c != null) {
					try {
						for (int i = 0; i < VIEW_KEYS.length; i++) {
							c.set(VIEW_KEYS[i], VIEW_VALUES[i]);
						}
						changed = Configure.changedBytes(c.getBytes(), device.deviceConfiguration());
						written = device.writeEdit(c, question -> {
							asked[0] = true;
							return false;
						});
					} catch (IllegalArgumentException e) {
						refused = e.getMessage();
					}
				}
				f = device.figures();
				boolean kept = false;
				try (Configuration back = device.editConfiguration()) {
					kept = back != null;
					for (int i = 0; kept && i < VIEW_KEYS.length; i++) {
						kept = back.get(VIEW_KEYS[i]) == VIEW_VALUES[i];
					}
				} catch (IllegalArgumentException e) {
					kept = false;
				}
				step("event markers and audio: presses recorded, the TTL input recorded and the audio fingerprint written and read back ("
						+ changed + " bytes" + checks(f) + "): " + (refused != null ? refused : f.configurationResult),
						written && changed > 0 && !asked[0] && Integer.valueOf(0).equals(f.firmwareChecks)
								&& Boolean.TRUE.equals(f.configurationComplete) && kept);
			}

			device.markers.clear();
			boolean on = device.setEventMarkers(true);
			Device.await(() -> device.markers.size() >= 3, 5000);
			List<String> listed = new ArrayList<String>();
			for (Markers.Row row : device.markers.rows()) {
				listed.add(0, row.toString());
			}
			f = device.figures();
			step("event markers on: " + f.eventStreamResult + "; " + listed + ", " + device.markers.lost() + " lost on the link",
					on && Boolean.TRUE.equals(f.eventStream) && device.markers.lost() == 0
							&& listed.equals(Arrays.asList("0 Initial state", "1 Button pressed", "2 Button released")));
		}
		if (markers) {
			boolean read = device.readEventStatus();
			String status = device.figures().eventStatus;
			step("event status: " + (status == null ? "no answer" : status), read && status != null);
		}
		if (audio) {
			boolean read = device.readAudioStatus();
			String status = device.figures().audioStatus;
			step("audio status: " + (status == null ? "no answer" : status), read && status != null);
		}
		if (changes) {
			boolean off = device.setEventMarkers(false);
			f = device.figures();
			step("event markers off: " + f.eventStreamResult, off && Boolean.FALSE.equals(f.eventStream));
		}
	}

	/**
	 * The names: read, with the platform that wrote the record; with changes, the Acme names previewed,
	 * written and read back, the reboot armed (over Bluetooth), the stock names restored.
	 */
	private void names(Device device, boolean changes) {
		NamesCard names = new NamesCard(device);
		String problem = names.read();
		Names record = names.record();
		String writtenBy = names.writtenBy();
		step("names: " + (problem != null ? problem : (record == null ? "-"
				: record.btClassic + ", " + record.ble + ", " + record.usbProduct + ", " + record.usbManufacturer)
				+ "; " + (writtenBy == null ? "the platform that wrote the record not given" : writtenBy)),
				problem == null ? writtenBy != null : !changes && problem.contains("not sent"));
		if (!changes || problem != null) {
			return;
		}
		names.typed = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
		List<String> previews = new ArrayList<String>();
		for (int field : NamesCard.FIELDS) {
			previews.add(names.check(field).preview);
		}
		step("names: previewed as " + previews,
				previews.equals(Arrays.asList("Acme-2F31-BT", "AcmeBLE-2F31-BLE", "Acme 2F31", "Acme Health Ltd.")));
		String written = names.write();
		step("names: written and read back" + (written == null ? "" : ": " + written),
				written == null && names.record() != null && names.record().btClassic.equals("Acme"));
		if (!device.usb()) {
			String armed = names.armReboot();
			step("names: the reboot on disconnect armed" + (armed == null ? "" : ": " + armed), armed == null);
		}
		String restored = names.restoreStock();
		step("names: the stock names restored" + (restored == null ? "" : ": " + restored), restored == null && names.stock());
	}

	/**
	 * The SD card over Bluetooth: down to the recorded session, its files downloaded in Consensys'
	 * layout, verified and deleted, the files written beside them left on the card and counted; then,
	 * the layout off, another session's files downloaded with those written beside them, all verified
	 * and deleted with their folders. On a unit, its free space and root only.
	 */
	private void sdCard(Device device, File folder, boolean changes, boolean recorded) {
		SdCard card = new SdCard(device);
		String opened = card.open();
		double[] free = card.free();
		step("SD card: " + (opened != null ? opened : free == null ? "-"
				: Text.bytes((long) free[0] * 1024) + " free, " + card.entries().size() + " entries at its root"),
				opened == null || (!changes && opened.contains("not sent")));
		if (!changes || opened != null || !recorded) {
			return;
		}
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
			card.selected.add(SdCard.child(session, e.name));
		}
		step("SD card: down to the session" + (problem == null ? "" : ": " + problem) + ", " + entries,
				problem == null && entries.equals(Arrays.asList("000", "001")));
		File into = new File(folder, "sd");
		String downloaded = card.download(into);
		SdCard.Run run = card.run();
		File at = new File(new File(new File(into, run == null ? "-" : run.stamp), "e747aa7d2f31"),
				session.replace('/', File.separatorChar));
		step("SD card: downloaded under <stamp>/<MAC>/, " + (run == null ? 0 : run.verified.size()) + " verified, "
				+ (run == null ? 0 : run.companionsLeft) + " file(s) written beside them left on the card"
				+ (downloaded == null ? "" : ": " + downloaded), downloaded == null && run != null && run.verified.size() == 2
						&& run.companionsLeft == 2 && new File(at, "000").length() == 3000 && new File(at, "001").length() == 2500);
		String deleted = card.deleteVerified();
		List<String> left = new ArrayList<String>();
		for (SdEntry e : card.entries()) {
			left.add(e.name);
		}
		step("SD card: the verified deleted, and their folders" + (deleted == null ? "" : ": " + deleted),
				deleted == null && card.at().equals("data") && left.size() == 18 && !left.contains("DefaultTrial_1790927000"));
		sdCardCompanions(card, into);
	}

	/** The session the recorded card has with the files written beside its data files, downloaded with the layout off. */
	static final String COMPANIONS_SESSION = "data/Trial_00/Shimmer_2F31-000";

	/**
	 * The files on the card in the order the download takes them with Consensys' layout off: each
	 * data file, then its event file, its WAV and its fingerprint file.
	 */
	static final List<String> COMPANIONS_DOWNLOADED = Arrays.asList("data/Trial_00/Shimmer_2F31-000/000",
			"events/Trial_00/Shimmer_2F31-000/000", "audio/Trial_00/Shimmer_2F31-000/000.WAV",
			"audio/Trial_00/Shimmer_2F31-000/000.AFP", "data/Trial_00/Shimmer_2F31-000/001",
			"events/Trial_00/Shimmer_2F31-000/001", "audio/Trial_00/Shimmer_2F31-000/001.WAV",
			"audio/Trial_00/Shimmer_2F31-000/001.AFP");

	/**
	 * With Consensys' layout off, from data: down to {@link #COMPANIONS_SESSION}, both its files
	 * ticked and downloaded with those written beside them (eight, each verified, at its path on the
	 * card), the eight deleted and the session's folders under data/, events/ and audio/, and the
	 * trial's under data/; then the layout on again.
	 */
	private void sdCardCompanions(SdCard card, File into) {
		card.consensys = false;
		try {
			String trial = SdCard.parent(COMPANIONS_SESSION);
			String problem = card.openFolder(trial);
			if (problem == null) {
				problem = card.openFolder(COMPANIONS_SESSION);
			}
			List<String> entries = new ArrayList<String>();
			for (SdEntry e : card.entries()) {
				entries.add(e.name);
				card.selected.add(SdCard.child(COMPANIONS_SESSION, e.name));
			}
			step("SD card, Consensys backup layout off: down to " + COMPANIONS_SESSION + (problem == null ? "" : ": " + problem)
					+ ", " + entries, problem == null && entries.equals(Arrays.asList("000", "001")));
			String downloaded = card.download(into);
			SdCard.Run run = card.run();
			List<String> taken = new ArrayList<String>();
			boolean whole = run != null;
			for (SdCard.SdFile f : run == null ? new ArrayList<SdCard.SdFile>() : run.files) {
				taken.add(f.path);
				whole &= new File(into, f.path.replace('/', File.separatorChar)).length() == f.size;
			}
			step("SD card: downloaded with the files written beside them, " + taken.size() + " at their paths on the card, "
					+ (run == null ? 0 : run.verified.size()) + " verified" + (downloaded == null ? "" : ": " + downloaded),
					downloaded == null && whole && taken.equals(COMPANIONS_DOWNLOADED) && run.verified.equals(COMPANIONS_DOWNLOADED));
			String deleted = card.deleteVerified();
			List<String> left = new ArrayList<String>();
			for (SdEntry e : card.entries()) {
				left.add(e.name);
			}
			step("SD card: the eight deleted, and their folders under data/, events/ and audio/" + (deleted == null ? "" : ": " + deleted),
					deleted == null && card.at().equals("data") && left.size() == 17 && !left.contains("Trial_00"));
		} finally {
			card.consensys = true;
		}
	}

	private void factoryTest(Device device, File folder) {
		device.factoryTest(2);
		Figures f = device.figures();
		step("factory test: " + (f.factoryTest == null ? f.lastError : Text.factoryTestSummary(f.factoryTest)),
				f.factoryTest != null && (int) f.factoryTest.values[1] == com.shimmerresearch.hostcore.Event.FACTORY_TEST_COMPLETE);
		try {
			File saved = device.saveFactoryReport(folder);
			String text = new String(Files.readAllBytes(saved.toPath()), StandardCharsets.UTF_8);
			step("save the report: " + saved.getName(), text.contains("TEST END"));
		} catch (IOException e) {
			step("save the report: " + e.getMessage(), false);
		}
	}

	private void clock(Device device, boolean changes) {
		boolean read = device.readClock();
		ClockDrift.Reading clock = device.figures().clock;
		step("read the clock: " + (clock == null ? "no answer" : Text.difference(clock.offsetMs())), read && clock != null);
		if (changes) {
			boolean set = device.setClock();
			ClockDrift.Reading after = device.figures().clock;
			step("set the clock: " + (after == null ? "no answer" : Text.difference(after.offsetMs())),
					set && after != null && after != clock);
		}
	}

	private void drift(Device device, File folder) {
		device.startDrift(0.5);
		boolean measured = Device.await(() -> {
			ClockDrift d = device.figures().drift;
			return d != null && d.samples() >= 3;
		}, 10_000);
		device.stopDrift();
		Device.await(() -> !device.figures().busy, 5000);
		ClockDrift drift = device.figures().drift;
		step("clock drift: " + (drift == null ? 0 : drift.samples()) + " samples, slope "
				+ (drift == null ? "-" : Recording.number(drift.slope())), measured && drift != null && !Double.isNaN(drift.slope()));
		try {
			File saved = device.saveDrift(folder);
			List<String> lines = Files.readAllLines(saved.toPath(), StandardCharsets.UTF_8);
			step("save the clock drift: " + saved.getName(), lines.size() == 1 + drift.samples());
		} catch (IOException e) {
			step("save the clock drift: " + e.getMessage(), false);
		}
	}

	/** For {@code --check}: the steps' words, and each problem at the end. */
	static int report(Map<String, List<String>> problems, Say say) {
		int failed = 0;
		for (Map.Entry<String, List<String>> e : problems.entrySet()) {
			say.line(e.getKey() + ": " + (e.getValue().isEmpty() ? "passed" : e.getValue().size() + " failed"));
			for (String p : e.getValue()) {
				say.line("  " + p);
			}
			failed += e.getValue().size();
		}
		return failed;
	}
}
