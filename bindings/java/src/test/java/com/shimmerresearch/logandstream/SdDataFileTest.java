package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.util.List;

import org.junit.Test;

/**
 * {@link SdDataFile} as a host uses it: a whole recording read from a stream, and a file it does
 * not read. The values themselves are the core's, checked against Consensys by its own tests and
 * replayed here by {@link TraceReplayTest}.
 */
public class SdDataFileTest {

	private static File recording(String name) {
		return new File(System.getProperty("shimmer.sd", "../../tests/data/sd"), name + ".bin");
	}

	@Test
	public void aWholeRecordingIsReadFromAStream() throws IOException {
		long samples = 0;
		double first = Double.NaN;
		try (SdDataFile f = new SdDataFile();
				InputStream in = new FileInputStream(recording("shimmer3r_imu_gsr_bmp390_13min"))) {
			byte[] buffer = new byte[64 * 1024];
			int ticks = -1;
			for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
				for (Event e : f.receive(buffer, n)) {
					if (e.type == Event.Type.INITIALISED) {
						assertTrue(e.message, e.message.startsWith("Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.018"));
						ticks = f.channelIndex("Timestamp", Channel.Format.RAW);
					} else if (e.type == Event.Type.SAMPLE) {
						if (samples == 0) {
							first = e.values[ticks];
						}
						samples++;
					}
				}
			}
			assertTrue(f.finish().isEmpty());
			assertEquals(38954, samples);
			assertEquals(38954, f.getRecords());
			assertEquals(0, f.getDroppedRecords());
			assertEquals(51.2, f.getSamplingRate(), 0);
			assertEquals(42, f.getChannels().size());
			// The first record on its own counter time (DEV-1095): the header's 427338065899 ticks,
			// and its 1414-tick lead.
			assertEquals(427338065899.0 + 1414, first, 0);
		}
	}

	@Test
	public void aFileLoggedWithSdSyncThrowsAndPointsToConsensys() throws IOException {
		byte[] bytes = Files.readAllBytes(recording("shimmer3_gsr_ppg").toPath());
		bytes[16] |= 0x04; // SDH_TIME_SYNC
		try (SdDataFile f = new SdDataFile()) {
			try {
				f.receive(bytes);
				fail("a file logged with SD sync was read");
			} catch (SdDataFileException e) {
				assertTrue(e.getMessage(), e.getMessage().contains("SD sync"));
				assertTrue(e.getMessage(), e.getMessage().contains("import it with Consensys"));
				assertTrue(e.getEventsBefore().isEmpty());
			}
			List<Event> after = f.receive(bytes);
			assertTrue("nothing more is read after the error", after.isEmpty());
			assertTrue(f.getChannels().isEmpty());
		}
	}
}
