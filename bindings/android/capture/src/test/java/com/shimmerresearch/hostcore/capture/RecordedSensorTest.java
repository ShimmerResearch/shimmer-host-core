package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.zip.CRC32;

import org.junit.After;
import org.junit.Before;
import org.junit.Test;

/**
 * The recorded sensor answering from the conformance traces bindings/CAPTURE.md names: what it sends
 * back for each write, in turn, and its update channel. It is the library's (C ABI 25), so this runs
 * on the JVM only when given a desktop build of it ({@code -PnativeDir=<folder>}); otherwise it is
 * skipped.
 */
public class RecordedSensorTest {

	private static final File TRACES = new File(System.getProperty("shimmer.traces"));

	private final LinkedBlockingQueue<String> mReplies = new LinkedBlockingQueue<String>();
	private final LinkedBlockingQueue<String> mLost = new LinkedBlockingQueue<String>();
	private RecordedSensor mSensor;

	@Before
	public void needsTheLibrary() {
		assumeTrue("needs -PnativeDir", System.getProperty("shimmer.nativeDir") != null);
	}

	private RecordedSensor sensor() throws IOException {
		List<String> traces = new ArrayList<String>();
		for (String name : RecordedSensor.CAPTURE_TRACES) {
			traces.add(new String(CsvFiles.readAll(new File(TRACES, name + ".trace")), StandardCharsets.UTF_8));
		}
		mSensor = new RecordedSensor(traces);
		mSensor.attach(bytes -> mReplies.add(RecordedSensor.hex(bytes)), mLost::add);
		return mSensor;
	}

	/**
	 * Turns the link's 1-byte checksum on, as the handshake does. The recordings were made with it on;
	 * a new link starts with none, and the device frames every reply for the link's mode, so the
	 * replies below are the recorded bytes only once it is on.
	 */
	private void checksumOn(RecordedSensor s) throws Exception {
		s.write(RecordedSensor.unhex("8b01"));
		assertEquals("fff4", reply());
	}

	@After
	public void close() {
		if (mSensor != null) {
			mSensor.close();
		}
	}

	private String reply() throws InterruptedException {
		String r = mReplies.poll(2, TimeUnit.SECONDS);
		assertTrue("a reply", r != null);
		return r;
	}

	@Test
	public void theHandshakeIsAnsweredAsTheShimmer3RAnsweredIt() throws Exception {
		RecordedSensor s = sensor();
		s.write(RecordedSensor.unhex("3f"));
		assertEquals("ff250a", reply());
		s.write(RecordedSensor.unhex("2e"));
		// The firmware version as the event markers and audio view's trace has it: v1.01.026.
		assertEquals("ff2f03000100011a", reply());
	}

	/**
	 * The card's files written beside a data file: sd_card_companions right after sd_card_browsed, its
	 * session's folder under events/ listed (two event files) and under audio/ refused as not found.
	 */
	@Test
	public void theFilesWrittenBesideTheCardsDataFilesAreAnsweredAfterTheBrowsedCard() throws Exception {
		int browsed = RecordedSensor.CAPTURE_TRACES.indexOf("sd_card_browsed");
		assertTrue(browsed >= 0);
		assertEquals("sd_card_companions", RecordedSensor.CAPTURE_TRACES.get(browsed + 1));
		RecordedSensor s = sensor();
		checksumOn(s);
		s.write(RecordedSensor.unhex("cc0000102f6576656e74732f44656661756c74547269616c5f313739303932373030302f5368696d6d65725f324633312d303030"));
		assertEquals("ffc10000001a0002000050010000425d0f40033030300050010000425d0f40033030313e", reply());
		s.write(RecordedSensor.unhex("cc0000102e617564696f2f44656661756c74547269616c5f313739303932373030302f5368696d6d65725f324633312d303030"));
		assertEquals("FR_NO_PATH (5)", "ffc105000000000000ae", reply());
	}

