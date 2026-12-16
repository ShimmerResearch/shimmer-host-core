package com.shimmerresearch.hostcore;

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
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.zip.CRC32;

import org.junit.After;
import org.junit.Test;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * The recorded sensor (the core's, C ABI 25) through this binding: its test hooks, the state a
 * replay cannot give kept across two links, and its module update channel. The answers themselves
 * are the core's, and its own tests hold them; here, that this binding carries out what the device
 * does, in order and on time.
 */
public class RecordedDeviceTest {

	private final List<RecordedDevice> mDevices = new ArrayList<RecordedDevice>();

	@After
	public void closeDevices() {
		for (RecordedDevice d : mDevices) {
			d.close();
		}
	}

	private static String trace(String name) throws IOException {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		return new String(Files.readAllBytes(new File(dir, name + ".trace").toPath()), StandardCharsets.UTF_8);
	}

	private RecordedDevice device(String... names) throws IOException {
		List<String> traces = new ArrayList<String>();
		for (String name : names) {
			traces.add(trace(name));
		}
		RecordedDevice d = new RecordedDevice(traces);
		mDevices.add(d);
		return d;
	}

	/** A link's bytes, each send as it came, in hex, and its loss. */
	private static final class Heard implements RecordedDevice.Receiver {
		final LinkedBlockingQueue<String> bytes = new LinkedBlockingQueue<String>();
		final LinkedBlockingQueue<String> lost = new LinkedBlockingQueue<String>();

		@Override
		public void onBytes(byte[] b) {
			bytes.add(hex(b));
		}

		@Override
		public void onLost(String reason) {
			lost.add(reason);
		}

		String next() throws InterruptedException {
			String s = bytes.poll(2, TimeUnit.SECONDS);
			assertNotNull("bytes from the device", s);
			return s;
		}

		/**
		 * Everything the device sends, joined: its first bytes, waited for as long as {@link #next()}
		 * waits, and then all that follows within {@code ms}. A slow machine (a CI runner) can take
		 * longer than {@code ms} to deliver the first.
		 */
		String within(long ms) throws InterruptedException {
			StringBuilder all = new StringBuilder();
			String first = bytes.poll(2, TimeUnit.SECONDS);
			if (first == null) {
				return "";
			}
			all.append(first);
			long end = System.nanoTime() + ms * 1_000_000L;
			for (long left = ms; left > 0; left = (end - System.nanoTime()) / 1_000_000L) {
				String s = bytes.poll(left, TimeUnit.MILLISECONDS);
				if (s != null) {
					all.append(s);
				}
			}
			return all.toString();
		}
	}

	private static RecordedDevice.Link open(RecordedDevice device, Heard heard) throws IOException {
		RecordedDevice.Link link = device.link();
		link.open(heard);
		return link;
	}

	@Test
	public void itAnswersAsRecordedOnALinkWithNoChecksumUntilTheHostAsksForOne() throws Exception {
		RecordedDevice device = device("shimmer3r_session");
		assertEquals(RecordedDevice.Protocol.LOG_AND_STREAM, device.protocol());
		Heard heard = new Heard();
		RecordedDevice.Link link = open(device, heard);
		assertTrue(link.isOpen());
		link.write(new byte[] { 0x3F });
		assertEquals("ff250a", heard.next());
		// The ACK to SET_CRC comes in the new mode: the low byte of its CRC-16 after it.
		link.write(unhex("8b01"));
		assertEquals("fff4", heard.next());
		assertEquals(2, link.writes().size());
		assertEquals("8b01", hex(device.writes().get(1)));
		link.close();
		assertFalse(link.isOpen());
		try {
			link.write(new byte[] { 0x3F });
			fail("a write on a closed link");
		} catch (IOException expected) {
			// The link is closed.
		}
	}

	@Test
	public void writesAreAnsweredInTheOrderTheyWereMade() throws Exception {
		// GET_SHIMMER_VERSION twice, then GET_FW_VERSION, all made before a reply has come: answered in
		// that order, as a device answers, though GET_FW_VERSION's reply was recorded sooner after its
		// write (DEV-1741). The later two come from reporting the sends before them.
		RecordedDevice device = device("shimmer3r_session");
		Heard heard = new Heard();
		RecordedDevice.Link link = open(device, heard);
		link.write(new byte[] { 0x3F });
		link.write(new byte[] { 0x3F });
		link.write(new byte[] { 0x2E });
		String expected = "ff250a" + "ff250a" + "ff2f030001000110";
		StringBuilder all = new StringBuilder();
		while (all.length() < expected.length()) {
			all.append(heard.next());
		}
		assertEquals(expected, all.toString());
		link.close();
	}

	@Test
	public void theHooksHoldAWritesAnswersFailTheNextPushAndDropTheLink() throws Exception {
		RecordedDevice device = device("shimmer3r_session");
		Heard heard = new Heard();
		RecordedDevice.Link link = open(device, heard);

		RecordedDevice.Hold hold = device.holdReplies(0x2E);
		link.write(new byte[] { 0x2E });
		assertNull(heard.bytes.poll(200, TimeUnit.MILLISECONDS));
		assertEquals(1, hold.held());
		hold.release();
		assertEquals("LogAndStream v1.01.016", "ff2f030001000110", heard.next());
		assertEquals(0, hold.held());

		// The next inquiry of the version NACKed; the one after it answered as recorded.
		device.failNext(0x3F, new byte[] { (byte) 0xFE });
		link.write(new byte[] { 0x3F });
		assertEquals("fe", heard.next());
		link.write(new byte[] { 0x3F });
		assertEquals("ff250a", heard.next());

		// A status pushed unasked, framed for the link: here no checksum.
		device.push(unhex("8a712500"));
		assertEquals("8a712500", heard.next());

		assertTrue(device.drop("out of range"));
		assertEquals("out of range", heard.lost.poll(2, TimeUnit.SECONDS));
		assertFalse(link.isOpen());
		try {
			link.write(new byte[] { 0x3F });
			fail("a write on a dropped link");
		} catch (IOException expected) {
			// The link is closed.
		}
		assertFalse("none open", device.drop());
		assertNull("lost once", heard.lost.poll(100, TimeUnit.MILLISECONDS));
	}

	@Test
	public void aHoldSetBeforeAConnectionHoldsItsWritesAndAWriteOnALinkSinceClosedIsNotAnswered() throws Exception {
		RecordedDevice device = device("shimmer3r_session");
		RecordedDevice.Hold hold = device.holdReplies(new byte[] { 0x3F });
		Heard first = new Heard();
		RecordedDevice.Link one = open(device, first);
		one.write(new byte[] { 0x3F });
		one.close();
		Heard second = new Heard();
		RecordedDevice.Link two = open(device, second);
		two.write(new byte[] { 0x3F });
		assertEquals(2, hold.held());
		hold.release();
		assertEquals("ff250a", second.next());
		assertNull("one answer, the open link's", second.bytes.poll(200, TimeUnit.MILLISECONDS));
		assertTrue(first.bytes.isEmpty());
		two.close();
	}

	@Test
	public void theDeviceKeepsItsRedLedAndItsConfigurationAcrossLinksAndEachLinkStartsWithNoChecksum() throws Exception {
		RecordedDevice device = device("status_read_on_demand_while_ready", "red_led_toggled");

		Heard heard = new Heard();
		RecordedDevice.Link one = open(device, heard);
		one.write(unhex("8b01"));
		assertEquals("fff4", heard.next());
		one.write(unhex("72"));
		String status = heard.within(200);
		assertTrue(status, status.startsWith("ff8a71"));
		assertEquals("the red LED off, as recorded", 0, Integer.parseInt(status.substring(6, 8), 16) & 0x80);
		one.write(unhex("06"));
		assertEquals("fff4", heard.next());
		// A configuration byte no recording wrote: acknowledged, and kept.
		one.write(unhex("8c010300a5"));
		assertEquals("fff4", heard.next());
		one.close();

		heard = new Heard();
		RecordedDevice.Link two = open(device, heard);
		two.write(unhex("72"));
		status = heard.within(200);
		assertTrue(status, status.startsWith("ff8a71"));
		assertEquals("the red LED still on", 0x80, Integer.parseInt(status.substring(6, 8), 16) & 0x80);
		two.write(unhex("8e010300"));
		assertEquals("the byte as written, with no checksum on this link", "ff8d01a5", heard.within(200));
		// A STOP no recording answers, on a link that never turned the checksum on: a bare ACK.
		two.write(unhex("20"));
		assertEquals("ff", heard.within(200));
		two.close();
	}

	@Test
	public void itsUpdateChannelTakesAnImageCheckedByItsCrcAndTheModuleRestartsOnTheNewVersion() throws Exception {
		RecordedDevice device = device("bt_version_read");
		device.setVersionAfterUpdate("RECORDED TEST VERSION");
		Heard heard = new Heard();
		RecordedDevice.Link link = open(device, heard);
		RecordedDevice.UpdateChannel channel = link.moduleUpdate();
		LinkedBlockingQueue<Integer> statuses = new LinkedBlockingQueue<Integer>();
		LinkedBlockingQueue<String> done = new LinkedBlockingQueue<String>();
		channel.open(statuses::add, () -> done.add("opened"));
		assertEquals("opened", done.poll(2, TimeUnit.SECONDS));

		byte[] image = { 1, 2, 3, 4, 5 };
		channel.write(false, new byte[] { 2, 5, 0, 0, 0 }, () -> done.add("prepared"));
		assertEquals("prepared", done.poll(2, TimeUnit.SECONDS));
		assertEquals(Integer.valueOf(0), statuses.poll(2, TimeUnit.SECONDS));
		channel.write(true, image, () -> done.add("data"));
		assertEquals("data", done.poll(2, TimeUnit.SECONDS));
		CRC32 crc = new CRC32();
		crc.update(image);
		long c = crc.getValue();
		channel.write(false, new byte[] { 3, (byte) c, (byte) (c >> 8), (byte) (c >> 16), (byte) (c >> 24) }, () -> done.add("verify"));
		assertEquals("verify", done.poll(2, TimeUnit.SECONDS));
		assertEquals(Integer.valueOf(0), statuses.poll(2, TimeUnit.SECONDS));
		assertEquals("the Bluetooth module restarted on its new firmware", heard.lost.poll(2, TimeUnit.SECONDS));
		channel.close();

		// Connected again, the module reports the version the update installed.
		heard = new Heard();
		RecordedDevice.Link again = open(device, heard);
		again.write(unhex("a1"));
		String version = heard.within(300);
		assertTrue(version, version.contains(hex("RECORDED TEST VERSION".getBytes(StandardCharsets.US_ASCII))));
		again.close();
	}

	@Test
	public void anUpdateChannelSetToRefuseVerifyRefusesAGoodImageAndTheLinkStays() throws Exception {
		RecordedDevice device = device("bt_version_read");
		device.setUpdateOptions(new RecordedDevice.UpdateOptions().refuseVerify(true));
		Heard heard = new Heard();
		RecordedDevice.Link link = open(device, heard);
		RecordedDevice.UpdateChannel channel = link.moduleUpdate();
		LinkedBlockingQueue<Integer> statuses = new LinkedBlockingQueue<Integer>();
		channel.open(statuses::add, () -> {
		});
		channel.write(false, new byte[] { 2, 1, 0, 0, 0 }, () -> {
		});
		assertEquals(Integer.valueOf(0), statuses.poll(2, TimeUnit.SECONDS));
		channel.write(true, new byte[] { 9 }, () -> {
		});
		CRC32 crc = new CRC32();
		crc.update(new byte[] { 9 });
		long c = crc.getValue();
		channel.write(false, new byte[] { 3, (byte) c, (byte) (c >> 8), (byte) (c >> 16), (byte) (c >> 24) }, () -> {
		});
		assertEquals(Integer.valueOf(3), statuses.poll(2, TimeUnit.SECONDS));
		assertNull(heard.lost.poll(300, TimeUnit.MILLISECONDS));
		assertTrue(link.isOpen());
		link.close();
	}

	@Test
	public void aTraceWithNoFirstLineIsAProtocolTraceAndATextThatIsNoTraceIsRefused() throws Exception {
		RecordedDevice device = new RecordedDevice(Collections.singletonList("write\t3f\ncall\treceive\t1031\t0\tff25\n"));
		mDevices.add(device);
		assertEquals(RecordedDevice.Protocol.LOG_AND_STREAM, device.protocol());
		Heard heard = new Heard();
		open(device, heard).write(new byte[] { 0x3F });
		assertEquals("ff25", heard.next());
		try {
			new RecordedDevice(Arrays.asList("not a trace"));
			fail("not a trace");
		} catch (IllegalArgumentException expected) {
			assertTrue(expected.getMessage(), expected.getMessage().contains("not a trace"));
		}
	}

	/** The recorded sensor's codes are the header's (C ABI 25). */
	@Test
	public void theRecordedSensorsCodesAreTheHeaders() throws Exception {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		String[] names = { "LOGANDSTREAM", "DOCK", "SMARTDOCK", "VERISENSE", "ACTION_NONE", "ACTION_SEND", "ACTION_CANCEL",
				"ACTION_LOST", "ACTION_DROP_AFTER", "ACTION_UPDATE_OPENED", "ACTION_UPDATE_WRITTEN", "ACTION_UPDATE_STATUS",
				"MIN_REPLY_MS", "UPDATE_STALL_ABOVE", "UPDATE_BYTE_DELAY_MS", "UPDATE_LATE_RESTART", "UPDATE_REFUSE_VERIFY" };
		int[] codes = { NativeLibrary.RECORDED_LOGANDSTREAM, NativeLibrary.RECORDED_DOCK, NativeLibrary.RECORDED_SMART_DOCK,
				NativeLibrary.RECORDED_VERISENSE, NativeLibrary.RECORDED_ACTION_NONE, NativeLibrary.RECORDED_ACTION_SEND,
				NativeLibrary.RECORDED_ACTION_CANCEL, NativeLibrary.RECORDED_ACTION_LOST, NativeLibrary.RECORDED_ACTION_DROP_AFTER,
				NativeLibrary.RECORDED_ACTION_UPDATE_OPENED, NativeLibrary.RECORDED_ACTION_UPDATE_WRITTEN,
				NativeLibrary.RECORDED_ACTION_UPDATE_STATUS, NativeLibrary.RECORDED_MIN_REPLY_MS,
				NativeLibrary.RECORDED_UPDATE_STALL_ABOVE, NativeLibrary.RECORDED_UPDATE_BYTE_DELAY_MS,
				NativeLibrary.RECORDED_UPDATE_LATE_RESTART, NativeLibrary.RECORDED_UPDATE_REFUSE_VERIFY };
		for (int i = 0; i < names.length; i++) {
			assertTrue(names[i], header.matches("(?s).*#define SHIMMER_RECORDED_" + names[i] + " +" + codes[i] + "\\b.*"));
		}
	}

	static String hex(byte[] bytes) {
		StringBuilder s = new StringBuilder();
		for (byte b : bytes) {
			s.append(String.format("%02x", b & 0xFF));
		}
		return s.toString();
	}

	static byte[] unhex(String hex) {
		byte[] bytes = new byte[hex.length() / 2];
		for (int i = 0; i < bytes.length; i++) {
			bytes[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
		}
		return bytes;
	}
}
