package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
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

import com.shimmerresearch.hostcore.logandstream.EventRecord;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.SdCompanionKind;

/**
 * The files written beside a data file (C ABI 22) as a host uses them: where each kind is on the
 * card ({@link SdCompanionKind} and the protocol's two paths), and what {@link FileRecords} gives
 * for a file that reads and one that does not. The records themselves are the core's, replayed by
 * {@link TraceReplayTest}.
 */
public class FileRecordsTest {

	/** The bytes of each {@code audiowav} call of the WAV headers' trace, in order. */
	private static List<byte[]> wavHeaders() throws IOException {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		List<byte[]> headers = new ArrayList<byte[]>();
		for (String line : Files.readAllLines(new File(dir, "logandstream/file_records_audio_wav_headers.trace").toPath(),
				StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (call[0].equals("call") && call[1].equals("audiowav")) {
				headers.add(TraceReplayTest.unhex(call[3]));
			}
		}
		return headers;
	}

	@Test
	public void theKindsAreTheEventFileAndTheTwoAudioFiles() {
		List<SdCompanionKind> kinds = SdCompanionKind.all();
		assertEquals(2, kinds.size());
		assertEquals(0, kinds.get(0).index);
		assertEquals("events", kinds.get(0).name);
		assertEquals(Collections.emptyList(), kinds.get(0).extensions);
		assertEquals(1, kinds.get(1).index);
		assertEquals("audio", kinds.get(1).name);
		assertEquals(Arrays.asList(".WAV", ".AFP"), kinds.get(1).extensions);
		assertEquals(-1, SdCompanionKind.NO_EXTENSION);
	}

	@Test
	public void aDataPathsCompanionsAndTheWayBack() {
		int none = SdCompanionKind.NO_EXTENSION;
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals("events/T_1/S-000/001", p.sdCompanionPath("data/T_1/S-000/001", 0, none));
			assertEquals("audio/T_1/S-000/001.WAV", p.sdCompanionPath("data/T_1/S-000/001", 1, 0));
			assertEquals("audio/T_1/S-000/001.AFP", p.sdCompanionPath("data/T_1/S-000/001", 1, 1));
			assertEquals("a folder's folder", "audio/T_1/S-000", p.sdCompanionPath("data/T_1/S-000", 1, none));
			// An extension the kind has not, a kind there is not, a path outside data/, no path.
			assertNull(p.sdCompanionPath("data/T_1/S-000/001", 0, 0));
			assertNull(p.sdCompanionPath("data/T_1/S-000/001", 1, 2));
			assertNull(p.sdCompanionPath("data/T_1/S-000/001", 1, -2));
			assertNull(p.sdCompanionPath("data/T_1/S-000/001", 2, none));
			assertNull(p.sdCompanionPath("events/T_1/S-000/001", 0, none));
			assertNull(p.sdCompanionPath(null, 0, none));

			assertEquals("data/T_1/S-000/001", p.sdDataPathForCompanion("events/T_1/S-000/001"));
			assertEquals("data/T_1/S-000/001", p.sdDataPathForCompanion("audio/T_1/S-000/001.AFP"));
			assertEquals("data/T_1/S-000/001", p.sdDataPathForCompanion("audio/T_1/S-000/001.WAV"));
			assertNull(p.sdDataPathForCompanion("data/T_1/S-000/001"));
			assertNull(p.sdDataPathForCompanion("audiox/T_1"));
			assertNull(p.sdDataPathForCompanion(null));

			// Every kind's every file, there and back.
			for (SdCompanionKind kind : SdCompanionKind.all()) {
				assertEquals(kind.name + "/T_1/S-000/001", p.sdCompanionPath("data/T_1/S-000/001", kind.index, none));
				for (int e = 0; e < kind.extensions.size(); e++) {
					String companion = p.sdCompanionPath("data/T_1/S-000/001", kind.index, e);
					assertEquals(kind.name + "/T_1/S-000/001" + kind.extensions.get(e), companion);
					assertEquals("data/T_1/S-000/001", p.sdDataPathForCompanion(companion));
				}
			}
		}
	}

