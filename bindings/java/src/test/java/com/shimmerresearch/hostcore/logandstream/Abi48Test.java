package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * C ABI 48: the docked calibration. The flags and the image in RAM read over the dock, and the flag
 * cleared, on a dock the recorded Shimmer3R's handshake connects (the Shimmer3's for the image), each
 * frame the one the firmware's dock protocol documents; and firmware without the property, which
 * answers BAD_CMD.
 */
public class Abi48Test {

	private static final long MONO = 1000;
	private static final long WALL = 1790960000000L;

	/** One of the dock's calls, made on {@code d}. */
	private interface DockCall {
		Output make(DockProtocol d, long mono, long wall);
	}

	/**
	 * Replays the trace's calls into {@code d}, up to its first {@code until} call: the events they
	 * gave.
	 */
	private static List<Event> replay(DockProtocol d, String trace, String until) throws IOException {
		List<Event> events = new ArrayList<Event>();
		for (String line : Files.readAllLines(TraceReplayTest.trace(trace).toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (!call[0].equals("call")) {
				continue;
			}
			if (call[1].equals(until)) {
				break;
			}
			long mono = Long.parseLong(call[2]);
			long wall = Long.parseLong(call[3]);
			Output out;
			switch (call[1]) {
			case "connect":
				out = d.connect(mono, wall);
				break;
			case "receive":
				out = d.receive(TraceReplayTest.unhex(call[4]), mono, wall);
				break;
			case "readcalibrationflags":
				out = d.readCalibrationFlags(mono, wall);
				break;
			case "readcalibrationdump":
				out = d.readCalibrationDump(mono, wall);
				break;
			case "clearcalibrationflag":
				out = d.clearCalibrationFlag(mono, wall);
				break;
			default:
				throw new AssertionError(trace + ": no call " + call[1] + " expected");
			}
			events.addAll(out.getEvents());
		}
		return events;
	}

	/** A dock through the recorded Shimmer3R's handshake, READY. */
	private static DockProtocol docked() throws IOException {
		DockProtocol d = new DockProtocol();
		replay(d, "dock_calibration_dump_shimmer3r", "readcalibrationflags");
		assertEquals(State.READY, d.getState());
		return d;
	}

	/** The number the header defines {@code name} as. */
	private static int defined(String header, String name) {
		Matcher m = Pattern.compile("(?m)^#define " + name + " (\\d+)").matcher(header);
		assertTrue(name, m.find());
		return Integer.parseInt(m.group(1));
	}

	private static byte[] frame(String hex) {
		return TraceReplayTest.unhex(hex.replace(" ", ""));
	}

	/** {@code out}'s one write. */
	private static byte[] onlyWrite(Output out) {
		assertEquals(1, out.getWrites().size());
		return out.getWrites().get(0);
	}

	@Test
	public void theBindingIsAtAbi48AndItsCodesAreTheHeaders() throws IOException {
		assertEquals(48, NativeLibrary.ABI_VERSION);
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()), StandardCharsets.UTF_8);
		assertEquals(48, defined(header, "SHIMMER_HOST_CORE_ABI_VERSION"));
		assertEquals(NativeLibrary.EVENT_CALIBRATION_DUMP, defined(header, "SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP"));
		assertEquals(Event.Type.CALIBRATION_DUMP, Event.Type.valueOf("CALIBRATION_DUMP"));
		assertEquals(1, DockProtocol.CALIBRATION_RAM_NEWER);
		assertEquals(DockProtocol.CALIBRATION_RAM_NEWER, defined(header, "SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER"));
		assertEquals(1024, DockProtocol.CALIBRATION_RAM_SIZE);
		assertEquals(DockProtocol.CALIBRATION_RAM_SIZE, defined(header, "SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE"));
		for (DockResult.Request r : DockResult.Request.values()) {
			assertEquals(r.name(), r.ordinal(), defined(header, "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_" + r.name()));
		}
		assertEquals(11, DockResult.Request.READ_CALIBRATION_FLAGS.ordinal());
		assertEquals(12, DockResult.Request.READ_CALIBRATION_DUMP.ordinal());
		assertEquals(13, DockResult.Request.CLEAR_CALIBRATION_FLAG.ordinal());
		for (DockResult.Outcome o : DockResult.Outcome.values()) {
			assertEquals(o.name(), o.ordinal(), defined(header, "SHIMMER_LOGANDSTREAM_DOCK_" + o.name()));
		}
		assertEquals(8, DockResult.Outcome.CHANGED_DURING_READ.ordinal());
	}

	/**
	 * Before the handshake each of the three calls is taken as {@link DockProtocol#enterBootloader}
	 * is: nothing sent, and the protocol failed, saying which call; on a closed dock each throws.
	 */
	@Test
	public void theCallsBeforeTheHandshakeAndOnAClosedDockAreTakenAsEnterBootloaderIs() {
		String[] names = { "read_calibration_flags", "read_calibration_dump", "clear_calibration_flag" };
		DockCall[] calls = { DockProtocol::readCalibrationFlags, DockProtocol::readCalibrationDump,
				DockProtocol::clearCalibrationFlag };
		List<Event.Type> bootloaderTypes = new ArrayList<Event.Type>();
		State bootloaderState = null;
		try (DockProtocol d = new DockProtocol()) {
			Output out = d.enterBootloader(5, MONO, WALL);
			assertTrue(out.getWrites().isEmpty());
			for (Event e : out.getEvents()) {
				bootloaderTypes.add(e.type);
			}
			bootloaderState = d.getState();
		}
		assertTrue(bootloaderTypes.contains(Event.Type.ERROR));
		for (int i = 0; i < calls.length; i++) {
			try (DockProtocol d = new DockProtocol()) {
				Output out = calls[i].make(d, MONO, WALL);
				assertTrue(names[i], out.getWrites().isEmpty());
				List<Event.Type> types = new ArrayList<Event.Type>();
				for (Event e : out.getEvents()) {
					types.add(e.type);
					if (e.type == Event.Type.ERROR) {
						assertTrue(e.message, e.message.contains(names[i] + "()"));
					}
				}
				assertEquals(names[i], bootloaderTypes, types);
				assertEquals(names[i], bootloaderState, d.getState());
			}
			DockProtocol closed = new DockProtocol();
			closed.close();
			try {
				calls[i].make(closed, MONO, WALL);
				fail(names[i] + " on a closed dock");
			} catch (IllegalStateException expected) {
				assertEquals("this DockProtocol is closed", expected.getMessage());
			}
		}
	}

	/**
	 * The flags read writes READ CALIB_DUMP with length 0; a reply gives a CALIBRATION_DUMP with the
	 * flags, the count and no image, then its result.
	 */
	@Test
	public void theFlagsAreReadAsTheDockProtocolDocumentsThem() throws IOException {
		try (DockProtocol d = docked()) {
			Output out = d.readCalibrationFlags(MONO, WALL);
			assertArrayEquals(frame("24 03 05 01 0D 00 00 00 57 42"), onlyWrite(out));
			assertTrue(out.getEvents().isEmpty());

			// The flag clear, count 7.
			out = d.receive(frame("24 02 04 01 0D 00 07 01 26"), MONO, WALL);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(2, out.getEvents().size());
			Event dumpEvent = out.getEvents().get(0);
			assertEquals(Event.Type.CALIBRATION_DUMP, dumpEvent.type);
			assertNotNull("bytes, none of them", dumpEvent.packet);
			DockCalibrationDump dump = DockCalibrationDump.of(dumpEvent);
			assertEquals(0, dump.flags);
			assertEquals(7, dump.count);
			assertEquals(0, dump.image.length);
			assertFalse(dump.ramNewer);
			assertArrayEquals(new double[] { 0, 7 }, dump.values(), 0);
			assertNull(DockResult.of(dumpEvent));
			Event resultEvent = out.getEvents().get(1);
			assertNull(DockCalibrationDump.of(resultEvent));
			DockResult result = DockResult.of(resultEvent);
			assertEquals(DockResult.Request.READ_CALIBRATION_FLAGS, result.request);
			assertEquals(DockResult.Outcome.COMPLETE, result.outcome);
			assertTrue(result.message, result.message.contains("the flag is clear"));

			// The flag set, count 9.
			out = d.readCalibrationFlags(MONO, WALL);
			assertArrayEquals(frame("24 03 05 01 0D 00 00 00 57 42"), onlyWrite(out));
			out = d.receive(frame("24 02 04 01 0D 01 09 3E 32"), MONO, WALL);
			dump = DockCalibrationDump.of(out.getEvents().get(0));
			assertEquals(DockProtocol.CALIBRATION_RAM_NEWER, dump.flags);
			assertEquals(9, dump.count);
			assertEquals(0, dump.image.length);
			assertTrue(dump.ramNewer);
			result = DockResult.of(out.getEvents().get(1));
			assertEquals(DockResult.Request.READ_CALIBRATION_FLAGS, result.request);
			assertEquals(DockResult.Outcome.COMPLETE, result.outcome);
			assertTrue(result.message, result.message.contains("the flag is set"));
			assertEquals(State.READY, d.getState());
		}
	}

	/** The flag cleared: WRITE CALIB_DUMP 0, complete on the ACK. */
	@Test
	public void theFlagIsClearedAsTheDockProtocolDocumentsIt() throws IOException {
		try (DockProtocol d = docked()) {
			Output out = d.clearCalibrationFlag(MONO, WALL);
			assertArrayEquals(frame("24 01 03 01 0D 00 F2 CD"), onlyWrite(out));
			assertTrue(out.getEvents().isEmpty());
			out = d.receive(frame("24 FF D9 B2"), MONO, WALL);
			assertEquals(1, out.getEvents().size());
			DockResult result = DockResult.of(out.getEvents().get(0));
			assertEquals(DockResult.Request.CLEAR_CALIBRATION_FLAG, result.request);
			assertEquals(DockResult.Outcome.COMPLETE, result.outcome);
			assertEquals(State.READY, d.getState());
		}
	}

	/**
	 * The image in RAM read whole, on the recorded Shimmer3: one CALIBRATION_DUMP with the image, its
	 * two length bytes and as many as they say, a calibration dump the codecs read; then its result.
	 */
	@Test
	public void theImageIsReadWholeAsACalibrationDump() throws IOException {
		try (DockProtocol d = new DockProtocol()) {
			List<Event> events = replay(d, "dock_calibration_dump_shimmer3", "clearcalibrationflag");
			List<DockCalibrationDump> dumps = new ArrayList<DockCalibrationDump>();
			List<DockResult> results = new ArrayList<DockResult>();
			for (Event e : events) {
				if (DockCalibrationDump.of(e) != null) {
					dumps.add(DockCalibrationDump.of(e));
				}
				if (DockResult.of(e) != null) {
					results.add(DockResult.of(e));
				}
			}
			// The flags read's, then the image's.
			assertEquals(2, dumps.size());
			assertEquals(0, dumps.get(0).image.length);
			DockCalibrationDump image = dumps.get(1);
			assertFalse(image.ramNewer);
			assertEquals(7, image.count);
			int stated = (image.image[0] & 0xFF) | (image.image[1] & 0xFF) << 8;
			assertEquals(538, image.image.length);
			assertEquals(image.image.length, 2 + stated);
			assertTrue(image.image.length <= DockProtocol.CALIBRATION_RAM_SIZE);
			CalibrationCodecs.Dump parsed = CalibrationCodecs.parseDump(image.image);
			assertEquals(stated, parsed.statedLength);
			assertEquals(3, parsed.version.hardwareVersion);
			assertFalse(parsed.records.isEmpty());
			assertEquals(2, results.size());
			assertEquals(DockResult.Request.READ_CALIBRATION_DUMP, results.get(1).request);
			assertEquals(DockResult.Outcome.COMPLETE, results.get(1).outcome);
			assertEquals(State.READY, d.getState());
		}
	}

	/**
	 * Firmware without the property answers BAD_CMD: the result is BAD_COMMAND, saying it is not
	 * supported, no CALIBRATION_DUMP comes, and the dock stays READY.
	 */
	@Test
	public void firmwareWithoutThePropertyAnswersBadCommandAndTheDockStaysReady() throws IOException {
		try (DockProtocol d = docked()) {
			Output out = d.readCalibrationFlags(MONO, WALL);
			assertArrayEquals(frame("24 03 05 01 0D 00 00 00 57 42"), onlyWrite(out));
			out = d.receive(frame("24 FC BA 82"), MONO, WALL);
			assertEquals(1, out.getEvents().size());
			DockResult result = DockResult.of(out.getEvents().get(0));
			assertEquals(DockResult.Request.READ_CALIBRATION_FLAGS, result.request);
			assertEquals(DockResult.Outcome.BAD_COMMAND, result.outcome);
			assertTrue(result.message, result.message.contains("not supported"));
			assertEquals(State.READY, d.getState());
		}
	}
}
