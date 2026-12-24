package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.List;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.Parameterized;
import org.junit.runners.Parameterized.Parameters;

import com.shimmerresearch.hostcore.if820.If820Update;
import com.shimmerresearch.hostcore.logandstream.AudioStatus;
import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.CalibrationWarning;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.DeviceIdentity;
import com.shimmerresearch.hostcore.logandstream.DockProtocol;
import com.shimmerresearch.hostcore.logandstream.DockResult;
import com.shimmerresearch.hostcore.logandstream.EventChannelStatus;
import com.shimmerresearch.hostcore.logandstream.EventRecord;
import com.shimmerresearch.hostcore.logandstream.EventStreamResult;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.MemoryRead;
import com.shimmerresearch.hostcore.logandstream.Names;
import com.shimmerresearch.hostcore.logandstream.NamesResult;
import com.shimmerresearch.hostcore.logandstream.RewrittenRange;
import com.shimmerresearch.hostcore.logandstream.SdDataFile;
import com.shimmerresearch.hostcore.logandstream.SdDataFileException;
import com.shimmerresearch.hostcore.logandstream.SdEntry;
import com.shimmerresearch.hostcore.logandstream.SdResult;
import com.shimmerresearch.hostcore.logandstream.SdSession;
import com.shimmerresearch.hostcore.logandstream.StreamResumeAction;
import com.shimmerresearch.hostcore.logandstream.Timeline;
import com.shimmerresearch.hostcore.neurolynq.NodeData;
import com.shimmerresearch.hostcore.neurolynq.NodeStatus;
import com.shimmerresearch.hostcore.neurolynq.RadioFrame;
import com.shimmerresearch.hostcore.neurolynq.SpanProtocol;
import com.shimmerresearch.hostcore.neurolynq.SpanResult;
import com.shimmerresearch.hostcore.neurolynq.SpanSettings;
import com.shimmerresearch.hostcore.neurolynq.SpanVersion;
import com.shimmerresearch.hostcore.smartdock.ActiveSlot;
import com.shimmerresearch.hostcore.smartdock.SlotAccess;
import com.shimmerresearch.hostcore.smartdock.SmartDockProtocol;
import com.shimmerresearch.hostcore.smartdock.SmartDockResult;
import com.shimmerresearch.hostcore.smartdock.SmartDockVersion;
import com.shimmerresearch.hostcore.verisense.VerisenseConnectRetry;
import com.shimmerresearch.hostcore.verisense.VerisenseDfu;
import com.shimmerresearch.hostcore.verisense.VerisenseDfuAttempts;
import com.shimmerresearch.hostcore.verisense.VerisenseSession;

/**
 * Every conformance trace (conformance/traces, see conformance/README.md) replayed through the Java
 * binding: each call made through {@link LogAndStreamProtocol}, or for an SD trace through
 * {@link SdDataFile}, a module update's through {@link If820Update}, a dock's through
 * {@link DockProtocol}, a base's through {@link SmartDockProtocol}, an SD session's through
 * {@link SdSession}, a factory report's through {@link FactoryTestReport}, a file records trace's
 * through {@link FileRecords}, a Verisense session's
 * through {@link VerisenseSession}, a Verisense DFU's through {@link VerisenseDfu}, a button mode
 * trace's through {@link Configuration}'s button mode calls, a reconnect trace's through
 * {@link Reconnector} and a NeuroLynQ Span's through {@link SpanProtocol}, and what it
 * produced
 * written back in the trace's form, must be the trace's
 * lines exactly. Values are compared as their IEEE bits.
 */
@RunWith(Parameterized.class)
public class TraceReplayTest {

	static final String HEADER = "shimmer-host-core-trace\t1";
	static final String SD_HEADER = "shimmer-host-core-sd-trace\t1";
	static final String IF820_HEADER = "shimmer-host-core-if820-trace\t1";
	static final String DOCK_HEADER = "shimmer-host-core-dock-trace\t1";
	static final String SMART_DOCK_HEADER = "shimmer-host-core-smart-dock-trace\t1";
	static final String SD_SESSION_HEADER = "shimmer-host-core-sd-session-trace\t1";
	static final String FACTORY_REPORT_HEADER = "shimmer-host-core-factory-report-trace\t1";
	static final String FILE_RECORDS_HEADER = "shimmer-host-core-file-records-trace\t1";
	static final String VERISENSE_SESSION_HEADER = "shimmer-host-core-verisense-session-trace\t1";
	static final String VERISENSE_DFU_HEADER = "shimmer-host-core-verisense-dfu-trace\t1";
	static final String BUTTON_MODE_HEADER = "shimmer-host-core-button-mode-trace\t1";
	static final String RECONNECT_HEADER = "shimmer-host-core-reconnect-trace\t1";
	/** A NeuroLynQ Span's (C ABI 41). */
	static final String SPAN_HEADER = "shimmer-host-core-span-trace\t1";

	/** conformance/traces: where the shimmer.traces property says, else the checkout's. */
	static File tracesDir() {
		return new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
	}

	/** Every trace, through the family folders of conformance/traces, in the order of their names. */
	static File[] allTraces() {
		List<File> found = new ArrayList<File>();
		File[] families = tracesDir().listFiles(File::isDirectory);
		for (File family : families == null ? new File[0] : families) {
			File[] files = family.listFiles((d, name) -> name.endsWith(".trace"));
			found.addAll(Arrays.asList(files == null ? new File[0] : files));
		}
		File[] files = found.toArray(new File[0]);
		Arrays.sort(files, (a, b) -> a.getName().compareTo(b.getName()));
		return files;
	}

	/** A trace by its name alone, from whichever family's folder of conformance/traces holds it. */
	public static File trace(String name) {
		for (File f : allTraces()) {
			if (f.getName().equals(name + ".trace")) {
				return f;
			}
		}
		throw new AssertionError("no trace " + name + " in " + tracesDir().getAbsolutePath());
	}

	@Parameters(name = "{0}")
	public static Collection<Object[]> traces() {
		File dir = tracesDir();
		File[] files = allTraces();
		assertTrue("no traces in " + dir.getAbsolutePath(), files.length > 0);
		List<Object[]> traces = new ArrayList<Object[]>();
		int spans = 0;
		for (File f : files) {
			traces.add(new Object[] { f.getName(), f });
			spans += f.getName().startsWith("span_") ? 1 : 0;
		}
		assertTrue(spans + " Span traces in " + dir.getAbsolutePath() + "; at least 8 expected", spans >= 8);
		return traces;
	}

	private final String mName;
	private final File mFile;

	public TraceReplayTest(String name, File file) {
		mName = name;
		mFile = file;
	}

	@Test
	public void replaysIdentically() throws IOException {
		replay(mName, Files.readAllLines(mFile.toPath(), StandardCharsets.UTF_8));
	}

