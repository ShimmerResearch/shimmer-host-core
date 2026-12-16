package com.shimmerresearch.hostcore.verisense;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.List;
import java.util.Locale;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.Parameterized;
import org.junit.runners.Parameterized.Parameters;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.FieldRecord;
import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.logandstream.Configuration;

/**
 * Every Verisense vector file (conformance/verisense, see conformance/README.md) replayed through the
 * Java binding: each call made through {@link VerisenseMessages}, {@link VerisenseOperationalConfig},
 * {@link VerisenseDataStream}, {@link VerisenseDataFile}, {@link VerisenseCalibration} or
 * {@link VerisenseUtilities}, and what it gave written back in the
 * vectors' form, must be the file's lines exactly. Numbers are compared as their IEEE bits.
 */
@RunWith(Parameterized.class)
public class VerisenseVectorsTest {

	static final String HEADER = "shimmer-host-core-verisense-vectors\t1";

	@Parameters(name = "{0}")
	public static Collection<Object[]> vectors() {
		File dir = new File(System.getProperty("shimmer.verisense", "../../conformance/verisense"));
		File[] files = dir.listFiles((d, name) -> name.endsWith(".vectors"));
		assertTrue("no vectors in " + dir.getAbsolutePath(), files != null && files.length > 0);
		Arrays.sort(files);
		List<Object[]> vectors = new ArrayList<Object[]>();
		for (File f : files) {
			vectors.add(new Object[] { f.getName(), f });
		}
		return vectors;
	}

	private final String mName;
	private final File mFile;

	public VerisenseVectorsTest(String name, File file) {
		mName = name;
		mFile = file;
	}

	@Test
	public void replaysIdentically() throws IOException {
		replay(mName, Files.readAllLines(mFile.toPath(), StandardCharsets.UTF_8));
	}

	/**
	 * Replays one file's lines: one {@link VerisenseMessages} for the whole file, an operational
	 * configuration from each config call to the next, a stream from each stream call, and the files
	 * read since each files call. Shared with the Android binding's test, which reads the same files
	 * from its assets.
	 */
	static void replay(String name, List<String> lines) {
		assertEquals(name, HEADER, lines.get(0));
		VerisenseOperationalConfig[] config = { null };
		Data data = new Data();
		try (VerisenseMessages m = new VerisenseMessages()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				List<String> got = call(m, config, data, call);
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		} finally {
			if (config[0] != null) {
				config[0].close();
			}
			if (data.stream != null) {
				data.stream.close();
			}
			data.calibration(null);
			if (data.filesCalibration != null) {
				data.filesCalibration.close();
			}
		}
	}

	/** The stream the last stream call made, and the files read since the last files call. */
	private static final class Data {
		VerisenseDataStream stream;
		List<byte[]> files = new ArrayList<byte[]>();
		/** The blob the last parse or seed made (none after a refusal), and the one the files read with. */
		VerisenseCalibration calibration;
		VerisenseCalibration filesCalibration;

		void calibration(VerisenseCalibration c) {
			if (calibration != null && calibration != filesCalibration) {
				calibration.close();
			}
			calibration = c;
		}
	}

