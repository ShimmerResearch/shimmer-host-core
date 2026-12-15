package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.List;

import org.junit.Test;

/** The Java binding's own behaviour, beyond what the traces cover. */
public class LogAndStreamProtocolTest {

	private static final long MONO = 1000;
	private static final long WALL = 1790960000000L;

	@Test
	public void theLibraryIsTheVersionThisBindingWasBuiltFor() {
		assertEquals("0.1.0", LogAndStreamProtocol.libraryVersion());
	}

	@Test
	public void aNewProtocolIsDisconnectedWithNothingPending() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals(LogAndStreamProtocol.State.DISCONNECTED, p.getState());
			assertEquals(Long.MAX_VALUE, p.nextDeadline());
			assertTrue(Double.isNaN(p.getSamplingRate()));
			assertTrue(p.getChannels().isEmpty());
		}
	}

	@Test
	public void theHandshakeStartsOnTheMonotonicClock() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			Output out = p.connect(MONO, WALL);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(MONO + 300, p.nextDeadline());
			// The wall clock jumping a day ahead does not start it early.
			assertTrue(p.tick(MONO + 299, WALL + 86_400_000L).isEmpty());
			out = p.tick(MONO + 300, WALL);
			assertEquals(1, out.getWrites().size());
			assertTrue(Arrays.equals(new byte[] { 0x3F }, out.getWrites().get(0)));
		}
	}

	@Test
	public void aClosedProtocolRefusesCalls() {
		LogAndStreamProtocol p = new LogAndStreamProtocol();
		p.close();
		p.close(); // a second close does nothing
		try {
			p.connect(MONO, WALL);
			fail("a closed protocol was used");
		} catch (IllegalStateException expected) {
			assertTrue(expected.getMessage().contains("closed"));
		}
	}

	/**
	 * What a host building configuration bytes reads: the device's configuration as the handshake read
	 * it (in this trace, the bytes then written back unchanged), and the device it came from.
	 */
	@Test
	public void aHostReadsTheConfigurationAndTheDeviceItCameFrom() throws Exception {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		List<String> lines = Files.readAllLines(new File(dir, "config_bytes_unchanged.trace").toPath(),
				StandardCharsets.UTF_8);
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals(0, p.getConfiguration().length);
			assertNull(p.getDeviceIdentity());
			byte[] written = null;
			for (String line : lines) {
				String[] call = line.split("\t", -1);
				if (!call[0].equals("call")) {
					continue;
				}
				long mono = Long.parseLong(call[2]);
				long wall = Long.parseLong(call[3]);
				if (call[1].equals("writeconfig")) {
					written = TraceReplayTest.unhex(call[4]);
					break;
				} else if (call[1].equals("connect")) {
					p.connect(mono, wall);
				} else if (call[1].equals("receive")) {
					p.receive(TraceReplayTest.unhex(call[4]), mono, wall);
				} else if (call[1].equals("tick")) {
					p.tick(mono, wall);
				}
			}
			assertEquals(384, p.getConfiguration().length);
			assertArrayEquals(written, p.getConfiguration());
			DeviceIdentity d = p.getDeviceIdentity();
			assertEquals("hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1", d.toString());
		}
	}

	/** Logging is started and stopped from READY only; asked for before, it is refused unsent. */
	@Test
	public void loggingAskedForBeforeTheHandshakeIsRefused() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			Output out = p.startLogging(MONO + 10, WALL + 10);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(Event.Type.DISCARDED, out.getEvents().get(0).type);
			assertEquals("start_logging() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
	}

	/**
	 * Streaming and logging are started together from READY only, and stopped from READY or while
	 * streaming; asked for before, either is refused unsent.
	 */
	@Test
	public void streamingAndLoggingTogetherAskedForBeforeTheHandshakeAreRefused() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			Output out = p.startStreamingAndLogging(MONO + 10, WALL + 10);
			assertTrue(out.getWrites().isEmpty());
			assertEquals("start_streaming_and_logging() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			Output out = p.stopStreamingAndLogging(MONO + 10, WALL + 10);
			assertEquals("stop_streaming_and_logging() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
	}

	/** The factory test is run from READY only; asked for before, it is refused unsent. */
	@Test
	public void aFactoryTestAskedForBeforeTheHandshakeIsRefused() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			Output out = p.startFactoryTest(2, MONO + 10, WALL + 10);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(Event.Type.DISCARDED, out.getEvents().get(0).type);
			assertEquals("start_factory_test() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
	}

	/**
	 * Before the handshake there is no MAC address, and the Bluetooth module's version is read from
	 * READY only: asked for before, it is refused unsent, and the red LED toggle likewise.
	 */
	@Test
	public void theMacAddressIsNullAndTheCommandsAreRefusedBeforeTheHandshake() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertNull(p.getMacAddress());
			p.connect(MONO, WALL);
			Output out = p.readBluetoothModuleVersion(MONO + 10, WALL + 10);
			assertTrue(out.getWrites().isEmpty());
			assertEquals("read_bluetooth_module_version() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			Output out = p.toggleLed(MONO + 10, WALL + 10);
			assertEquals("toggle_led() not sent; called in state Connecting", out.getEvents().get(0).message);
		}
	}

	@Test
	public void aLinkLostReasonComesBackAsGiven() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			String reason = "déconnecté: 设备已关闭";
			Output out = p.linkLost(reason, MONO + 10, WALL + 10);
			assertEquals(Event.Type.LINK_LOST, out.getEvents().get(0).type);
			assertEquals(reason, out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.DISCONNECTED, p.getState());
			assertFalse(out.getEvents().isEmpty());
		}
	}

	/** C ABI 35's running settings: refused as an argument when out of range, a call before READY is refused unsent. */
	@Test
	public void runningSettingsRefuseBadArgumentsAndTheWrongState() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			try {
				p.writeRunningSettings(51.2, new byte[2], null, null, MONO, WALL);
				fail("sensors of 2 bytes");
			} catch (IllegalArgumentException expected) {
				// refused as an argument
			}
			try {
				p.writeRunningSettings(51.2, null, 8, null, MONO, WALL);
				fail("a GSR range of 8");
			} catch (IllegalArgumentException expected) {
				// refused as an argument
			}
			p.connect(MONO, WALL);
			Output out = p.writeRunningSettings(51.2, new byte[] { (byte) 0xa0, 0x20, 0 }, 5, true, MONO, WALL);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
	}

	/**
	 * Before the handshake: checksums off, none failed, nothing read by address and no older
	 * settings; each of C ABI 21's commands is refused unsent, as any call from the wrong state
	 * is, and a mode that is not a byte is refused as an argument.
	 */
	@Test
	public void theLastSmallCommandsBeforeTheHandshake() {
		String[] calls = { "set_crc_mode", "update_calibration_dump", "read_configuration_memory",
				"write_configuration_memory", "read_expansion_board_memory", "write_expansion_board_memory",
				"set_real_time_clock_at", "inquire", "read_calibration_dump" };
		for (int i = 0; i < calls.length; i++) {
			try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
				assertEquals(0, p.getCrcMode());
				assertEquals(0, p.getCrcFailures());
				assertNull(p.getMemoryRead());
				assertNull(p.editOlderConfiguration());
				p.connect(MONO, WALL);
				long m = MONO + 10, w = WALL + 10;
				Output out;
				switch (i) {
				case 0: out = p.setCrcMode(0, m, w); break;
				case 1: out = p.updateCalibrationDump(m, w); break;
				case 2: out = p.readConfigurationMemory(0, 4, m, w); break;
				case 3: out = p.writeConfigurationMemory(0, new byte[] { 1 }, m, w); break;
				case 4: out = p.readExpansionBoardMemory(0, 4, m, w); break;
				case 5: out = p.writeExpansionBoardMemory(0, new byte[] { 1 }, m, w); break;
				case 6: out = p.setRealTimeClockAt(1767225600000L, m, w); break;
				case 7: out = p.inquire(m, w); break;
				default: out = p.readCalibrationDump(m, w); break;
				}
				assertTrue(out.getWrites().isEmpty());
				assertEquals(calls[i] + "() not sent; called in state Connecting", out.getEvents().get(0).message);
				assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
			}
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.setCrcMode(256, MONO, WALL);
			fail("a mode that is not a byte");
		} catch (IllegalArgumentException expected) {
			// refused as an argument
		}
	}

	/**
	 * Before the handshake (C ABI 26): no calibration dump, inquiry or status is held, nor whether a
	 * status was pushed; and the calibration dump's write is refused unsent, as any call from the
	 * wrong state is.
	 */
	@Test
	public void theBytesReadAndTheDumpWriteBeforeTheHandshake() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertNull(p.getCalibrationDump());
			assertNull(p.getInquiryResponse());
			assertNull(p.getInquiryChannelIds());
			assertNull(p.getStatusBytes());
			assertNull(p.getStatusPushed());
			p.connect(MONO, WALL);
			Output out = p.writeCalibrationDump(new byte[] { 0x02, 0x00, 0x01, 0x02 }, MONO + 10, WALL + 10);
			assertTrue(out.getWrites().isEmpty());
			assertEquals("write_calibration_dump() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
			assertNull(p.getCalibrationDump());
		}
	}

	/**
	 * The boards to offer for the SR number (C ABI 24): a Shimmer3R's five, the Shimmer3's twelve for
	 * any other hardware, with their names and labels.
	 */
	@Test
	public void theSrBoardsAreListedForEachHardware() {
		List<SrBoard> shimmer3r = SrBoard.listFor(10);
		assertEquals(5, shimmer3r.size());
		int[] ids = new int[5];
		for (int i = 0; i < 5; i++) {
			ids[i] = shimmer3r.get(i).id;
		}
		assertArrayEquals(new int[] { 31, 38, 47, 48, 49 }, ids);
		assertEquals("ECG/EMG/Resp", shimmer3r.get(2).name);
		assertEquals("ECG/EMG/Resp (SR47)", shimmer3r.get(2).label);
		List<SrBoard> shimmer3 = SrBoard.listFor(3);
		assertEquals(12, shimmer3.size());
		assertEquals("Bridge Amplifier+ (SR8)", shimmer3.get(0).label);
		assertEquals("High-g Accel (SR55)", shimmer3.get(11).label);
		assertEquals(shimmer3.size(), SrBoard.listFor(0).size());
	}

	/**
	 * Before the handshake the SR number's write is refused unsent, as any call from the wrong state
	 * is, and a value that is not a byte is refused as an argument, on the dock too (C ABI 24).
	 */
	@Test
	public void theSrNumberWriteBeforeTheHandshake() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(MONO, WALL);
			Output out = p.writeExpansionBoard(47, 8, 1, MONO + 10, WALL + 10);
			assertTrue(out.getWrites().isEmpty());
			assertEquals("write_expansion_board() not sent; called in state Connecting", out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.writeExpansionBoard(256, 8, 1, MONO, WALL);
			fail("an ID that is not a byte");
		} catch (IllegalArgumentException expected) {
			// refused as an argument
		}
		try (DockProtocol d = new DockProtocol()) {
			d.writeExpansionBoard(47, 8, 256, MONO, WALL);
			fail("a special revision that is not a byte");
		} catch (IllegalArgumentException expected) {
			// refused as an argument
		}
	}

	/**
	 * A dock configuration write sets the clock first unless turned off (C ABI 31): on by default,
	 * turned off and back on without sending anything; and for a null handle the C ABI's getter is -1
	 * and its setter refuses the argument, which the binding never reaches.
	 */
	@Test
	public void theDocksClockWithConfigurationIsOnByDefaultAndSendsNothing() {
		try (DockProtocol d = new DockProtocol()) {
			assertTrue(d.isClockWithConfiguration());
			d.setClockWithConfiguration(false);
			assertFalse(d.isClockWithConfiguration());
			d.setClockWithConfiguration(true);
			assertTrue(d.isClockWithConfiguration());
			assertEquals(LogAndStreamProtocol.State.DISCONNECTED, d.getState());
			assertEquals(Long.MAX_VALUE, d.nextDeadline());
		}
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		assertEquals(-1, lib.shimmer_host_core_logandstream_dock_clock_with_configuration(null));
		assertEquals(NativeLibrary.ERROR_ARGUMENT, lib.shimmer_host_core_logandstream_dock_set_clock_with_configuration(null, 0));
	}

	/**
	 * The RealTime channel (C ABI 32) is off by default, turned on and off without sending anything, and
	 * no stream is placed before one starts. For a null handle the C ABI's getter is -1, its setter
	 * refuses the argument and timeline_values is null with a count of 0, which the binding never
	 * reaches.
	 */
	@Test
	public void theSensorClockTimeIsOffByDefaultAndSendsNothing() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertFalse(p.isSensorClockTime());
			assertNull(p.getTimeline());
			p.setSensorClockTime(true);
			assertTrue(p.isSensorClockTime());
			p.setSensorClockTime(false);
			assertFalse(p.isSensorClockTime());
			p.setSensorClockTime(true);
			assertTrue(p.isSensorClockTime());
			assertNull(p.getTimeline());
			assertEquals(LogAndStreamProtocol.State.DISCONNECTED, p.getState());
			assertEquals(Long.MAX_VALUE, p.nextDeadline());
		}
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		assertEquals(-1, lib.shimmer_host_core_logandstream_sensor_clock_time(null));
		assertEquals(NativeLibrary.ERROR_ARGUMENT, lib.shimmer_host_core_logandstream_set_sensor_clock_time(null, 1));
		com.sun.jna.ptr.IntByReference count = new com.sun.jna.ptr.IntByReference(9);
		assertNull(lib.shimmer_host_core_logandstream_timeline_values(null, count));
		assertEquals(0, count.getValue());
	}

	/**
	 * A Timeline from the C ABI's six values (C ABI 37): each source by its code (0 none), the fields
	 * in order, and back; equal field by field, a NaN equal to a NaN.
	 */
	@Test
	public void aTimelineIsTheCAbisSixValues() {
		assertNull(Timeline.of(new double[] { 0, Double.NaN, Double.NaN, 0, Double.NaN, Double.NaN }));
		TimelineSource[] sources = { TimelineSource.HOST, TimelineSource.ESTIMATED, TimelineSource.EXACT };
		for (int code = 1; code <= 3; code++) {
			assertEquals(sources[code - 1], Timeline.of(new double[] { code, 0, 0, 0, 0, 0 }).source);
		}
		double[] exact = { 3, 1790960002500.25, 0, 2, 255000.5, -66214.5 };
		Timeline t = Timeline.of(exact);
		assertEquals(TimelineSource.EXACT, t.source);
		assertEquals(1790960002500.25, t.firstSampleMs, 0);
		assertEquals(0, t.uncertaintyMs, 0);
		assertEquals(2, t.recoveredWraps);
		assertEquals(255000.5, t.wrapMarginMs, 0);
		assertEquals(-66214.5, t.skewMs, 0);
		assertArrayEquals(exact, Timeline.values(t), 0);
		assertArrayEquals(new double[] { 0, Double.NaN, Double.NaN, 0, Double.NaN, Double.NaN }, Timeline.values(null),
				0);
		assertEquals("exact, first sample at 1.79096000250025E12 ms +/- 0.0 ms, 2 wraps added back, wrap margin "
				+ "255000.5 ms, device clock -66214.5 ms from the host's", t.toString());
		Timeline host = Timeline.of(new double[] { 1, 1790960003500.0, Double.NaN, 1, Double.NaN, Double.NaN });
		assertEquals(host, Timeline.of(new double[] { 1, 1790960003500.0, Double.NaN, 1, Double.NaN, Double.NaN }));
		assertEquals(host.hashCode(),
				Timeline.of(new double[] { 1, 1790960003500.0, Double.NaN, 1, Double.NaN, Double.NaN }).hashCode());
		assertFalse(host.equals(Timeline.of(new double[] { 1, 1790960003500.0, Double.NaN, 0, Double.NaN, Double.NaN })));
		assertEquals("host, first sample at 1.7909600035E12 ms, 1 wrap added back", host.toString());
	}

	/**
	 * Before the handshake nothing is known of the event channel or of audio recording, and each of C
	 * ABI 22's calls is refused unsent, as any call from the wrong state is.
	 */
	@Test
	public void theEventChannelAndAudioCallsBeforeTheHandshake() {
		String[] calls = { "probe_event_channel", "set_event_stream", "read_event_channel_status", "probe_audio",
				"read_audio_status" };
		for (int i = 0; i < calls.length; i++) {
			try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
				assertNull(p.getEventChannel());
				assertNull(p.getAudio());
				p.connect(MONO, WALL);
				long m = MONO + 10, w = WALL + 10;
				Output out;
				switch (i) {
				case 0: out = p.probeEventChannel(m, w); break;
				case 1: out = p.setEventStream(true, m, w); break;
				case 2: out = p.readEventChannelStatus(m, w); break;
				case 3: out = p.probeAudio(m, w); break;
				default: out = p.readAudioStatus(m, w); break;
				}
				assertTrue(out.getWrites().isEmpty());
				assertEquals(calls[i] + "() not sent; called in state Connecting", out.getEvents().get(0).message);
				assertEquals(LogAndStreamProtocol.State.CONNECTING, p.getState());
				assertNull(p.getEventChannel());
				assertNull(p.getAudio());
			}
		}
	}

	/** The events C ABI 22 added are the header's codes, and the binding needs the header's ABI version. */
	@Test
	public void theEventChannelAndAudioEventsAreTheHeaderCodes() throws Exception {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		assertTrue(header.contains("#define SHIMMER_HOST_CORE_ABI_VERSION " + NativeLibrary.ABI_VERSION));
		assertEquals(43, NativeLibrary.ABI_VERSION);
		String[] names = { "EVENT_STREAM_RESULT", "EVENT_RECORD", "EVENT_CHANNEL_STATUS", "AUDIO_SUPPORT", "AUDIO_STATUS" };
		int[] codes = { NativeLibrary.EVENT_EVENT_STREAM_RESULT, NativeLibrary.EVENT_EVENT_RECORD,
				NativeLibrary.EVENT_EVENT_CHANNEL_STATUS, NativeLibrary.EVENT_AUDIO_SUPPORT, NativeLibrary.EVENT_AUDIO_STATUS };
		for (int i = 0; i < names.length; i++) {
			assertTrue(names[i], header.contains("#define SHIMMER_EVENT_LOGANDSTREAM_" + names[i] + " " + codes[i] + " "));
			// And each is an event type of the binding, by the header's name.
			Event.Type.valueOf(names[i]);
		}
		assertTrue(header.contains("#define SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION (" + SdCompanionKind.NO_EXTENSION + ")"));
	}

	/**
	 * No calibration warnings (C ABI 30) before the handshake, for a connection or an SD data file
	 * before its header; and past the last one, the C ABI's key and message are null, which the
	 * binding's lists never reach.
	 */
	@Test
	public void noCalibrationWarningsBeforeTheHandshakeAndNoneOutOfRange() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertTrue(p.getCalibrationWarnings().isEmpty());
		}
		try (SdDataFile f = new SdDataFile()) {
			assertTrue(f.getCalibrationWarnings().isEmpty());
		}
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		com.sun.jna.Pointer p = lib.shimmer_host_core_logandstream_new();
		try {
			assertEquals(0, lib.shimmer_host_core_logandstream_calibration_warning_count(p));
			assertNull(lib.shimmer_host_core_logandstream_calibration_warning_key(p, 0));
			assertNull(lib.shimmer_host_core_logandstream_calibration_warning(p, 0));
		} finally {
			lib.shimmer_host_core_logandstream_free(p);
		}
		com.sun.jna.Pointer f = lib.shimmer_host_core_logandstream_sd_data_file_new();
		try {
			assertEquals(0, lib.shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f));
			assertNull(lib.shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, 0));
			assertNull(lib.shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, 0));
		} finally {
			lib.shimmer_host_core_logandstream_sd_data_file_free(f);
		}
	}

	/** The dock's requests are the header's codes, the three of C ABI 21 among them. */
	@Test
	public void theDockRequestsAreTheHeaderCodes() throws Exception {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		for (DockResult.Request r : DockResult.Request.values()) {
			assertTrue(r.name(), header.contains("#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_" + r.name() + " " + r.ordinal()));
		}
	}

	/** A dock connected to the device a dock trace records: its connect, then each reply it read. */
	private static DockProtocol docked(String trace) throws Exception {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		List<String> lines = Files.readAllLines(new File(dir, trace + ".trace").toPath(), StandardCharsets.UTF_8);
		DockProtocol d = new DockProtocol();
		for (String line : lines) {
			String[] call = line.split("\t", -1);
			if (call[0].equals("call") && call[1].equals("connect")) {
				d.connect(1000, 1790960000000L);
			} else if (call[0].equals("call") && call[1].equals("receive")) {
				d.receive(TraceReplayTest.unhex(call[4]), 1000, 1790960000000L);
			}
		}
		assertEquals(LogAndStreamProtocol.State.READY, d.getState());
		return d;
	}

	/**
	 * The docked device's calibrations, their warnings and the bytes its firmware rewrites (C ABI 36),
	 * as a connection gives them: none before the configuration is read; then the configuration's blocks
	 * over the defaults, since the dock reads no calibration dump.
	 */
	@Test
	public void theDockedDevicesCalibrationsWarningsAndRewrittenBytes() throws Exception {
		try (DockProtocol d = new DockProtocol()) {
			assertTrue(d.getCalibrations().isEmpty());
			assertTrue(d.getCalibrationWarnings().isEmpty());
			assertTrue(d.getConfigRewrittenRanges().isEmpty());
		}
		try (DockProtocol d = docked("dock_calibrations_shimmer3r")) {
			List<Calibration> calibrations = d.getCalibrations();
			assertFalse(calibrations.isEmpty());
			boolean gyro = false;
			for (Calibration c : calibrations) {
				gyro |= c.sensor.equals("gyro") && c.rangeLabel.equals("+/- 250dps");
			}
			assertTrue(gyro);
			assertTrue(d.getCalibrationWarnings().isEmpty());
			List<RewrittenRange> ranges = d.getConfigRewrittenRanges();
			assertEquals(2, ranges.size());
			assertEquals(224, ranges.get(0).start);
			assertEquals(6, ranges.get(0).length);
			assertEquals(0xFF, ranges.get(0).mask);
			assertEquals(230, ranges.get(1).start);
			assertEquals(1, ranges.get(1).length);
			assertEquals(0x01, ranges.get(1).mask);
		}
		// The recorded Shimmer3's configuration holds the pre-2025 low-noise accel default.
		try (DockProtocol d = docked("dock_calibration_warning_stale_ln_accel_default")) {
			List<CalibrationWarning> warnings = d.getCalibrationWarnings();
			assertEquals(1, warnings.size());
			assertEquals("stale_ln_accel_default", warnings.get(0).key);
		}
	}
}