	/**
	 * Replays one trace's lines: each call made through {@link LogAndStreamProtocol}, or through the
	 * API its header names (the class's comment),
	 * and what it produced must be the trace's lines exactly. Shared with the Android binding's test,
	 * which reads the same traces from its assets.
	 */
	static void replay(String name, List<String> lines) {
		if (lines.get(0).equals(SPAN_HEADER)) {
			replaySpan(name, lines);
			return;
		}
		if (lines.get(0).equals(SD_HEADER)) {
			replaySdDataFile(name, lines);
			return;
		}
		if (lines.get(0).equals(IF820_HEADER)) {
			replayIf820Update(name, lines);
			return;
		}
		if (lines.get(0).equals(RECONNECT_HEADER)) {
			replayReconnect(name, lines);
			return;
		}
		if (lines.get(0).equals(DOCK_HEADER)) {
			replayDock(name, lines);
			return;
		}
		if (lines.get(0).equals(SMART_DOCK_HEADER)) {
			replaySmartDock(name, lines);
			return;
		}
		if (lines.get(0).equals(SD_SESSION_HEADER)) {
			replaySdSession(name, lines);
			return;
		}
		if (lines.get(0).equals(FACTORY_REPORT_HEADER)) {
			replayFactoryReports(name, lines);
			return;
		}
		if (lines.get(0).equals(FILE_RECORDS_HEADER)) {
			replayFileRecords(name, lines);
			return;
		}
		if (lines.get(0).equals(VERISENSE_SESSION_HEADER)) {
			replayVerisenseSession(name, lines);
			return;
		}
		if (lines.get(0).equals(VERISENSE_DFU_HEADER)) {
			replayVerisenseDfu(name, lines);
			return;
		}
		if (lines.get(0).equals(BUTTON_MODE_HEADER)) {
			replayButtonMode(name, lines);
			return;
		}
		assertEquals(name, HEADER, lines.get(0));
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				long mono = Long.parseLong(call[2]);
				long wall = Long.parseLong(call[3]);
				Output out;
				switch (call[1]) {
				case "connect":
					out = p.connect(mono, wall);
					break;
				case "receive":
					out = p.receive(unhex(call[4]), mono, wall);
					break;
				case "tick":
					out = p.tick(mono, wall);
					break;
				case "start":
					out = p.startStreaming(mono, wall);
					break;
				case "stop":
					out = p.stopStreaming(mono, wall);
					break;
				case "ratetest":
					out = p.startDataRateTest(Integer.parseInt(call[4]), mono, wall);
					break;
				case "samplingrate":
					out = p.setSamplingRate(Double.longBitsToDouble(Long.parseUnsignedLong(call[4], 16)), mono, wall);
					break;
				case "writeconfig":
					out = p.writeConfiguration(unhex(call[4]), mono, wall);
					break;
				case "writeexg":
					out = p.writeExgRegisters(unhex(call[4]), mono, wall);
					break;
				case "writecalibdump":
					out = p.writeCalibrationDump(unhex(call[4]), mono, wall);
					break;
				case "writecalibration": {
					// The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity,
					// alignment by rows.
					String[] bits = call[6].split(" ");
					double[] v = new double[bits.length];
					for (int j = 0; j < v.length; j++) {
						v[j] = Double.longBitsToDouble(Long.parseUnsignedLong(bits[j], 16));
					}
					out = p.writeCalibration(Integer.parseInt(call[4]), Integer.parseInt(call[5]), Arrays.copyOfRange(v, 0, 3),
							Arrays.copyOfRange(v, 3, 6), Arrays.copyOfRange(v, 6, 15), mono, wall);
					break;
				}
				case "readclock":
					out = p.readRealTimeClock(mono, wall);
					break;
				case "setclock":
					out = p.setRealTimeClock(mono, wall);
					break;
				case "setclockat":
					out = p.setRealTimeClockAt(Long.parseLong(call[4]), mono, wall);
					break;
				case "autoclock":
					p.setAutoClock(call[4].equals("1"));
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				case "keepalive":
					p.setKeepAlive(call[4].equals("1"));
					assertEquals(name, call[4].equals("1"), p.isKeepAlive());
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				case "firststreamquiet":
					p.setFirstStreamQuiet(call[4].equals("1"));
					assertEquals(name, call[4].equals("1"), p.isFirstStreamQuiet());
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				case "streamkeepalive":
					p.setStreamKeepAlive(call[4].equals("1"));
					assertEquals(name, call[4].equals("1"), p.isStreamKeepAlive());
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				case "handshakecrc":
					p.setHandshakeCrcMode(Integer.parseInt(call[4]));
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				case "sensorclocktime": {
					// The RealTime channel (C ABI 32): it sends nothing, and the setting reads back as given.
					boolean on = !call[4].equals("0");
					p.setSensorClockTime(on);
					assertEquals(name + " line " + (i + 1) + ": the setting read back", on, p.isSensorClockTime());
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				}
				case "inquire":
					out = p.inquire(mono, wall);
					break;
				case "readcalibdump":
					out = p.readCalibrationDump(mono, wall);
					break;
				case "runsettings": {
					int gsr = Integer.parseInt(call[6]);
					int power = Integer.parseInt(call[7]);
					out = p.writeRunningSettings(Double.longBitsToDouble(Long.parseUnsignedLong(call[4], 16)),
							call[5].equals("-") ? null : unhex(call[5]), gsr < 0 ? null : gsr,
							power < 0 ? null : power != 0, mono, wall);
					break;
				}
				case "startlogging":
					out = p.startLogging(mono, wall);
					break;
				case "stoplogging":
					out = p.stopLogging(mono, wall);
					break;
				case "startstreamingandlogging":
					out = p.startStreamingAndLogging(mono, wall);
					break;
				case "stopstreamingandlogging":
					out = p.stopStreamingAndLogging(mono, wall);
					break;
				case "factorytest":
					out = p.startFactoryTest(Integer.parseInt(call[4]), mono, wall);
					break;
				case "readbtversion":
					out = p.readBluetoothModuleVersion(mono, wall);
					break;
				case "toggleled":
					out = p.toggleLed(mono, wall);
					break;
				case "updatesdlogconfig":
					out = p.updateSdLogConfig(mono, wall);
					break;
				case "crcmode":
					out = p.setCrcMode(Integer.parseInt(call[4]), mono, wall);
					break;
				case "updatecalibdump":
					out = p.updateCalibrationDump(mono, wall);
					break;
				case "readconfig":
					out = p.readConfiguration(mono, wall);
					break;
				case "readinfomem":
					out = p.readConfigurationMemory(Integer.parseInt(call[4]), Integer.parseInt(call[5]), mono, wall);
					break;
				case "writeinfomem":
					out = p.writeConfigurationMemory(Integer.parseInt(call[4]), unhex(call[5]), mono, wall);
					break;
				case "readcardmem":
					out = p.readExpansionBoardMemory(Integer.parseInt(call[4]), Integer.parseInt(call[5]), mono, wall);
					break;
				case "writecardmem":
					out = p.writeExpansionBoardMemory(Integer.parseInt(call[4]), unhex(call[5]), mono, wall);
					break;
				case "configure":
					out = p.configure(unhex(call[4]), mono, wall);
					break;
				case "writeboard":
					out = p.writeExpansionBoard(Integer.parseInt(call[4]), Integer.parseInt(call[5]),
							Integer.parseInt(call[6]), mono, wall);
					break;
				case "probeevents":
					out = p.probeEventChannel(mono, wall);
					break;
				case "eventstream":
					out = p.setEventStream(call[4].equals("1"), mono, wall);
					break;
				case "readeventstatus":
					out = p.readEventChannelStatus(mono, wall);
					break;
				case "probeaudio":
					out = p.probeAudio(mono, wall);
					break;
				case "readaudiostatus":
					out = p.readAudioStatus(mono, wall);
					break;
				case "sdfreespace":
					out = p.sdFreeSpace(mono, wall);
					break;
				case "sdlist":
					out = p.sdListDirectory(call[5], Integer.parseInt(call[4]), mono, wall);
					break;
				case "sdinfo":
					out = p.sdFileInfo(call[4], mono, wall);
					break;
				case "sddelete":
					out = p.sdDelete(call[4], mono, wall);
					break;
				case "sddownload":
					out = p.sdDownload(call[5], Long.parseLong(call[4]), mono, wall);
					break;
				case "sdabort":
					out = p.sdAbort(mono, wall);
					break;
				case "readnames":
					out = p.readNames(mono, wall);
					break;
				case "writenames":
					out = p.writeNames(new Names(call[4], call[5], call[6], call[7]), mono, wall);
					break;
				case "restorestocknames":
					out = p.restoreStockNames(mono, wall);
					break;
				case "rebootondisconnect":
					out = p.setRebootOnDisconnect(call[4].equals("1"), mono, wall);
					break;
				case "macaddress":
				case "rewrittenbytes":
				case "calibrations":
				case "sdbackuppath":
				case "names":
				case "namecheck":
				case "if820unsupported":
				case "crc":
				case "memoryread":
				case "olderconfig":
				case "eventchannel":
				case "audio":
				case "firmwarerules":
				case "sensorunavailable":
				case "exgmodes":
				case "raterows":
				case "settinggate":
				case "calibdump":
				case "inquiry":
				case "statusbytes":
				case "calibrationwarnings":
				case "timeline":
					// A query: its answer comes first, then the deadline.
					out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
					break;
				case "readbattery":
					out = p.readBattery(mono, wall);
					break;
				case "readstatus":
					out = p.readStatus(mono, wall);
					break;
				case "linklost":
					out = p.linkLost(call[4], mono, wall);
					break;
				default:
					throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + call[1]);
				}
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				List<String> got = new ArrayList<String>();
				if (call[1].equals("macaddress")) {
					String mac = p.getMacAddress();
					got.add("macaddress\t" + (mac == null ? "none" : mac));
				}
				if (call[1].equals("rewrittenbytes")) {
					StringBuilder ranges = new StringBuilder();
					for (RewrittenRange r : p.getConfigRewrittenRanges()) {
						ranges.append(ranges.length() == 0 ? "" : " ")
								.append(String.format("%d+%d/%02x", r.start, r.length, r.mask));
					}
					got.add("rewrittenbytes	" + (ranges.length() == 0 ? "none" : ranges));
				}
				if (call[1].equals("names")) {
					Names n = p.getNames();
					got.add(n == null ? "names\tnone"
							: "names\t" + (p.getNamesValid() ? 1 : 0) + "\t" + n.btClassic + "\t" + n.ble + "\t" + n.usbProduct
									+ "\t" + n.usbManufacturer);
				}
				if (call[1].equals("namecheck")) {
					int field = Integer.parseInt(call[4]);
					String problem = p.nameProblem(field, call[5]);
					got.add("namecheck\t" + p.nameLimit(field) + "\t" + (problem == null ? "none" : problem) + "\t"
							+ p.namePreview(field, call[5]) + "\t" + p.stockName(field));
				}
				if (call[1].equals("if820unsupported")) {
					String why = p.getIf820Unsupported();
					got.add("if820unsupported\t" + (why == null ? "none" : why));
				}
				if (call[1].equals("crc")) {
					got.add("crc\t" + p.getCrcMode() + "\t" + p.getCrcFailures());
				}
				if (call[1].equals("memoryread")) {
					MemoryRead r = p.getMemoryRead();
					got.add(r == null ? "memoryread\tnone"
							: "memoryread\t" + r.command + "\t" + r.offset + "\t" + hex(r.bytes));
				}
				if (call[1].equals("calibdump")) {
					byte[] dump = p.getCalibrationDump();
					got.add(dump == null ? "calibdump\tnone" : "calibdump\t" + hex(dump));
				}
				if (call[1].equals("inquiry")) {
					byte[] reply = p.getInquiryResponse();
					byte[] ids = p.getInquiryChannelIds();
					got.add(reply == null || ids == null ? "inquiry\tnone"
							: "inquiry\t" + hex(reply) + "\t" + hex(ids));
				}
				if (call[1].equals("statusbytes")) {
					byte[] status = p.getStatusBytes();
					Boolean pushed = p.getStatusPushed();
					got.add(status == null || pushed == null ? "statusbytes\tnone"
							: "statusbytes\t" + hex(status) + "\t" + (pushed ? 1 : 0));
				}
				if (call[1].equals("olderconfig")) {
					try (Configuration c = p.editOlderConfiguration()) {
						got.add(c == null ? "olderconfig\tnone" : "olderconfig\t" + hex(c.getBytes()));
					}
				}
				if (call[1].equals("eventchannel")) {
					got.add("eventchannel\t" + known(p.getEventChannel()));
				}
				if (call[1].equals("audio")) {
					got.add("audio\t" + known(p.getAudio()));
				}
				if (call[1].equals("firmwarerules")) {
					// A configuration of the trace's bytes for the connected device, then the firmware's
					// checks made on it for that device.
					DeviceIdentity id = p.getDeviceIdentity();
					Configuration c = null;
					try {
						c = id == null ? null
								: new Configuration(unhex(call[4]), id.hardwareVersion, id.firmwareMajor, id.firmwareMinor,
										id.firmwareInternal, id.expansionBoardId, id.expansionBoardRevision,
										id.expansionBoardSpecial);
					} catch (IllegalArgumentException noConfiguration) {
						// Bytes that make no configuration.
					}
					if (c == null) {
						got.add("firmwarerules\tnone");
					} else {
						try {
							int changed = c.applyFirmwareRules(p);
							got.add("firmwarerules\t" + changed + "\t" + hex(c.getBytes()));
						} finally {
							c.close();
						}
					}
				}
				if (call[1].equals("sensorunavailable") || call[1].equals("exgmodes") || call[1].equals("raterows")
						|| call[1].equals("settinggate")) {
					got.add(call[1] + "\t" + configView(p, call[1], call[4], call.length > 5 ? call[5] : ""));
				}
				if (call[1].equals("sdbackuppath")) {
					got.add("sdbackuppath\t" + p.sdBackupPath(call[5], call[4]));
				}
				if (call[1].equals("calibrations")) {
					for (Calibration c : p.getCalibrations()) {
						double[] values = new double[33];
						System.arraycopy(c.inForce, 0, values, 0, 15);
						System.arraycopy(c.defaults, 0, values, 15, 15);
						values[30] = c.own ? 1 : 0;
						values[31] = c.source;
						values[32] = c.calibratedAtMs;
						got.add("calibration\t" + c.sensorId + "\t" + c.range + "\t" + c.sensor + "\t" + c.rangeLabel + "\t"
								+ bits(values));
					}
				}
				if (call[1].equals("calibrationwarnings")) {
					// A line per warning, none when there is nothing to say.
					got.addAll(warningLines(p.getCalibrationWarnings()));
				}
				if (call[1].equals("timeline")) {
					// How the stream was placed (C ABI 32): the six values (ABI 37) from the Timeline's
					// fields, those of a stream not placed yet for none.
					Timeline t = p.getTimeline();
					got.add("timeline\t" + bits(t == null
							? new double[] { 0, Double.NaN, Double.NaN, 0, Double.NaN, Double.NaN }
							: new double[] { t.source.ordinal() + 1, t.firstSampleMs, t.uncertaintyMs, t.recoveredWraps,
									t.wrapMarginMs, t.skewMs }));
				}
				got.addAll(traceLines(out, p));
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/**
	 * Replays an SD trace through {@link SdDataFile}. An ERROR is thrown as
	 * {@link SdDataFileException}, and written back as the trace's error line.
	 */
	/** An update's steps, as trace lines. */
	static List<String> stepLines(List<If820Update.Step> steps) {
		List<String> out = new ArrayList<String>();
		for (If820Update.Step s : steps) {
			switch (s.kind) {
			case OPEN:
				out.add("step\topen\t" + s.attempt);
				break;
			case RECONNECT:
				out.add("step\treconnect\t" + s.attempt);
				break;
			case DROP:
				out.add("step\tdrop");
				break;
			case WRITE:
				out.add("step\twrite\t" + s.id + "\t" + (s.toData ? 1 : 0) + "\t" + hex(s.bytes));
				break;
			case PROGRESS:
				out.add("step\tprogress\t" + s.sent + "\t" + s.total);
				break;
			case STATUS:
				out.add("step\tstatus\t" + s.text);
				break;
			case FINISHED: {
				If820Update.Result r = s.result;
				int service = r.service == null ? -1 : r.service.equals("secure") ? 1 : 0;
				out.add("step\tfinished\t" + (r.complete ? 1 : 0) + "\t" + (r.cancelled ? 1 : 0) + "\t" + (r.transient_ ? 1 : 0)
						+ "\t" + r.status + "\t" + r.bytes + "\t" + r.crc32 + "\t" + r.chunk + "\t" + service + "\t" + r.durationMs
						+ "\t" + r.message);
				break;
			}
			}
		}
		return out;
	}