	private static List<String> call(VerisenseMessages m, VerisenseOperationalConfig[] config, Data data,
			String[] call) {
		List<String> lines = new ArrayList<String>();
		switch (call[1]) {
		case "request":
			try {
				lines.add("request\t" + TraceReplayTest.hex(request(m, call[2], Long.parseLong(call[3]),
						TraceReplayTest.unhex(call[4]))));
			} catch (IllegalArgumentException e) {
				lines.add("refused\t" + e.getMessage());
			}
			break;
		case "receive":
			for (VerisenseMessages.Received r : m.receive(TraceReplayTest.unhex(call[2]))) {
				lines.add(r.isMessage() ? String.format("message\t%02x\t%s", r.header, TraceReplayTest.hex(r.payload))
						: "dropped\t" + r.dropped);
			}
			break;
		case "reset":
			m.reset();
			break;
		case "payload":
			try {
				VerisensePayload.Kind kind = VerisensePayload.Kind.valueOf(call[2].toUpperCase(Locale.ROOT));
				VerisensePayload p = m.parsePayload(kind, TraceReplayTest.unhex(call[3]));
				List<FieldRecord> records = new ArrayList<FieldRecord>();
				records.add(p.fields);
				records.addAll(p.entries);
				for (int r = 0; r < records.size(); r++) {
					lines.add("record\t" + r);
					FieldRecord record = records.get(r);
					for (String key : record.keys()) {
						lines.add(record.isText(key) ? "text\t" + key + "\t" + record.text(key)
								: "number\t" + key + "\t" + TraceReplayTest.bits(new double[] { record.number(key) }));
					}
				}
			} catch (IllegalArgumentException e) {
				lines.add("refused\t" + e.getMessage());
			}
			break;
		case "crccheck":
			lines.add("crccheck\t" + (VerisenseMessages.crcCheck(TraceReplayTest.unhex(call[2])) ? 1 : 0));
			break;
		case "config":
			if (config[0] != null) {
				config[0].close();
				config[0] = null;
			}
			try {
				config[0] = new VerisenseOperationalConfig(TraceReplayTest.unhex(call[7]), (int) Long.parseLong(call[2]),
						(int) Long.parseLong(call[3]), (int) Long.parseLong(call[4]), (int) Long.parseLong(call[5]),
						(int) Long.parseLong(call[6]));
			} catch (IllegalArgumentException e) {
				lines.add("config\tnone");
				break;
			}
			VerisenseOperationalConfig c = config[0];
			lines.add("bytes\t" + TraceReplayTest.hex(c.getBytes()));
			for (Setting s : c.getSettings()) {
				lines.add("setting\t" + s.key + "\t" + s.label + "\t" + c.get(s.key));
				for (SettingOption o : s.options) {
					lines.add("option\t" + o.value + "\t" + o.label);
				}
			}
			for (String key : c.getSensors()) {
				lines.add("sensor\t" + key + "\t" + (c.isSensorEnabled(key) ? 1 : 0));
			}
			break;
		case "set":
			changed(lines, config[0], () -> config[0].set(call[2], Long.parseLong(call[3])));
			break;
		case "get":
			try {
				lines.add("value\t" + config[0].get(call[2]));
			} catch (IllegalArgumentException e) {
				lines.add("refused\t" + e.getMessage());
			}
			break;
		case "sensor":
			changed(lines, config[0], () -> config[0].setSensorEnabled(call[2], call[3].equals("1")));
			break;
		case "ppgneedshub":
			lines.add("ppgneedshub	" + (config[0].ppgNeedsAlgorithmHub() ? 1 : 0));
			break;
		case "hubissues": {
			List<VerisenseOperationalConfig.AlgorithmHubIssue> issues = config[0].algorithmHubIssues();
			lines.add("issues	" + issues.size());
			for (VerisenseOperationalConfig.AlgorithmHubIssue issue : issues) {
				lines.add("issue	" + issue.key + "	" + issue.message);
			}
			break;
		}
		case "stream":
			if (data.stream != null) {
				data.stream.close();
			}
			try (VerisenseOperationalConfig made = new VerisenseOperationalConfig(TraceReplayTest.unhex(call[7]),
					Integer.parseInt(call[2]), Integer.parseInt(call[3]), Integer.parseInt(call[4]),
					Integer.parseInt(call[5]), Integer.parseInt(call[6]))) {
				data.stream = new VerisenseDataStream(made);
			}
			break;
		case "decode":
			try {
				block(lines, data.stream.decode(TraceReplayTest.unhex(call[2])));
			} catch (IllegalArgumentException e) {
				lines.add("refused\t" + e.getMessage());
			}
			break;
		case "files":
			data.files = new ArrayList<byte[]>();
			break;
		case "read":
			data.files.add(TraceReplayTest.unhex(call[2]));
			file(lines, data.files.size() - 1,
					VerisenseDataFile.read(data.files.get(data.files.size() - 1), data.filesCalibration));
			break;
		case "recover":
			List<VerisenseDataFile> recovered = VerisenseDataFile.recoverRtc(data.files, data.filesCalibration);
			for (int i = 0; i < recovered.size(); i++) {
				file(lines, i, recovered.get(i));
			}
			break;
		case "usbdfurefused":
			lines.add("usbdfurefused\t" + (VerisenseMessages.usbDfuRefused(Integer.parseInt(call[2], 16)) ? 1 : 0));
			break;
		case "calibration":
			data.calibration(null);
			break;
		case "parsecalibration":
			try {
				data.calibration(VerisenseCalibration.parse(TraceReplayTest.unhex(call[2])));
				calibration(lines, data.calibration);
			} catch (IllegalArgumentException e) {
				data.calibration(null);
				lines.add("refused\t" + e.getMessage());
			}
			break;
		case "seed":
			data.calibration(VerisenseCalibration.seed(Integer.parseInt(call[2]), Integer.parseInt(call[3]),
					Integer.parseInt(call[4]), Integer.parseInt(call[5]), Integer.parseInt(call[6])));
			calibration(lines, data.calibration);
			break;
		case "imu": {
			VerisenseCalibration.Imu imu = data.calibration.imu(Integer.parseInt(call[2]), Integer.parseInt(call[3]));
			lines.add(imu == null ? "imu\tnone" : "imu\t" + TraceReplayTest.bits(imu.values()));
			break;
		}
		case "calibrationcrc":
			lines.add("crc\t" + VerisenseCalibration.crc(TraceReplayTest.unhex(call[2])));
			break;
		case "calibrationsensors": {
			StringBuilder sb = new StringBuilder("sensors");
			for (int id : VerisenseCalibration.calibrationSensors(Integer.parseInt(call[2]), Integer.parseInt(call[3]))) {
				sb.append('\t').append(id);
			}
			lines.add(sb.toString());
			break;
		}
		case "hasblob":
			lines.add("hasblob\t" + (VerisenseCalibration.firmwareHasBlob(Integer.parseInt(call[2]), Integer.parseInt(call[3]),
					Integer.parseInt(call[4])) ? 1 : 0));
			break;
		case "streamcalibration":
			data.stream.setCalibration(call[2].equals("1") ? data.calibration : null);
			break;
		case "filescalibration":
			if (data.filesCalibration != null && data.filesCalibration != data.calibration) {
				data.filesCalibration.close();
			}
			data.filesCalibration = call[2].equals("1") ? data.calibration : null;
			break;
		default:
			lines.add(utility(call));
			break;
		}
		return lines;
	}