	@Test
	public void theEventMarkersArriveAtThePaceRecordedOnceTurnedOn() throws Exception {
		RecordedSensor s = sensor();
		checksumOn(s);
		// The probe: the stream off, acknowledged.
		s.write(RecordedSensor.unhex("b70300"));
		assertEquals("fff4", reply());
		// On: the ACK with the inputs' state, then the press about 1.5 s later and its release 250 ms after that.
		long sent = System.nanoTime();
		s.write(RecordedSensor.unhex("b70301"));
		assertEquals("fff48abb1002000000e5c0c1f05f350000ff00000097ec", reply());
		assertEquals("8abb1001000100567ec2f05f35000000010000b285", reply());
		long pressMs = (System.nanoTime() - sent) / 1000000;
		assertEquals("8abb1001000200569ec2f05f350000000000006209", reply());
		long releaseMs = (System.nanoTime() - sent) / 1000000;
		assertTrue("the press after " + pressMs + " ms", pressMs >= 1400);
		assertTrue("the release after " + releaseMs + " ms", releaseMs >= 1700);
		// Both statuses, then off.
		s.write(RecordedSensor.unhex("b9"));
		assertEquals("ffba030900030000000000a0", reply());
		s.write(RecordedSensor.unhex("bc"));
		assertTrue(reply().startsWith("ffbd01"));
		s.write(RecordedSensor.unhex("b70300"));
		assertEquals("fff4", reply());
	}

	@Test
	public void aWriteRecordedMoreThanOnceIsAnsweredInTurnThenTheLastAgain() throws Exception {
		RecordedSensor s = sensor();
		checksumOn(s);
		List<String> answers = new ArrayList<String>();
		for (int i = 0; i < 4; i++) {
			s.write(RecordedSensor.unhex("69509007"));
			answers.add(reply());
		}
		// names_view reads the record three times: the stock names, the Acme names, the stock names.
		assertTrue(answers.get(0), answers.get(0).contains("5368696d6d6572335200")); // "Shimmer3R"
		assertTrue(answers.get(1), answers.get(1).contains("41636d65")); // "Acme"
		assertEquals(answers.get(0), answers.get(2));
		assertEquals(answers.get(2), answers.get(3));
	}

	@Test
	public void aWriteTheDeviceKeepsIsAcknowledgedAndAnUnknownOneGoesUnanswered() throws Exception {
		RecordedSensor s = sensor();
		checksumOn(s);
		// SET_RWC, with a time no recording has: the device sets its clock and acknowledges it.
		s.write(RecordedSensor.unhex("8f0102030405060708"));
		assertEquals("fff4", reply());
		s.write(RecordedSensor.unhex("fe"));
		assertEquals(null, mReplies.poll(300, TimeUnit.MILLISECONDS));
		assertEquals(3, s.writes().size());
	}

	@Test
	public void aStopEndsTheStreamAfterThePacketInFlightThenIsAcknowledged() throws Exception {
		RecordedSensor s = sensor();
		checksumOn(s);
		s.write(RecordedSensor.unhex("07"));
		assertEquals("fff4", reply());
		StringBuilder stream = new StringBuilder();
		stream.append(reply());
		s.write(RecordedSensor.unhex("20"));
		String last;
		do {
			last = reply();
			stream.append(last);
		} while (!last.startsWith("fff4") && !last.endsWith("fff4"));
		String all = stream.toString();
		String packets = all.substring(0, all.length() - 4);
		// Whole packets of 25 bytes on the wire (the recorded GSR+ stream's), each led by DATA_PACKET,
		// then the STOP's ACK.
		assertEquals(0, packets.length() % 50);
		for (int i = 0; i < packets.length(); i += 50) {
			assertEquals("00", packets.substring(i, i + 2));
		}
		assertEquals("fff4", all.substring(all.length() - 4));
	}