	/** Replays a module update's trace through {@link If820Update}. */
	static void replayIf820Update(String name, List<String> lines) {
		String[] create = lines.get(1).split("\t", -1);
		try (If820Update u = new If820Update(unhex(create[1]), Integer.parseInt(create[2]))) {
			int i = 2;
			while (i < lines.size()) {
				String[] c = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", c[0]);
				List<If820Update.Step> steps;
				switch (c[1]) {
				case "start":
					steps = u.start(Long.parseLong(c[2]));
					break;
				case "opened":
					steps = u.opened(Integer.parseInt(c[2]), c[3].equals("1"), Long.parseLong(c[4]));
					break;
				case "openfailed":
					steps = u.openFailed(Integer.parseInt(c[2]), c[5], c[3].equals("1"), Long.parseLong(c[4]));
					break;
				case "written":
					steps = u.written(Integer.parseInt(c[2]), c[3].equals("1"), Long.parseLong(c[4]));
					break;
				case "status":
					steps = u.status(Integer.parseInt(c[2]), Long.parseLong(c[3]));
					break;
				case "linklost":
					steps = u.linkLost(Long.parseLong(c[2]));
					break;
				case "cancel":
					steps = u.cancel(Long.parseLong(c[2]));
					break;
				case "tick":
					steps = u.tick(Long.parseLong(c[2]));
					break;
				default:
					throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + c[1]);
				}
				List<String> got = stepLines(steps);
				long deadline = u.getNextDeadline();
				got.add("deadline\t" + (deadline < 0 ? "none" : Long.toString(deadline)));
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/** A reconnect's actions, as trace lines. */
	static List<String> reconnectActionLines(List<ReconnectAction> actions) {
		List<String> out = new ArrayList<String>();
		for (ReconnectAction a : actions) {
			switch (a.kind) {
			case START_ATTEMPT:
				out.add("action\tstart\t" + a.attempt);
				break;
			case ABANDON_ATTEMPT:
				out.add("action\tabandon\t" + a.attempt + "\t" + (a.reason == ReconnectAction.Reason.TIMEOUT ? "timeout"
						: a.reason == ReconnectAction.Reason.CANCELLED ? "cancelled" : String.valueOf(a.reason)));
				break;
			case ATTEMPT_FAILED:
				out.add("action\tfailed\t" + a.attempt + "\t" + (a.timedOut ? 1 : 0) + "\t"
						+ (a.nextDelayMs < 0 ? "none" : Long.toString(a.nextDelayMs)));
				break;
			case CLOSE_LATE_LINK:
				out.add("action\tcloselate\t" + a.attempt);
				break;
			case FINISHED:
				switch (a.outcome) {
				case CONNECTED:
					out.add("action\tfinished\tconnected");
					break;
				case CANCELLED:
					out.add("action\tfinished\tcancelled");
					break;
				case GAVE_UP:
					out.add("action\tfinished\tgaveup");
					break;
				}
				break;
			}
		}
		return out;
	}

	/** A trace's "after" field as {@link StreamResumeAction#plan} takes it: -1 unknown (null). */
	private static Boolean resumeAfter(String field) {
		int v = Integer.parseInt(field);
		return v < 0 ? null : v != 0;
	}

	/**
	 * Replays a reconnect trace (C ABI 33) through {@link Reconnector}, its policy a
	 * {@link ReconnectPolicy} (-1 limits as null), and its resume calls through
	 * {@link StreamResumeAction#plan}, the trace's -1 as null.
	 */
	static void replayReconnect(String name, List<String> lines) {
		String[] p = lines.get(1).split("\t", -1);
		assertEquals(name + " line 2", "new", p[0]);
		int maxAttempts = Integer.parseInt(p[7]);
		long maxDuration = Long.parseLong(p[8]);
		ReconnectPolicy policy = new ReconnectPolicy(Long.parseLong(p[1]), Long.parseLong(p[2]), Double.parseDouble(p[3]),
				Long.parseLong(p[4]), Long.parseLong(p[5]), Long.parseLong(p[6]), maxAttempts < 0 ? null : maxAttempts,
				maxDuration < 0 ? null : maxDuration);
		try (Reconnector r = new Reconnector(policy, Long.parseLong(p[9]))) {
			int i = 2;
			while (i < lines.size()) {
				String[] c = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", c[0]);
				List<String> got;
				if (c[1].equals("resume")) {
					StreamResumeAction action = StreamResumeAction.plan(c[2].equals("1"), c[3].equals("1"),
							resumeAfter(c[4]), resumeAfter(c[5]));
					got = new ArrayList<String>();
					switch (action) {
					case NONE:
						got.add("resume\tnone");
						break;
					case START_STREAMING:
						got.add("resume\tstart");
						break;
					case START_STREAMING_AND_LOGGING:
						got.add("resume\tstartandlog");
						break;
					}
				} else {
					List<ReconnectAction> actions;
					switch (c[1]) {
					case "tick":
						actions = r.tick(Long.parseLong(c[2]));
						break;
					case "succeeded":
						actions = r.attemptSucceeded(Integer.parseInt(c[2]), Long.parseLong(c[3]));
						break;
					case "failed":
						actions = r.attemptFailed(Integer.parseInt(c[2]), Long.parseLong(c[3]));
						break;
					case "cancel":
						actions = r.cancel();
						break;
					default:
						throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + c[1]);
					}
					got = reconnectActionLines(actions);
					long deadline = r.getNextDeadline();
					got.add("deadline\t" + (deadline < 0 ? "none" : Long.toString(deadline)));
				}
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/** Replays a dock trace through {@link DockProtocol}. */
	static void replayDock(String name, List<String> lines) {
		try (DockProtocol d = new DockProtocol()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				long mono = Long.parseLong(call[2]);
				long wall = Long.parseLong(call[3]);
				List<String> got = new ArrayList<String>();
				Output out = dockCall(name + " line " + (i + 1), d, call, mono, wall, got);
				for (byte[] w : out.getWrites()) {
					got.add("write\t" + hex(w));
				}
				eventLines(out.getEvents(), new ArrayList<Channel>(), got);
				long deadline = d.nextDeadline();
				got.add("deadline\t" + (deadline == Long.MAX_VALUE ? "none" : Long.toString(deadline)));
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/**
	 * Makes one dock trace call through {@link DockProtocol}: its output, with a query's answer added
	 * to {@code got}. Shared with the smart dock traces' Shimmer's UART.
	 */
	static Output dockCall(String where, DockProtocol d, String[] call, long mono, long wall, List<String> got) {
		Output out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
		switch (call[1]) {
		case "connect":
			out = d.connect(mono, wall);
			break;
		case "receive":
			out = d.receive(unhex(call[4]), mono, wall);
			break;
		case "tick":
			out = d.tick(mono, wall);
			break;
		case "linklost":
			out = d.linkLost(call[4], mono, wall);
			break;
		case "readbattery":
			out = d.readBattery(mono, wall);
			break;
		case "readclock":
			out = d.readRealTimeClock(mono, wall);
			break;
		case "setclock":
			out = d.setRealTimeClock(mono, wall);
			break;
		case "readconfig":
			out = d.readConfiguration(mono, wall);
			break;
		case "clockwithconfig": {
			// Whether a configuration write sets the clock first (C ABI 31): it sends nothing, and the
			// setting reads back as given.
			boolean on = !call[4].equals("0");
			d.setClockWithConfiguration(on);
			assertEquals(where + ": the setting read back", on, d.isClockWithConfiguration());
			break;
		}
		case "writeconfig":
			out = d.writeConfiguration(unhex(call[4]), mono, wall);
			break;
		case "readmemory":
			out = d.readExpansionBoardMemory(Integer.parseInt(call[4]), Integer.parseInt(call[5]), mono, wall);
			break;
		case "writememory":
			out = d.writeExpansionBoardMemory(Integer.parseInt(call[4]), unhex(call[5]), mono, wall);
			break;
		case "readbtversion":
			out = d.readBluetoothModuleVersion(mono, wall);
			break;
		case "factorytest":
			out = d.startFactoryTest(Integer.parseInt(call[4]), mono, wall);
			break;
		case "readclocksettime":
			out = d.readClockSetTime(mono, wall);
			break;
		case "writeboardid":
			out = d.writeExpansionBoardId(Integer.parseInt(call[4]), unhex(call[5]), mono, wall);
			break;
		case "enterbootloader":
			out = d.enterBootloader(Integer.parseInt(call[4]), mono, wall);
			break;
		case "writeboard":
			out = d.writeExpansionBoard(Integer.parseInt(call[4]), Integer.parseInt(call[5]),
					Integer.parseInt(call[6]), mono, wall);
			break;
		case "clocksettime": {
			Long ms = d.getClockSetTime();
			got.add("clocksettime\t" + (ms == null ? "none" : bits(new double[] { ms })));
			break;
		}
		case "identity": {
			DeviceIdentity id = d.getDeviceIdentity();
			String mac = d.getMacAddress();
			String device = id == null ? "none"
					: id.hardwareVersion + "\t" + id.firmwareIdentifier + "\t" + id.firmwareMajor + "\t"
							+ id.firmwareMinor + "\t" + id.firmwareInternal + "\t" + id.expansionBoardId + "\t"
							+ id.expansionBoardRevision + "\t" + id.expansionBoardSpecial;
			byte[] config = d.getConfiguration();
			got.add("identity\t" + (mac == null ? "none" : mac) + "\t" + device);
			got.add("configuration\t" + (config.length == 0 ? "none" : hex(config)));
			break;
		}
		case "namesunsupported": {
			String why = d.getNamesUnsupported();
			got.add("namesunsupported\t" + (why == null ? "none" : why));
			break;
		}
		case "readnames": {
			boolean valid = d.readNames(unhex(call[4]));
			Names n = d.getNames();
			String problem = d.getNamesProblem();
			got.add("names\t" + (valid ? 1 : 0) + "\t" + n.btClassic + "\t" + n.ble + "\t" + n.usbProduct + "\t"
					+ n.usbManufacturer + "\t" + (problem == null ? "none" : problem));
			break;
		}
		case "buildnames": {
			byte[] record = d.buildNames(new Names(call[4], call[5], call[6], call[7]));
			got.add("record\t" + (record == null ? "none" : hex(record)));
			break;
		}
		case "namecheck": {
			int field = Integer.parseInt(call[4]);
			String problem = d.nameProblem(field, call[5]);
			got.add("namecheck\t" + d.nameLimit(field) + "\t" + (problem == null ? "none" : problem) + "\t"
					+ d.namePreview(field, call[5]) + "\t" + d.stockName(field));
			break;
		}
		// C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
		case "calibrations":
			got.addAll(calibrationLines(d.getCalibrations()));
			break;
		case "calibrationwarnings":
			got.addAll(warningLines(d.getCalibrationWarnings()));
			break;
		case "rewrittenbytes":
			got.add(rewrittenBytesLine(d.getConfigRewrittenRanges()));
			break;
		// C ABI 49: a configuration of the docked device given the card's calibration file, then edited.
		case "hostcalibrations":
			got.add(hostCalibrationsLine(d, call[4], call[5]));
			break;
		default:
			throw new AssertionError(where + ": unknown call " + call[1]);
		}
		return out;
	}

	/**
	 * A {@code hostcalibrations} query's answer: a new configuration of the docked device, given the
	 * file ({@code -} gives none), then each edit in order, a setting's {@code key=n} or a calibration
	 * typed for a range, {@code calibration:<sensor ID>:<range>:<time ms>=<15 values joined by ;>}.
	 */
	static String hostCalibrationsLine(DockProtocol d, String file, String edits) {
		try (Configuration c = d.editConfiguration()) {
			int taken = c.applyCalibrationDump(file.equals("-") ? new byte[0] : unhex(file));
			if (!edits.equals("-")) {
				for (String edit : edits.split(",")) {
					int eq = edit.indexOf('=');
					String name = edit.substring(0, eq);
					String value = edit.substring(eq + 1);
					if (name.startsWith("calibration:")) {
						String[] f = name.substring("calibration:".length()).split(":");
						String[] text = value.split(";");
						assertEquals(edit, 15, text.length);
						double[] v = new double[15];
						for (int k = 0; k < 15; k++) {
							v[k] = Double.parseDouble(text[k]);
						}
						c.setCalibrationForRange(Integer.parseInt(f[0]), Integer.parseInt(f[1]), Arrays.copyOfRange(v, 0, 3),
								Arrays.copyOfRange(v, 3, 6), Arrays.copyOfRange(v, 6, 15), Long.parseLong(f[2]));
					} else {
						c.set(name, Long.parseLong(value));
					}
				}
			}
			byte[] dump = c.getCalibrationDump();
			return "hostcalibrations\t" + taken + "\t" + hex(c.getBytes()) + "\t" + (dump == null ? "none" : hex(dump));
		}
	}

	/**
	 * Replays a smart dock trace through {@link SmartDockProtocol}, and its {@code uart} calls through
	 * a {@link DockProtocol} for the Shimmer's UART: a new one at each {@code uartconnect}.
	 */
	static void replaySmartDock(String name, List<String> lines) {
		DockProtocol uart = null;
		try (SmartDockProtocol b = new SmartDockProtocol()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				long mono = Long.parseLong(call[2]);
				long wall = Long.parseLong(call[3]);
				List<String> got = new ArrayList<String>();
				Output out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
				long deadline;
				if (call[1].startsWith("uart")) {
					String[] onUart = call.clone();
					onUart[1] = call[1].substring("uart".length());
					if (onUart[1].equals("connect")) {
						if (uart != null) {
							uart.close();
						}
						uart = new DockProtocol();
					}
					out = dockCall(name + " line " + (i + 1), uart, onUart, mono, wall, got);
					deadline = uart.nextDeadline();
				} else {
					switch (call[1]) {
					case "connect":
						out = b.connect(mono, wall);
						break;
					case "receive":
						out = b.receive(unhex(call[4]), mono, wall);
						break;
					case "tick":
						out = b.tick(mono, wall);
						break;
					case "linklost":
						out = b.linkLost(call[4], mono, wall);
						break;
					case "readoccupancy":
						out = b.readOccupancy(mono, wall);
						break;
					case "readactiveslot":
						out = b.readActiveSlot(mono, wall);
						break;
					case "selectslot":
						out = b.selectSlot(Integer.parseInt(call[4]), SlotAccess.values()[Integer.parseInt(call[5])], mono,
								wall);
						break;
					case "disconnectall":
						out = b.disconnectAllSlots(mono, wall);
						break;
					case "base": {
						SmartDockVersion v = b.getSmartDockVersion();
						String version = v == null ? "none"
								: v.hardware + "\t" + v.firmwareIdentifier + "\t" + v.major + "\t" + v.minor + "\t" + v.internal;
						got.add("base\t" + version + "\t" + b.getSlotCount());
						break;
					}
					default:
						throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + call[1]);
					}
					deadline = b.nextDeadline();
				}
				for (byte[] w : out.getWrites()) {
					got.add("write\t" + hex(w));
				}
				eventLines(out.getEvents(), new ArrayList<Channel>(), got);
				got.add("deadline\t" + (deadline == Long.MAX_VALUE ? "none" : Long.toString(deadline)));
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		} finally {
			if (uart != null) {
				uart.close();
			}
		}
	}

	/** Replays a Span trace (C ABI 41) through one {@link SpanProtocol}. */
	static void replaySpan(String name, List<String> lines) {
		try (SpanProtocol s = new SpanProtocol()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				long mono = Long.parseLong(call[2]);
				long wall = Long.parseLong(call[3]);
				List<String> got = new ArrayList<String>();
				Output out = spanCall(name + " line " + (i + 1), s, call, mono, wall, got);
				for (byte[] w : out.getWrites()) {
					got.add("write\t" + hex(w));
				}
				eventLines(out.getEvents(), new ArrayList<Channel>(), got);
				long deadline = s.nextDeadline();
				got.add("deadline\t" + (deadline == Long.MAX_VALUE ? "none" : Long.toString(deadline)));
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/** Makes one Span trace call through {@link SpanProtocol}: its output, with a query's answer added to {@code got}. */
	static Output spanCall(String where, SpanProtocol s, String[] call, long mono, long wall, List<String> got) {
		Output out = new Output(new ArrayList<byte[]>(), new ArrayList<Event>());
		switch (call[1]) {
		case "connect":
			out = s.connect(mono, wall);
			break;
		case "receive":
			out = s.receive(unhex(call[4]), mono, wall);
			break;
		case "tick":
			out = s.tick(mono, wall);
			break;
		case "linklost":
			out = s.linkLost(call[4], mono, wall);
			break;
		case "readsettings":
			out = s.readSettings(mono, wall);
			break;
		case "writesettings":
			out = s.writeSettings(new SpanSettings(Integer.parseInt(call[4]), Integer.parseInt(call[5]),
					Integer.parseInt(call[6]), Integer.parseInt(call[7])), mono, wall);
			break;
		case "spectrumscan":
			out = s.spectrumScan(mono, wall);
			break;
		case "send":
			out = s.send(Integer.parseInt(call[4]), unhex(call[5]), mono, wall);
			break;
		case "requestdata":
			out = s.requestData(Integer.parseInt(call[4]), mono, wall);
			break;
		case "requeststatus":
			out = s.requestStatus(Integer.parseInt(call[4]), mono, wall);
			break;
		case "startrecording":
			out = s.startRecording(Integer.parseInt(call[4]), Integer.parseInt(call[5]), mono, wall);
			break;
		case "stoprecording":
			out = s.stopRecording(Integer.parseInt(call[4]), mono, wall);
			break;
		case "stopall":
			out = s.stopAll(Integer.parseInt(call[4]), mono, wall);
			break;
		case "testcommand":
			out = s.testCommand(Integer.parseInt(call[4]), Integer.parseInt(call[5]), Integer.parseInt(call[6]), mono, wall);
			break;
		case "sync":
			out = s.sync(Integer.parseInt(call[4]), mono, wall);
			break;
		case "sweep":
			// It sends nothing; its times are only the line's.
			s.setSweep(Integer.parseInt(call[4]), Integer.parseInt(call[5]));
			break;
		case "span": {
			// A query: the version's five items and the settings' four, from the typed fields.
			SpanVersion v = s.getSpanVersion();
			SpanSettings st = s.getSettings();
			String version = v == null ? "none"
					: v.hardware + "\t" + v.firmwareIdentifier + "\t" + v.major + "\t" + v.minor + "\t" + v.internal;
			String settings = st == null ? "none" : st.channel + "\t" + st.group + "\t" + st.address + "\t" + st.windowTicks;
			got.add("span\t" + version + "\t" + settings);
			break;
		}
		default:
			throw new AssertionError(where + ": unknown call " + call[1]);
		}
		return out;
	}

	static void replaySdDataFile(String name, List<String> lines) {
		try (SdDataFile f = new SdDataFile()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				List<String> got = new ArrayList<String>();
				if (call[1].equals("calibrationwarnings")) {
					// A query: its answer is the warnings alone, with no events and no records line.
					got.addAll(warningLines(f.getCalibrationWarnings()));
					assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
					i = end;
					continue;
				}
				List<Event> events;
				String error = null;
				try {
					switch (call[1]) {
					case "receive":
						events = f.receive(unhex(call[2]));
						break;
					case "finish":
						events = f.finish();
						break;
					default:
						throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + call[1]);
					}
				} catch (SdDataFileException e) {
					events = e.getEventsBefore();
					error = e.getMessage();
				}
				eventLines(events, f.getChannels(), got);
				if (error != null) {
					got.add("event\terror\t" + error);
				}
				got.add("records\t" + f.getRecords() + "\t" + f.getDroppedRecords());
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/** Calibration warnings (C ABI 30) as trace lines: {@code calibrationwarning <key> <message>}. */
	/** Calibrations as a trace writes them, a line each with the 33 values (C ABI 13). */
	static List<String> calibrationLines(List<Calibration> calibrations) {
		List<String> lines = new ArrayList<String>();
		for (Calibration c : calibrations) {
			double[] values = new double[33];
			System.arraycopy(c.inForce, 0, values, 0, 15);
			System.arraycopy(c.defaults, 0, values, 15, 15);
			values[30] = c.own ? 1 : 0;
			values[31] = c.source;
			values[32] = c.calibratedAtMs;
			lines.add("calibration\t" + c.sensorId + "\t" + c.range + "\t" + c.sensor + "\t" + c.rangeLabel + "\t"
					+ bits(values));
		}
		return lines;
	}

	/** A rewrittenbytes query's answer (C ABI 34): start+length/mask each, the mask in hex, or none. */
	static String rewrittenBytesLine(List<RewrittenRange> ranges) {
		StringBuilder text = new StringBuilder();
		for (RewrittenRange r : ranges) {
			text.append(text.length() == 0 ? "" : " ").append(String.format("%d+%d/%02x", r.start, r.length, r.mask));
		}
		return "rewrittenbytes\t" + (text.length() == 0 ? "none" : text);
	}

	static List<String> warningLines(List<CalibrationWarning> warnings) {
		List<String> lines = new ArrayList<String>();
		for (CalibrationWarning w : warnings) {
			lines.add("calibrationwarning\t" + w.key + "\t" + w.message);
		}
		return lines;
	}

	/**
	 * Replays an SD session's trace through {@link SdSession}: the files chosen with
	 * {@link SdSession#chooseFiles}, whose refusal is written back as the trace's refused line.
	 */
	static void replaySdSession(String name, List<String> lines) {
		try (SdSession s = new SdSession()) {
			int i = 1;
			while (i < lines.size()) {
				String[] call = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", call[0]);
				List<String> got = new ArrayList<String>();
				if (call[1].equals("choosefiles")) {
					try {
						List<String> files = SdSession.chooseFiles(Arrays.asList(call).subList(2, call.length));
						got.add("files\t" + String.join("\t", files));
					} catch (IllegalArgumentException e) {
						got.add("refused\t" + e.getMessage());
					}
				} else {
					List<Event> events;
					switch (call[1]) {
					case "startfile":
						events = s.startFile(call[2]);
						break;
					case "receive":
						events = s.receive(unhex(call[2]));
						break;
					case "finishfile":
						events = s.finishFile();
						break;
					case "finish":
						events = s.finish();
						break;
					default:
						throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + call[1]);
					}
					eventLines(events, s.getChannels(), got);
					got.add("records\t" + s.getRecords() + "\t" + s.getDroppedRecords());
				}
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		}
	}

	/** Replays a factory report trace through {@link FactoryTestReport#parse}, a report per call. */
	static void replayFactoryReports(String name, List<String> lines) {
		int i = 1;
		while (i < lines.size()) {
			String[] call = lines.get(i).split("\t", -1);
			String text = new String(unhex(call[2]), StandardCharsets.UTF_8);
			FactoryTestReport report;
			if (call[1].equals("verisenseparse")) {
				report = FactoryTestReport.parseVerisense(text);
			} else {
				assertEquals(name + " line " + (i + 1), "parse", call[1]);
				report = FactoryTestReport.parse(text);
			}
			List<String> got = new ArrayList<String>();
			recordLines(0, report.getFields(), got);
			for (int t = 0; t < report.getTests().size(); t++) {
				recordLines(t + 1, report.getTests().get(t).getFields(), got);
			}
			for (FactoryTestReport.FailedTest f : report.getFailed()) {
				got.add("failed\t" + f.number + "\t" + (f.test == null ? "none" : f.test));
			}
			int end = i + 1;
			while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
				end++;
			}
			assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
			i = end;
		}
	}

	/**
	 * Replays a file records trace through {@link FileRecords}, a file per call: why it does not read,
	 * or each of its records.
	 */
	static void replayFileRecords(String name, List<String> lines) {
		int i = 1;
		while (i < lines.size()) {
			String[] call = lines.get(i).split("\t", -1);
			assertEquals(name + " line " + (i + 1), "call", call[0]);
			FileRecords file;
			switch (call[1]) {
			case "eventfile":
				file = FileRecords.parseEventFile(unhex(call[2]));
				break;
			case "audiowav":
				// The file's length, then the bytes.
				file = FileRecords.parseAudioWavHeader(unhex(call[3]), Long.parseLong(call[2]));
				break;
			case "audiofingerprint":
				file = FileRecords.parseAudioFingerprintFile(unhex(call[2]));
				break;
			default:
				throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + call[1]);
			}
			List<String> got = new ArrayList<String>();
			if (file.getRefusal() != null) {
				got.add("refused\t" + file.getRefusal());
			} else {
				for (int r = 0; r < file.getRecords().size(); r++) {
					recordLines(r, file.getRecords().get(r), got);
				}
			}
			int end = i + 1;
			while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
				end++;
			}
			assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
			i = end;
		}
	}

	/**
	 * Replays a Verisense session trace through {@link VerisenseSession}, made afresh at each new, and
	 * {@link VerisenseConnectRetry}.
	 */
	static void replayVerisenseSession(String name, List<String> lines) {
		VerisenseSession s = new VerisenseSession();
		VerisenseConnectRetry r = null;
		try {
			int i = 1;
			while (i < lines.size()) {
				String[] c = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", c[0]);
				List<String> got = new ArrayList<String>();
				VerisenseSession.Output out = null;
				switch (c[1]) {
				case "connect":
					out = s.connect(Long.parseLong(c[2]));
					break;
				case "receive":
					out = s.receive(unhex(c[3]), Long.parseLong(c[2]));
					break;
				case "tick":
					out = s.tick(Long.parseLong(c[2]));
					break;
				case "linklost":
					out = s.linkLost(Long.parseLong(c[2]));
					break;
				case "start":
					out = s.startStreaming(Long.parseLong(c[2]));
					break;
				case "stop":
					out = s.stopStreaming(Long.parseLong(c[2]));
					break;
				case "writeconfig":
					out = s.writeOperationalConfig(unhex(c[3]), Long.parseLong(c[2]));
					break;
				case "sync":
					out = s.sync(Long.parseLong(c[2]));
					break;
				case "readcalibration":
					out = s.readCalibration(Long.parseLong(c[2]));
					break;
				case "writecalibration":
					out = s.writeCalibration(unhex(c[3]), Long.parseLong(c[2]));
					break;
				case "ppgledtest":
					out = s.max86xxxLedTest(c[3].equals("1"), Long.parseLong(c[2]));
					break;
				case "debugcommand": {
					// The request the trace gives, as the command and its arguments: the debug mode after the
					// header and the length, then arg0 (one byte, or two LSB first) and arg1 (two, LSB first).
					byte[] request = unhex(c[3]);
					VerisenseSession.DebugCommand command = VerisenseSession.DebugCommand.of(request[3] & 0xFF);
					assertTrue(name + " line " + (i + 1) + ": a debug command", command != null);
					int arg0 = littleEndian(request, 4, Math.min(6, request.length));
					int arg1 = littleEndian(request, 6, Math.min(8, request.length));
					out = s.debugCommand(command, arg0, arg1, Long.parseLong(c[2]));
					break;
				}
				case "factorytestreport":
					out = s.runFactoryTestReport(Integer.parseInt(c[3]), Integer.parseInt(c[4]), Integer.parseInt(c[5]),
							Integer.parseInt(c[6]), Long.parseLong(c[7]), Long.parseLong(c[2]));
					break;
				case "stopfactorytestreport":
					out = s.stopFactoryTestReport(Long.parseLong(c[2]));
					break;
				case "writeproductionconfig":
					out = s.writeProductionConfig(unhex(c[3]), Long.parseLong(c[2]));
					break;
				case "hardwaretest": {
					VerisenseSession.HardwareTest test = VerisenseSession.HardwareTest.of(Integer.parseInt(c[3]));
					assertTrue(name + " line " + (i + 1) + ": a hardware test", test != null);
					out = s.runHardwareTest(test, Integer.parseInt(c[4]), Integer.parseInt(c[5]), Integer.parseInt(c[6]),
							Long.parseLong(c[2]));
					break;
				}
				case "enterdfumode":
					out = s.enterDfuMode(verisenseLink(c[3]), Long.parseLong(c[2]));
					break;
				case "throughputtest":
					out = s.runThroughputTest(Integer.parseInt(c[3]), Long.parseLong(c[2]));
					break;
				case "uploadhubfirmware":
					out = s.uploadHubFirmware(unhex(c[4]), verisenseLink(c[3]), Long.parseLong(c[2]));
					break;
				case "query":
					out = c[3].equals("set_time") ? s.setTime(Long.parseLong(c[4]), Long.parseLong(c[2]))
							: s.query(VERISENSE_QUERIES.get(c[3]), Long.parseLong(c[2]));
					break;
				case "new":
					s.close();
					s = new VerisenseSession();
					break;
				case "retry":
					if (r != null) {
						r.close();
					}
					r = new VerisenseConnectRetry(Integer.parseInt(c[2]));
					break;
				case "retrybegin":
					r.begin();
					break;
				case "retrycancel":
					r.cancel();
					break;
				case "retryfailed": {
					VerisenseSession.Cause cause = c[2].equals("other") ? null : VERISENSE_CAUSES.get(c[2]);
					VerisenseConnectRetry.Decision d = r.failed(cause);
					got.add(d == VerisenseConnectRetry.Decision.AGAIN ? "again\t" + r.getRetry() + "\t" + r.getReason()
							: d == VerisenseConnectRetry.Decision.CANCELLED ? "cancelled" : "giveup");
					break;
				}
				default:
					throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + c[1]);
				}
				if (out != null) {
					verisenseSessionLines(out, s, got);
				}
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		} finally {
			s.close();
			if (r != null) {
				r.close();
			}
		}
	}

	private static final java.util.Map<String, VerisenseSession.Cause> VERISENSE_CAUSES = new java.util.HashMap<String, VerisenseSession.Cause>();
	static {
		VERISENSE_CAUSES.put("timeout", VerisenseSession.Cause.TIMEOUT);
		VERISENSE_CAUSES.put("linklost", VerisenseSession.Cause.LINK_LOST);
		VERISENSE_CAUSES.put("unexpectedreply", VerisenseSession.Cause.UNEXPECTED_REPLY);
		VERISENSE_CAUSES.put("refused", VerisenseSession.Cause.REFUSED);
	}

	/** A session's queries (C ABI 51) by the traces' names: the test's own table, not the binding's names. */
	private static final java.util.Map<String, VerisenseSession.Query> VERISENSE_QUERIES = new java.util.HashMap<String, VerisenseSession.Query>();
	static {
		VERISENSE_QUERIES.put("status", VerisenseSession.Query.STATUS);
		VERISENSE_QUERIES.put("status2", VerisenseSession.Query.STATUS2);
		VERISENSE_QUERIES.put("time", VerisenseSession.Query.TIME);
		VERISENSE_QUERIES.put("set_time", VerisenseSession.Query.SET_TIME);
		VERISENSE_QUERIES.put("ble_link_parameters", VerisenseSession.Query.BLE_LINK_PARAMETERS);
		VERISENSE_QUERIES.put("ble_link_optimisation", VerisenseSession.Query.BLE_LINK_OPTIMISATION);
		VERISENSE_QUERIES.put("pending_events", VerisenseSession.Query.PENDING_EVENTS);
		VERISENSE_QUERIES.put("event_log", VerisenseSession.Query.EVENT_LOG);
		VERISENSE_QUERIES.put("record_buffer_details", VerisenseSession.Query.RECORD_BUFFER_DETAILS);
		VERISENSE_QUERIES.put("rwc_schedule", VerisenseSession.Query.RWC_SCHEDULE);
		VERISENSE_QUERIES.put("flash_lookup_table", VerisenseSession.Query.FLASH_LOOKUP_TABLE);
		VERISENSE_QUERIES.put("production_config", VerisenseSession.Query.PRODUCTION_CONFIG);
		VERISENSE_QUERIES.put("operational_config", VerisenseSession.Query.OPERATIONAL_CONFIG);
	}

	/** A trace's link (C ABI 53): 0 for BLE, 1 for USB. */
	private static VerisenseSession.Link verisenseLink(String code) {
		return code.equals("1") ? VerisenseSession.Link.USB : VerisenseSession.Link.BLE;
	}

	private static String causeName(VerisenseSession.Cause cause) {
		for (java.util.Map.Entry<String, VerisenseSession.Cause> e : VERISENSE_CAUSES.entrySet()) {
			if (e.getValue() == cause) {
				return e.getKey();
			}
		}
		throw new AssertionError(cause);
	}

	/** A Verisense session's output in the trace's form: writes, events, the next deadline. */
	static void verisenseSessionLines(VerisenseSession.Output out, VerisenseSession s, List<String> lines) {
		for (VerisenseSession.Write w : out.writes) {
			lines.add("write\t" + (w.withResponse ? 1 : 0) + "\t" + hex(w.bytes));
		}
		for (VerisenseSession.Event e : out.events) {
			switch (e.kind) {
			case STATE_CHANGED:
				lines.add("event\tstate\t" + e.state);
				break;
			case READY:
				lines.add("event\tready");
				FieldRecord p = e.production;
				lines.add("production\t" + (p == null ? 0 : p.keys().size()));
				if (p != null) {
					for (String key : p.keys()) {
						lines.add(p.isText(key) ? "text\t" + key + "\t" + p.text(key)
								: "number\t" + key + "\t" + bits(new double[] { p.number(key) }));
					}
				}
				lines.add("operational\t" + (e.operational == null ? "none" : hex(e.operational)));
				break;
			case RESULT:
				lines.add("event\tresult\t" + e.request.name().toLowerCase(java.util.Locale.ROOT) + "\t" + (e.complete ? 1 : 0)
						+ "\t" + e.message);
				break;
			case STREAM:
				lines.add("event\tstream\t" + hex(e.bytes));
				break;
			case SYNC_DATA:
				lines.add("event\tsyncdata\t" + e.index + "\t" + hex(e.bytes));
				break;
			case SYNC_RESULT:
				lines.add("event\tsyncresult\t" + (e.complete ? 1 : 0) + "\t" + e.payloads + "\t" + e.message);
				break;
			case DISCARDED:
				lines.add("event\tdiscarded\t" + e.message);
				break;
			case ERROR:
				lines.add("event\terror\t" + causeName(e.cause) + "\t" + e.message);
				break;
			// An operation's events, each from its typed fields, so that their reading of the values is
			// checked too.
			case CALIBRATION:
				lines.add("event\tcalibration\t" + (e.calibrationBlocks == null ? "none" : e.calibrationBlocks.toString())
						+ "\t" + (e.bytes == null ? "" : hex(e.bytes)));
				break;
			case PPG_LED_TEST_FAILED:
				lines.add("event\tppgledtestfailed\t" + e.ppgLedTestFailure.libraryName + "\t"
						+ (e.hasMax86xxx == null ? "unknown" : e.hasMax86xxx ? "1" : "0"));
				break;
			case DEBUG_REPLY:
				lines.add("event\tdebugreply\t" + e.debugCommand.libraryName + "\t" + hex(e.bytes));
				break;
			case PAYLOAD_CRC_ERRORS: {
				StringBuilder banks = new StringBuilder();
				for (int bank : e.bankIndexes) {
					banks.append(banks.length() == 0 ? "" : ",").append(bank);
				}
				lines.add("event\tpayloadcrcerrors\t" + e.bankIndexes.length + "\t" + banks);
				break;
			}
			case FACTORY_TEST_REPORT_TEXT:
				lines.add("event\tfactorytestreporttext\t" + hex(e.message.getBytes(StandardCharsets.UTF_8)));
				break;
			case FACTORY_TEST_REPORT:
				lines.add("event\tfactorytestreport\t" + e.factoryTestOutcome + "\t"
						+ hex(e.message.getBytes(StandardCharsets.UTF_8)));
				break;
			case THROUGHPUT:
				lines.add("event\tthroughput\t" + bits(new double[] { e.throughput.bytes, e.throughput.chunks,
						e.throughput.elapsedMs, e.throughput.bytesPerSecond }));
				break;
			case HUB_FIRMWARE_PROGRESS:
				lines.add("event\thubfirmwareprogress\t" + e.page + "\t" + e.pages);
				break;
			case HUB_FIRMWARE_VERSION:
				lines.add("event\thubfirmwareversion\t" + e.message);
				break;
			case OPERATION_RESULT:
				assertEquals(e.operation == VerisenseSession.Operation.DEBUG_COMMAND, e.debugCommand != null);
				assertEquals(e.operation == VerisenseSession.Operation.HARDWARE_TEST, e.hardwareTest != null);
				lines.add("event\toperation\t"
						+ (e.debugCommand != null ? e.debugCommand.libraryName
								: e.hardwareTest != null ? "hardware_test_" + e.hardwareTest.code : e.operation.libraryName)
						+ "\t" + (e.complete ? 1 : 0) + "\t" + e.message);
				break;
			case QUERY_RESULT:
				assertEquals(e.query, VERISENSE_QUERIES.get(e.query.libraryName));
				lines.add("event\tquery\t" + e.query.libraryName + "\t" + (e.complete ? 1 : 0) + "\t"
						+ (e.bytes == null ? "none" : hex(e.bytes)) + "\t" + e.message);
				break;
			}
		}
		long deadline = s.getNextDeadline();
		lines.add("deadline\t" + (deadline < 0 ? "none" : Long.toString(deadline)));
	}

	/**
	 * Replays a Verisense DFU trace through {@link VerisenseDfu}, made afresh at each secure or buttonless
	 * call, and {@link VerisenseDfuAttempts}.
	 */
	static void replayVerisenseDfu(String name, List<String> lines) {
		VerisenseDfu d = null;
		VerisenseDfuAttempts a = null;
		try {
			int i = 1;
			while (i < lines.size()) {
				String[] c = lines.get(i).split("\t", -1);
				assertEquals(name + " line " + (i + 1), "call", c[0]);
				List<String> got = new ArrayList<String>();
				List<VerisenseDfu.Step> steps = null;
				switch (c[1]) {
				case "secure": {
					if (d != null) {
						d.close();
					}
					int ping = Integer.parseInt(c[5]);
					int attempts = Integer.parseInt(c[6]);
					int timeout = Integer.parseInt(c[7]);
					d = c[2].equals("serial") ? VerisenseDfu.serial(unhex(c[8]), unhex(c[9]), ping, attempts, timeout)
							: VerisenseDfu.ble(Integer.parseInt(c[3]), Integer.parseInt(c[4]), unhex(c[8]), unhex(c[9]), ping,
									attempts, timeout);
					break;
				}
				case "buttonless":
					if (d != null) {
						d.close();
					}
					d = VerisenseDfu.buttonless();
					break;
				case "start":
					steps = d.start(Long.parseLong(c[2]));
					break;
				case "received":
					steps = d.received(unhex(c[3]), Long.parseLong(c[2]));
					break;
				case "written":
					steps = d.written(Integer.parseInt(c[2]), c[3].equals("1"), Long.parseLong(c[4]));
					break;
				case "linklost":
					steps = d.linkLost(Long.parseLong(c[2]));
					break;
				case "cancel":
					steps = d.cancel(Long.parseLong(c[2]));
					break;
				case "tick":
					steps = d.tick(Long.parseLong(c[2]));
					break;
				case "writesize":
					got.add("writesize\t" + d.getWriteSize());
					break;
				case "attempts":
					if (a != null) {
						a.close();
					}
					a = new VerisenseDfuAttempts(c[2].equals("enterdfumode") ? VerisenseDfuAttempts.Stage.ENTER_DFU_MODE
							: VerisenseDfuAttempts.Stage.TRANSFER, Integer.parseInt(c[3]));
					got.add("attempt\t" + a.getAttempt() + "\t" + a.getTotal());
					break;
				case "attemptfailed": {
					int next = a.failed(c[2].equals("1"), c[3].equals("1"), c[4].equals("1"));
					got.add(next == 0 ? "retry\tnone"
							: "retry\t" + next + "\t" + VerisenseDfuAttempts.RETRY_DELAY_MS + "\t" + a.getStatus());
					got.add("attempt\t" + a.getAttempt() + "\t" + a.getTotal());
					break;
				}
				default:
					throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + c[1]);
				}
				if (steps != null) {
					for (VerisenseDfu.Step step : steps) {
						got.add(dfuStepLine(step));
					}
					long deadline = d.getNextDeadline();
					got.add("deadline\t" + (deadline < 0 ? "none" : Long.toString(deadline)));
				}
				int end = i + 1;
				while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
					end++;
				}
				assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
				i = end;
			}
		} finally {
			if (d != null) {
				d.close();
			}
			if (a != null) {
				a.close();
			}
		}
	}

	/** A DFU step in the trace's form; the channel by its name, so that the binding's codes are checked. */
	static String dfuStepLine(VerisenseDfu.Step s) {
		switch (s.kind) {
		case WRITE:
			String channel = s.channel.name().toLowerCase(java.util.Locale.ROOT).replace("_", "");
			return "step\twrite\t" + s.id + "\t" + channel + "\t" + hex(s.bytes);
		case PROGRESS:
			return "step\tprogress\t" + s.object.name().toLowerCase(java.util.Locale.ROOT) + "\t" + s.sent + "\t" + s.total;
		case STATUS:
			return "step\tstatus\t" + s.text;
		case LOG:
			return "step\tlog\t" + s.text;
		default:
			VerisenseDfu.Outcome o = s.outcome;
			return "step\tfinished\t" + (o.complete ? 1 : 0) + "\t" + (o.cancelled ? 1 : 0) + "\t" + (o.transient_ ? 1 : 0)
					+ "\t" + o.result + "\t" + o.extendedError + "\t" + o.firmwareBytes + "\t" + o.message;
		}
	}

	/** The little-endian value of {@code bytes[from..to)}; 0 where there are none. */
	private static int littleEndian(byte[] bytes, int from, int to) {
		int value = 0;
		for (int i = to - 1; i >= from; i--) {
			value = (value << 8) | (bytes[i] & 0xFF);
		}
		return value;
	}

	/**
	 * The trace's button logging codes, SHIMMER_BUTTON_LOGGING_*, as the binding's choices: the
	 * replay's own table, so that a wrong code in the binding fails it.
	 */
	private static final Configuration.ButtonLogging[] BUTTON_LOGGING = { Configuration.ButtonLogging.AS_BEFORE,
			Configuration.ButtonLogging.NONE, Configuration.ButtonLogging.SINGLE_PRESS,
			Configuration.ButtonLogging.DOUBLE_PRESS };

	private static int buttonLoggingCode(Configuration.ButtonLogging logging) {
		return Arrays.asList(BUTTON_LOGGING).indexOf(logging);
	}

	/**
	 * Replays a button mode trace through {@link Configuration}'s button mode calls, each a pure call:
	 * the trace's codes made the binding's types going in, and its types made codes coming out.
	 */
	static void replayButtonMode(String name, List<String> lines) {
		int i = 1;
		while (i < lines.size()) {
			String[] c = lines.get(i).split("\t", -1);
			assertEquals(name + " line " + (i + 1), "call", c[0]);
			List<String> got = new ArrayList<String>();
			switch (c[1]) {
			case "split": {
				Configuration.ButtonModeParts parts = Configuration.splitButtonMode(Integer.parseInt(c[2]));
				got.add("split\t" + (parts.recordsPresses ? 1 : 0) + "\t" + buttonLoggingCode(parts.logging));
				break;
			}
			case "join": {
				Integer mode = Configuration.joinButtonMode(c[2].equals("1"), BUTTON_LOGGING[Integer.parseInt(c[3])]);
				got.add("join\t" + (mode == null ? "none" : mode.toString()));
				break;
			}
			case "canrecord":
				got.add("canrecord\t"
						+ (Configuration.canRecordPressesWith(BUTTON_LOGGING[Integer.parseInt(c[2])]) ? 1 : 0));
				break;
			case "withrecording":
				got.add("withrecording\t" + Configuration.withPressRecording(Integer.parseInt(c[2]), c[3].equals("1")));
				break;
			case "options":
				for (Configuration.ButtonLoggingOption o : Configuration.buttonLoggingOptions()) {
					got.add("option\t" + buttonLoggingCode(o.logging) + "\t" + o.label);
				}
				break;
			default:
				throw new AssertionError(name + " line " + (i + 1) + ": unknown call " + c[1]);
			}
			int end = i + 1;
			while (end < lines.size() && !lines.get(end).startsWith("call\t")) {
				end++;
			}
			assertEquals(name + ": the output of the call on line " + (i + 1), lines.subList(i + 1, end), got);
			i = end;
		}
	}

	/** A report's record in the trace's form: its index, then each field, text as the hex of its UTF-8. */
	static void recordLines(int index, FieldRecord record, List<String> lines) {
		lines.add("record\t" + index);
		for (String key : record.keys()) {
			if (record.isText(key)) {
				lines.add("text\t" + key + "\t" + hex(record.text(key).getBytes(StandardCharsets.UTF_8)));
			} else {
				lines.add("number\t" + key + "\t" + bits(new double[] { record.number(key) }));
			}
		}
	}

	/** A call's output in the trace's form: writes, events, the next deadline. */
	static List<String> traceLines(Output out, LogAndStreamProtocol p) {
		List<String> lines = new ArrayList<String>();
		for (byte[] w : out.getWrites()) {
			lines.add("write\t" + hex(w));
		}
		eventLines(out.getEvents(), p.getChannels(), lines);
		long deadline = p.nextDeadline();
		lines.add("deadline\t" + (deadline == Long.MAX_VALUE ? "none" : Long.toString(deadline)));
		return lines;
	}

	/** The slot and the access as the C ABI gives them; 0 and -1 for none. */
	private static double[] activeSlotValues(ActiveSlot active) {
		return active == null ? new double[] { 0, -1 } : new double[] { active.slot, active.access.ordinal() };
	}

	/** Events in the trace's form; INITIALISED is followed by the channel list. */
	static void eventLines(List<Event> events, List<Channel> channels, List<String> lines) {
		for (Event e : events) {
			switch (e.type) {
			case STATE_CHANGED:
				lines.add("event\tstate\t" + e.state);
				break;
			case INITIALISED:
				lines.add("event\tinitialised\t" + e.message);
				for (Channel c : channels) {
					String format = c.format == Channel.Format.CALIBRATED ? "CAL" : "UNCAL";
					lines.add("channel\t" + format + "\t" + c.units + "\t" + c.name);
				}
				break;
			case SAMPLE:
				lines.add("event\tsample\t" + hex(e.packet) + "\t" + bits(e.values));
				break;
			case DATA_RATE_PROGRESS:
				lines.add("event\trateprogress\t" + bits(e.values));
				break;
			case DATA_RATE_RESULT:
				lines.add("event\trateresult\t" + bits(e.values) + "\t" + e.message);
				break;
			case CONFIGURATION_RESULT:
				lines.add("event\tconfigresult\t" + bits(e.values) + "\t" + e.message);
				break;
			case BATTERY:
				lines.add("event\tbattery\t" + bits(e.values) + "\t" + e.message);
				break;
			case STATUS:
				lines.add("event\tstatus\t" + bits(e.values) + "\t" + e.message);
				break;
			case REAL_TIME_CLOCK:
				lines.add("event\tclock\t" + bits(e.values));
				break;
			case LOGGING_RESULT:
				lines.add("event\tloggingresult\t" + bits(e.values) + "\t" + e.message);
				break;
			case FACTORY_TEST_RESULT:
				lines.add("event\tfactorytest\t" + bits(e.values) + "\t" + hex(e.message.getBytes(StandardCharsets.UTF_8)));
				break;
			case FACTORY_TEST_REPORT_TEXT:
				lines.add("event\tfactorytestreporttext\t" + hex(e.message.getBytes(StandardCharsets.UTF_8)));
				break;
			case COMMAND_RESULT:
				lines.add("event\tcommandresult\t" + bits(e.values) + "\t" + e.message);
				break;
			case SD_RESULT:
				// From the typed result, so that its reading of the values is checked too.
				lines.add("event\tsdresult\t" + bits(SdResult.of(e).values()) + "\t" + SdResult.of(e).message);
				for (SdEntry entry : SdResult.of(e).entries) {
					lines.add("sdentry\t" + bits(entry.values()) + "\t" + entry.name);
				}
				break;
			case NAMES_RESULT:
				lines.add("event\tnamesresult\t" + bits(NamesResult.of(e).values()) + "\t" + NamesResult.of(e).message);
				break;
			case SD_DATA:
				lines.add("event\tsddata\t" + bits(new double[] { e.sdOffset }) + "\t" + hex(e.packet));
				break;
			case EXPANSION_BOARD_MEMORY:
				lines.add("event\tmemory\t" + bits(new double[] { e.memoryOffset }) + "\t" + hex(e.packet));
				break;
			case DOCK_RESULT:
				// From the typed result, so that its reading of the codes is checked too.
				lines.add("event\tdockresult\t" + bits(DockResult.of(e).values()) + "\t" + DockResult.of(e).message);
				break;
			case OCCUPANCY: {
				// From the typed slots, active slot and result, so that their reading of the values is
				// checked too.
				double[] held = new double[e.occupancy.length];
				for (int k = 0; k < held.length; k++) {
					held[k] = e.occupancy[k] ? 1 : 0;
				}
				lines.add("event\toccupancy\t" + bits(held));
				break;
			}
			case ACTIVE_SLOT:
				lines.add("event\tactiveslot\t" + bits(activeSlotValues(ActiveSlot.of(e))));
				break;
			case SMARTDOCK_RESTARTED:
				lines.add("event\trestarted");
				break;
			case SMARTDOCK_RESULT:
				lines.add("event\tbaseresult\t" + bits(SmartDockResult.of(e).values()) + "\t" + SmartDockResult.of(e).message);
				break;
			// A Span's (C ABI 41), each from its typed fields, so that their reading of the values is
			// checked too.
			case SPAN_SETTINGS:
				lines.add("event\tspansettings\t" + bits(SpanSettings.of(e).values()));
				break;
			case SPECTRUM: {
				double[] points = new double[e.spectrum.length];
				for (int k = 0; k < points.length; k++) {
					points[k] = e.spectrum[k] == null ? Double.NaN : e.spectrum[k];
				}
				lines.add("event\tspectrum\t" + bits(points));
				break;
			}
			case NODE_DATA:
				lines.add("event\tnodedata\t" + bits(concat(RadioFrame.of(e).values(), NodeData.of(e).values())) + "\t" + hex(RadioFrame.of(e).payload));
				break;
			case NODE_STATUS:
				lines.add("event\tnodestatus\t" + bits(concat(RadioFrame.of(e).values(), NodeStatus.of(e).values())) + "\t" + hex(RadioFrame.of(e).payload));
				break;
			case RADIO_FRAME:
				lines.add("event\tradioframe\t" + bits(RadioFrame.of(e).values()) + "\t" + hex(RadioFrame.of(e).payload));
				break;
			case POWER_ON_RESET:
				lines.add("event\tpoweronreset");
				break;
			case SPAN_RESULT:
				lines.add("event\tspanresult\t" + bits(SpanResult.of(e).values()) + "\t" + SpanResult.of(e).message);
				break;
			// The event channel's and audio recording's events, each from its typed result, so that
			// its reading of the values is checked too.
			case EVENT_STREAM_RESULT:
				lines.add("event\teventstream\t" + bits(EventStreamResult.of(e).values()) + "\t" + EventStreamResult.of(e).message);
				break;
			case EVENT_RECORD:
				lines.add("event\teventrecord\t" + bits(EventRecord.of(e).values()) + "\t" + EventRecord.of(e).message);
				break;
			case EVENT_CHANNEL_STATUS:
				lines.add("event\teventstatus\t" + bits(EventChannelStatus.of(e).values()) + "\t" + EventChannelStatus.of(e).message);
				break;
			case AUDIO_SUPPORT:
				lines.add("event\taudiosupport\t" + bits(new double[] { known(e.audioSupport) }) + "\t" + e.message);
				break;
			case AUDIO_STATUS:
				lines.add("event\taudiostatus\t" + bits(AudioStatus.of(e).values()) + "\t" + AudioStatus.of(e).message);
				break;
			case ERROR:
				lines.add("event\terror\t" + e.message);
				break;
			case DISCARDED:
				lines.add("event\tdiscarded\t" + e.message);
				break;
			case LINK_LOST:
				lines.add("event\tlinklost\t" + e.message);
				break;
			}
		}
	}

	/** Two runs of values, one after the other. */
	static double[] concat(double[] a, double[] b) {
		double[] both = Arrays.copyOf(a, a.length + b.length);
		System.arraycopy(b, 0, both, a.length, b.length);
		return both;
	}

	/** An answer that may not be known yet, as the C ABI gives it: 1, 0, or -1 for not known. */
	static int known(Boolean answer) {
		return answer == null ? -1 : answer ? 1 : 0;
	}

	/** Doubles as the 16 hex digits of their IEEE bits, separated by spaces. */
	/** A double as the 16 hex digits of its IEEE bits, as the trace writes it; "none" for NaN. */
	static String doubleBits(double value) {
		return Double.isNaN(value) ? "none" : bits(new double[] { value });
	}

	/**
	 * A configuration of the connected device with the trace's edits made, and what the view asks of
	 * it: the answer line without its op.
	 */
	static String configView(LogAndStreamProtocol p, String op, String edits, String key) {
		try (Configuration c = p.editConfiguration()) {
			assertNotNull("a configuration after the handshake", c);
			if (!edits.equals("-")) {
				for (String edit : edits.split(",")) {
					String[] nv = edit.split("=");
					if (nv[0].startsWith("sensor:")) {
						c.setSensorEnabled(nv[0].substring(7), nv[1].equals("1"));
					} else if (nv[0].equals("exgmode")) {
						c.setExgMode(Integer.parseInt(nv[1]));
					} else if (nv[0].equals("eventchannel")) {
						c.setEventChannel(nv[1].equals("1"));
					} else if (nv[0].equals("audio")) {
						c.setAudio(nv[1].equals("1"));
					} else if (nv[0].equals("sampling")) {
						c.setSamplingRate(Double.parseDouble(nv[1]));
					} else {
						c.set(nv[0], Long.parseLong(nv[1]));
					}
				}
			}
			switch (op) {
			case "sensorunavailable": {
				String why = c.sensorUnavailable(key);
				return key + "\t" + (why == null ? "none" : why);
			}
			case "settinggate": {
				String why = c.settingGate(key);
				return key + "\t" + (why == null ? "none" : why);
			}
			case "exgmodes": {
				StringBuilder labels = new StringBuilder();
				for (Configuration.ExgMode m : c.getExgModes()) {
					labels.append(labels.length() == 0 ? "" : "|").append(m.label);
				}
				return c.getExgMode() + "\t" + (labels.length() == 0 ? "none" : labels) + "\t" + hex(c.getBytes());
			}
			default: {
				StringBuilder rows = new StringBuilder();
				for (Configuration.RateRow r : c.getRateRows()) {
					rows.append(rows.length() == 0 ? "" : " ").append(r.sensor).append(':').append(doubleBits(r.hz))
							.append(':').append(r.covers ? 1 : 0);
				}
				StringBuilder problems = new StringBuilder();
				for (String problem : c.getProblems()) {
					problems.append(problems.length() == 0 ? "" : "|").append(problem);
				}
				return (rows.length() == 0 ? "none" : rows) + "\t" + (problems.length() == 0 ? "none" : problems);
			}
			}
		}
	}

	public static String bits(double[] values) {
		StringBuilder sb = new StringBuilder();
		for (double v : values) {
			if (sb.length() > 0) {
				sb.append(' ');
			}
			sb.append(String.format("%016x", Double.doubleToRawLongBits(v)));
		}
		return sb.toString();
	}

	public static String hex(byte[] bytes) {
		StringBuilder sb = new StringBuilder();
		for (byte b : bytes) {
			sb.append(String.format("%02x", b & 0xFF));
		}
		return sb.toString();
	}

	public static byte[] unhex(String text) {
		byte[] bytes = new byte[text.length() / 2];
		for (int i = 0; i < bytes.length; i++) {
			bytes[i] = (byte) Integer.parseInt(text.substring(2 * i, 2 * i + 2), 16);
		}
		return bytes;
	}
}