	/**
	 * A host's utility (C ABI 23) through {@link VerisenseUtilities}, in the vectors' form: the one line
	 * it gives, its text, none, or refused and the library's reason.
	 */
	private static String utility(String[] call) {
		try {
			switch (call[1]) {
			case "pairingpin":
				return "pin\t" + VerisenseUtilities.pairingPin(call[2]);
			case "defaultpasskey":
				return "passkey\t" + orNone(VerisenseUtilities.defaultPasskeyForId(call[2]));
			case "parsename": {
				VerisenseUtilities.AdvertisedName name = VerisenseUtilities.parseAdvertisedName(call[2]);
				return name == null ? "name\tnone" : "name\t" + name.prefix + "\t" + name.passkeyId + "\t" + name.uniqueId;
			}
			case "buildname":
				return "name\t" + orNone(VerisenseUtilities.buildAdvertisedName(call[2], call[3], call[4]));
			case "macid":
				return "macid\t" + orNone(VerisenseUtilities.macIdFromName(call[2]));
			case "filetag":
				return "filetag\t" + VerisenseUtilities.deviceFileTag(call[2]);
			case "binaryfilename":
				return "filename\t"
						+ VerisenseUtilities.uploadBinaryFileName(Long.parseLong(call[2]), Integer.parseInt(call[3]));
			case "calibrationfilename":
				return "filename\t"
						+ VerisenseUtilities.calibrationFileName(Long.parseLong(call[2]), Integer.parseInt(call[3]));
			case "csvfilename":
				return "filename\t" + VerisenseUtilities.parsedCsvFileName(Long.parseLong(call[2]), call[3],
						Integer.parseInt(call[4]));
			case "folders":
				return "folders\t" + VerisenseUtilities.BINARY_FILES + "\t" + VerisenseUtilities.CALIBRATION_PARAMETERS
						+ "\t" + VerisenseUtilities.SENSOR_CALIBRATION;
			case "sensorfolders":
				return "segments\t" + String.join("\t", VerisenseUtilities.sensorFolderSegments(call[2], call[3], call[4]));
			case "duplicate":
				return "filename\t" + VerisenseUtilities.applyDuplicateSuffix(call[2], Integer.parseInt(call[3]));
			case "nextavailable":
				return "filename\t" + VerisenseUtilities.nextAvailableDuplicateFileName(call[2],
						Arrays.asList(call).subList(3, call.length));
			case "chargerstatus":
				return "charger\t" + VerisenseUtilities.chargerStatusText(Integer.parseInt(call[2]),
						Integer.parseInt(call[3]), Integer.parseInt(call[4]), Integer.parseInt(call[5]));
			case "firmwaretext":
				return "firmware\t" + VerisenseUtilities.firmwareVersionText(Integer.parseInt(call[2]),
						Integer.parseInt(call[3]), Integer.parseInt(call[4]));
			default:
				throw new AssertionError("unknown call " + call[1]);
			}
		} catch (IllegalArgumentException e) {
			return "refused\t" + e.getMessage();
		}
	}

