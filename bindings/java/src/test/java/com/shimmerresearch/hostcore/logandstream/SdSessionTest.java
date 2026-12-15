package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.TraceReplayTest;

/**
 * {@link SdSession} as a host uses it: a session's files chosen from its folder's names, then read
 * one after another, a file refused among them. The files are the SD session traces'; the values
 * themselves are the core's, replayed here by {@link TraceReplayTest}.
 */
public class SdSessionTest {

	/** Each file of an SD session trace, by name, its bytes joined. */
	private static List<Object[]> files(String trace) throws IOException {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		List<Object[]> files = new ArrayList<Object[]>();
		for (String line : Files.readAllLines(new File(dir, trace + ".trace").toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (call[0].equals("call") && call[1].equals("startfile")) {
				files.add(new Object[] { call[2], new byte[0] });
			} else if (call[0].equals("call") && call[1].equals("receive")) {
				Object[] last = files.get(files.size() - 1);
				byte[] more = TraceReplayTest.unhex(call[2]);
				byte[] bytes = Arrays.copyOf((byte[]) last[1], ((byte[]) last[1]).length + more.length);
				System.arraycopy(more, 0, bytes, bytes.length - more.length, more.length);
				last[1] = bytes;
			}
		}
		return files;
	}

	/**
	 * The session gives the SD header's bytes 225 and 226 (C ABI 22) of its last file whose header
	 * was accepted, as {@link SdDataFile} gives a file's: null before one, and byte 226 only from a
	 * Shimmer3R.
	 */
	@Test
	public void theHeadersButtonLogModeAndAudioModeAreTheSessions() throws IOException {
		File dir = new File(System.getProperty("shimmer.sd", "../../tests/data/sd"));
		for (String name : new String[] { "shimmer3r_bmp390_gsr", "shimmer3_gsr_ppg" }) {
			byte[] bytes = Files.readAllBytes(new File(dir, name + ".bin").toPath());
			try (SdSession s = new SdSession()) {
				assertNull(s.getButtonLogMode());
				assertNull(s.getAudioMode());
				s.startFile("000");
				s.receive(bytes);
				assertEquals(name, Integer.valueOf(bytes[225] & 0xFF), s.getButtonLogMode());
				assertEquals(name, name.startsWith("shimmer3r") ? Integer.valueOf(bytes[226] & 0xFF) : null,
						s.getAudioMode());
			}
		}
	}

	@Test
	public void theFilesAreChosenByNumberAndANameWithADotIsLeftOut() {
		assertEquals(Arrays.asList("999", "1000"), SdSession.chooseFiles(Arrays.asList("1000", "Calib.ini", "999")));
	}

	@Test
	public void aNameThatIsNotANumberANumberGivenTwiceOrNoneAreRefusedSayingWhy() {
		for (List<String> names : Arrays.asList(Arrays.asList("000", "notes"), Arrays.asList("1", "001"),
				Collections.<String>emptyList())) {
			try {
				SdSession.chooseFiles(names);
				fail("chose " + names);
			} catch (IllegalArgumentException expected) {
				assertTrue(expected.getMessage(), expected.getMessage().contains("file"));
			}
		}
	}

	@Test
	public void aSessionIsReadAsOneRecording() throws IOException {
		int samples = 0;
		int initialised = 0;
		try (SdSession s = new SdSession()) {
			for (Object[] f : files("sd_session_read_in_order")) {
				s.startFile((String) f[0]);
				for (Event e : s.receive((byte[]) f[1])) {
					initialised += e.type == Event.Type.INITIALISED ? 1 : 0;
					samples += e.type == Event.Type.SAMPLE ? 1 : 0;
				}
			}
			assertTrue(s.finish().isEmpty());
			assertEquals(1, initialised);
			assertEquals(9, samples);
			assertEquals(9, s.getRecords());
			assertEquals(51.2, s.getSamplingRate(), 0);
			assertTrue(s.channelIndex("Timestamp", Channel.Format.RAW) >= 0);
		}
	}

	@Test
	public void aFileRefusedIsAnErrorReturnedAndTheSessionGoesOn() throws IOException {
		List<String> errors = new ArrayList<String>();
		int samples = 0;
		try (SdSession s = new SdSession()) {
			for (Object[] f : files("sd_session_a_file_refused")) {
				List<Event> events = new ArrayList<Event>(s.startFile((String) f[0]));
				events.addAll(s.receive((byte[]) f[1]));
				for (Event e : events) {
					if (e.type == Event.Type.ERROR) {
						errors.add(e.message);
					}
					samples += e.type == Event.Type.SAMPLE ? 1 : 0;
				}
			}
			s.finish();
		}
		assertEquals(Arrays.asList("file 001 refused: its trial ID (2) is not the first file's (1)"), errors);
		assertEquals(4, samples);
	}

	@Test
	public void aClosedSessionRefusesCalls() {
		SdSession s = new SdSession();
		s.close();
		s.close();
		try {
			s.finish();
			fail("a closed session was used");
		} catch (IllegalStateException expected) {
			assertTrue(expected.getMessage().contains("closed"));
		}
	}
}