	@Test
	public void aFileThatDoesNotReadHasNoRecordsAndSaysWhy() {
		FileRecords none = FileRecords.parseEventFile(new byte[0]);
		assertEquals("too short to be an event file", none.getRefusal());
		assertTrue(none.getRecords().isEmpty());
		assertEquals("an audio WAV's header is 512 bytes; got 4", FileRecords.parseAudioWavHeader(new byte[4]).getRefusal());
		assertEquals("too short to be a fingerprint file",
				FileRecords.parseAudioFingerprintFile(new byte[4]).getRefusal());
		try {
			FileRecords.parseAudioWavHeader(new byte[512], -1);
			fail("a negative file length");
		} catch (IllegalArgumentException expected) {
			assertTrue(expected.getMessage(), expected.getMessage().contains("negative"));
		}
	}

	/** A header and one record: record 0 and record 1, each field by its key. */
	@Test
	public void anEventFilesHeaderAndRecordsAreReadByKey() {
		byte[] file = new byte[64 + 16];
		System.arraycopy(new byte[] { 'S', 'E', 'V', 'T', 1, 0x40, 0x10, 0x0A }, 0, file, 0, 8);
		file[64] = EventRecord.HEARTBEAT;
		file[65] = (byte) EventRecord.FLAG_FINAL;
		file[76] = (byte) EventRecord.CHANNEL_NONE;
		FileRecords read = FileRecords.parseEventFile(file);
		assertNull(read.getRefusal());
		assertEquals(2, read.getRecords().size());

		FieldRecord header = read.getRecords().get(0);
		assertEquals(1, header.number("version"), 0);
		assertEquals(64, header.number("header_length"), 0);
		assertEquals(16, header.number("record_length"), 0);
		assertEquals(10, header.number("hardware_version"), 0);
		assertEquals(0, header.number("trailing_bytes"), 0);
		assertEquals("it ends with a final record", 1, header.number("complete"), 0);

		FieldRecord record = read.getRecords().get(1);
		assertEquals(Arrays.asList("kind", "flags", "seq", "ticks", "channel", "state", "dropped", "describe"),
				record.keys());
		assertEquals(EventRecord.HEARTBEAT, record.number("kind"), 0);
		assertEquals(EventRecord.FLAG_FINAL, record.number("flags"), 0);
		assertEquals(EventRecord.CHANNEL_NONE, record.number("channel"), 0);
		assertTrue(record.isText("describe"));
		assertEquals("End of file", record.text("describe"));
	}

	/**
	 * A WAV cut short has its sample count from the whole file's length; read from its header alone,
	 * with no length, it has none.
	 */
	@Test
	public void aWavCutShortHasItsSampleCountFromTheFilesLength() throws IOException {
		List<byte[]> headers = wavHeaders();
		FieldRecord closed = FileRecords.parseAudioWavHeader(headers.get(0)).getRecords().get(0);
		assertEquals(1, closed.number("closed"), 0);
		assertEquals(closed.number("samples_in_header"), closed.number("samples"), 0);
		assertTrue(closed.isText("mac"));

		byte[] cutShort = headers.get(1);
		assertEquals(512, cutShort.length);
		FileRecords alone = FileRecords.parseAudioWavHeader(cutShort);
		assertNull(alone.getRefusal());
		assertEquals(1, alone.getRecords().size());
		assertEquals(0, alone.getRecords().get(0).number("closed"), 0);
		assertFalse("not known", alone.getRecords().get(0).has("samples"));
		assertEquals(alone.getRecords().toString(), FileRecords.parseAudioWavHeader(cutShort, 0).getRecords().toString());

		// 1000 samples and a byte over, after the 512-byte header.
		FieldRecord withLength = FileRecords.parseAudioWavHeader(cutShort, 512 + 2 * 1000 + 1).getRecords()
				.get(0);
		assertEquals(1000, withLength.number("samples"), 0);
	}
}