	private static String orNone(String text) {
		return text == null ? "none" : text;
	}

	/** A calibration blob in the vectors' form: its bytes, its header's values, each block's values and data. */
	private static void calibration(List<String> lines, VerisenseCalibration c) {
		lines.add("bytes\t" + TraceReplayTest.hex(c.getBytes()));
		lines.add("header\t" + TraceReplayTest.bits(new double[] { c.formatVersion, c.hardwareMajor, c.hardwareMinor,
				c.firmwareMajor, c.firmwareMinor, c.firmwareInternal, c.reserved }));
		for (int i = 0; i < c.blocks.size(); i++) {
			VerisenseCalibration.Block b = c.blocks.get(i);
			lines.add("block\t" + i + "\t" + TraceReplayTest.bits(new double[] { b.sensorId, b.range, b.quality, b.timeS })
					+ "\t" + TraceReplayTest.hex(b.data));
		}
	}

	/** A request by the name the vectors give it, through the method a host would call. */
	private static byte[] request(VerisenseMessages m, String name, long timeMs, byte[] data) {
		switch (name) {
		case "write_time":
			return m.writeTime(timeMs);
		case "write_production_config":
			return m.writeProductionConfig(data);
		case "write_operational_config":
			return m.writeOperationalConfig(data);
		case "read_ble_link_parameters":
			return m.readBleLinkParameters(data.length == 0 ? null : data);
		case "write_ble_link_optimisation":
			return m.writeBleLinkOptimisation(data.length == 0 ? null : data);
		default:
			return m.request(VerisenseMessages.Request.valueOf(name.toUpperCase(Locale.ROOT)));
		}
	}

	/** A record's fields in the vectors' form. */
	private static void fields(List<String> lines, FieldRecord record) {
		for (String key : record.keys()) {
			lines.add(record.isText(key) ? "text\t" + key + "\t" + record.text(key)
					: "number\t" + key + "\t" + TraceReplayTest.bits(new double[] { record.number(key) }));
		}
	}

	/** A block in the vectors' form: its fields, its channels, its times, its values channel by channel. */
	private static void block(List<String> lines, VerisenseDataBlock b) {
		fields(lines, b.fields);
		for (VerisenseDataBlock.Channel c : b.channels) {
			lines.add("channel\t" + c.name + "\t" + c.units + "\t" + (c.hasRaw ? 1 : 0));
		}
		int samples = b.times.length;
		double[] calibrated = new double[b.channels.size() * samples];
		double[] raw = new double[calibrated.length];
		for (int c = 0; c < b.channels.size(); c++) {
			System.arraycopy(b.calibrated(c), 0, calibrated, c * samples, samples);
			System.arraycopy(b.raw(c), 0, raw, c * samples, samples);
		}
		lines.add("times\t" + TraceReplayTest.bits(b.times));
		lines.add("calibrated\t" + TraceReplayTest.bits(calibrated));
		lines.add("raw\t" + TraceReplayTest.bits(raw));
	}

	/** A file in the vectors' form: each payload's fields and blocks, then each problem's fields. */
	private static void file(List<String> lines, int i, VerisenseDataFile f) {
		lines.add("file\t" + i);
		for (int p = 0; p < f.payloads.size(); p++) {
			lines.add("payload\t" + p);
			fields(lines, f.payloads.get(p).fields);
			List<VerisenseDataBlock> blocks = f.payloads.get(p).blocks;
			for (int b = 0; b < blocks.size(); b++) {
				lines.add("block\t" + b);
				block(lines, blocks.get(b));
			}
		}
		for (int k = 0; k < f.problems.size(); k++) {
			lines.add("problem\t" + k);
			fields(lines, f.problems.get(k));
		}
	}

	private interface Change {
		List<String> make();
	}

	/** A change's outcome in the vectors' form: ok and its notes, or why it was refused; the bytes. */
	private static void changed(List<String> lines, VerisenseOperationalConfig c, Change change) {
		try {
			List<String> notes = change.make();
			lines.add("ok");
			for (String note : notes) {
				lines.add("note\t" + note);
			}
		} catch (IllegalArgumentException e) {
			lines.add("refused\t" + e.getMessage());
		}
		lines.add("bytes\t" + TraceReplayTest.hex(c.getBytes()));
	}
}