	@Test
	public void itsUpdateChannelTakesAnImageCheckedByItsCrcThenTheModuleRestarts() throws Exception {
		RecordedSensor s = sensor();
		UpdateChannel channel = s.moduleUpdate();
		LinkedBlockingQueue<Integer> statuses = new LinkedBlockingQueue<Integer>();
		LinkedBlockingQueue<Object> done = new LinkedBlockingQueue<Object>();
		channel.open(statuses::add, () -> done.add("lost"), new UpdateChannel.Opened() {
			@Override
			public void opened(boolean secure) {
				done.add(secure ? "secure" : "plain");
			}

			@Override
			public void failed(String why, boolean transient_) {
				done.add(why);
			}
		});
		assertEquals("plain", done.poll(2, TimeUnit.SECONDS));
		byte[] image = { 1, 2, 3, 4, 5 };
		channel.write(false, new byte[] { 2, 5, 0, 0, 0 }, done::add);
		assertEquals(true, done.poll(2, TimeUnit.SECONDS));
		assertEquals(Integer.valueOf(0), statuses.poll(2, TimeUnit.SECONDS));
		channel.write(true, image, done::add);
		assertEquals(true, done.poll(2, TimeUnit.SECONDS));
		CRC32 crc = new CRC32();
		crc.update(image);
		long c = crc.getValue();
		channel.write(false, new byte[] { 3, (byte) c, (byte) (c >> 8), (byte) (c >> 16), (byte) (c >> 24) }, done::add);
		assertEquals(true, done.poll(2, TimeUnit.SECONDS));
		assertEquals(Integer.valueOf(0), statuses.poll(2, TimeUnit.SECONDS));
		assertEquals("the Bluetooth module restarted on its new firmware", mLost.poll(2, TimeUnit.SECONDS));
	}

	@Test
	public void anImageWhoseCrcDoesNotMatchIsRefused() throws Exception {
		RecordedSensor s = sensor();
		UpdateChannel channel = s.moduleUpdate();
		LinkedBlockingQueue<Integer> statuses = new LinkedBlockingQueue<Integer>();
		channel.open(statuses::add, () -> {
		}, new UpdateChannel.Opened() {
			@Override
			public void opened(boolean secure) {
			}

			@Override
			public void failed(String why, boolean transient_) {
			}
		});
		channel.write(false, new byte[] { 2, 1, 0, 0, 0 }, ok -> {
		});
		assertEquals(Integer.valueOf(0), statuses.poll(2, TimeUnit.SECONDS));
		channel.write(true, new byte[] { 9 }, ok -> {
		});
		channel.write(false, new byte[] { 3, 0, 0, 0, 0 }, ok -> {
		});
		assertEquals(Integer.valueOf(3), statuses.poll(2, TimeUnit.SECONDS));
		assertEquals(null, mLost.poll(300, TimeUnit.MILLISECONDS));
	}

	/**
	 * A trace written for a test, with no first line, is a protocol trace's writes and receives: each
	 * write answered with what the device sent after it, at the pace it was sent, and one with nothing
	 * after it left unanswered. (This was the app's own parser's test; the parser is the library's now.)
	 */
	@Test
	public void everyWriteInATraceIsAnsweredWithWhatTheDeviceSentAfterItAndWhen() throws Exception {
		String trace = "call\tconnect\t1000\t0\nwrite\t3f\ncall\treceive\t1031\t0\tff25\n"
				+ "call\treceive\t1040\t0\t0a\ncall\ttick\t1300\t0\nwrite\t2e\n";
		mSensor = new RecordedSensor(Collections.singletonList(trace));
		mSensor.attach(bytes -> mReplies.add(RecordedSensor.hex(bytes)), mLost::add);
		long sent = System.nanoTime();
		mSensor.write(RecordedSensor.unhex("3f"));
		assertEquals("ff25", reply());
		long firstMs = (System.nanoTime() - sent) / 1000000;
		assertEquals("0a", reply());
		long secondMs = (System.nanoTime() - sent) / 1000000;
		assertTrue("the first after " + firstMs + " ms", firstMs >= 25);
		assertTrue("the second after " + secondMs + " ms", secondMs >= 35 && secondMs >= firstMs);
		mSensor.write(RecordedSensor.unhex("2e"));
		assertEquals(null, mReplies.poll(300, TimeUnit.MILLISECONDS));
	}
}
