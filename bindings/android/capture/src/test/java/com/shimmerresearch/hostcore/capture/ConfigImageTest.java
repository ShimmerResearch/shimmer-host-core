package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;

import org.junit.Test;

/**
 * The configuration image's rules (bindings/CAPTURE.md, "The configuration"): a read from the device
 * against the app's copy, the image's file name, a file that is not an image for this sensor, and a
 * write's read-back apart from the bytes the firmware rewrites.
 */
public class ConfigImageTest {

	private static byte[] image(int length) {
		byte[] bytes = new byte[length];
		for (int i = 0; i < length; i++) {
			bytes[i] = (byte) (i * 7);
		}
		return bytes;
	}

	@Test
	public void readFromDeviceAsksOnlyWhereThereAreUnsavedEdits() {
		assertNull(ConfigImage.readQuestion(0));
		assertEquals("Read from the device replaces your 3 unsaved configuration edit(s) with what the sensor holds now. Read it?",
				ConfigImage.readQuestion(3));
		assertEquals("reading the configuration from the device was cancelled; the edits are kept", ConfigImage.READ_CANCELLED);
	}

	@Test
	public void aReadThatMatchesTheAppsCopySaysSo() {
		ConfigImage.Verdict v = ConfigImage.read(image(384), image(384));
		assertEquals(ConfigImage.Tone.OK, v.tone);
		assertTrue(v.differ.isEmpty());
		assertEquals("Read from the device: all 384 bytes are what the app held.", v.text);
		assertEquals(v.text, v.line());
	}

	@Test
	public void aReadSaysWhichBytesDifferTheFirstEightAndHowManyMore() {
		byte[] read = image(384);
		read[5] ^= 1;
		ConfigImage.Verdict one = ConfigImage.read(image(384), read);
		assertEquals(ConfigImage.Tone.WARN, one.tone);
		assertEquals(Arrays.asList(5), one.differ);
		assertEquals("Read from the device: 1 byte differs from what the app held (at 5); the app now holds the device's.", one.text);
		assertEquals("WARN " + one.text, one.line());
		for (int i = 100; i < 109; i++) {
			read[i] ^= 0x80;
		}
		ConfigImage.Verdict ten = ConfigImage.read(image(384), read);
		assertEquals(10, ten.differ.size());
		assertEquals("Read from the device: 10 bytes differ from what the app held (at 5, 100, 101, 102, 103, 104, 105, 106 and 2 more); "
				+ "the app now holds the device's.", ten.text);
	}

	@Test
	public void aReadOfAnotherLengthIsNotCompared() {
		ConfigImage.Verdict v = ConfigImage.read(image(384), image(128));
		assertEquals(ConfigImage.Tone.ERR, v.tone);
		assertTrue(v.differ.isEmpty());
		assertEquals("Read from the device: read 128 bytes, the app held 384; not compared.", v.text);
		assertEquals("ERROR " + v.text, v.line());
	}

	@Test
	public void anImageIsNamedAsARecordingStartedThenWouldBe() {
		assertEquals("Shimmer3R_2F31_config_20261103_142501.bin", ConfigImage.name("Shimmer3R_2F31_20261103_142501.csv"));
		assertEquals("Shimmer3_0000_config_20260101_000000.bin", ConfigImage.name("Shimmer3_0000_20260101_000000.csv"));
	}

	@Test
	public void aFileOfAnotherLengthIsNotAnImageForThisSensor() {
		assertNull(ConfigImage.problem(384, 384));
		assertEquals("this file holds 128 byte(s), and this sensor's configuration is 384: it is not a configuration image for this sensor",
				ConfigImage.problem(128, 384));
		assertEquals("this file holds 385 byte(s), and this sensor's configuration is 384: it is not a configuration image for this sensor",
				ConfigImage.problem(385, 384));
	}

	@Test
	public void aReadBackThatMatchesIsVerified() {
		ConfigImage.Verdict v = ConfigImage.readBack(image(384), image(384), new int[0][]);
		assertEquals(ConfigImage.Tone.OK, v.tone);
		assertEquals("Verified: the configuration read back matches what was written, apart from the bytes the firmware rewrites "
				+ "(the MAC address and the configuration-file flag).", v.text);
	}

	@Test
	public void theBytesAndBitsTheFirmwareRewritesAreNotHeldAgainstAReadBack() {
		// As the library lists them: six whole bytes (a MAC address), and one bit of another byte.
		int[][] rewritten = { { 224, 6, 0xFF }, { 213, 1, 0x80 } };
		byte[] back = image(384);
		for (int i = 224; i < 230; i++) {
			back[i] = (byte) 0xEE;
		}
		back[213] ^= 0x80;
		assertEquals(ConfigImage.Tone.OK, ConfigImage.readBack(image(384), back, rewritten).tone);
		// Another bit of that byte is the host's, and so is the byte after the run.
		back[213] ^= 0x01;
		back[230] ^= 0x01;
		ConfigImage.Verdict v = ConfigImage.readBack(image(384), back, rewritten);
		assertEquals(ConfigImage.Tone.ERR, v.tone);
		assertEquals(Arrays.asList(213, 230), v.differ);
		assertEquals("2 bytes read back differently from what was written (first at offset 213, 0xD5). The sensor may have corrected "
				+ "them, or the write may not have taken; read the configuration again to see its own.", v.text);
	}

	@Test
	public void givenNoRangesEveryByteMustMatch() {
		byte[] back = image(384);
		back[224] ^= 1;
		ConfigImage.Verdict v = ConfigImage.readBack(image(384), back, new int[0][]);
		assertEquals(Arrays.asList(224), v.differ);
		assertTrue(v.text, v.text.startsWith("1 byte read back differently from what was written (first at offset 224, 0xE0)."));
	}

	@Test
	public void aReadBackOfAnotherLengthIsNotVerified() {
		ConfigImage.Verdict v = ConfigImage.readBack(image(384), image(383), new int[0][]);
		assertEquals(ConfigImage.Tone.ERR, v.tone);
		assertEquals("Not verified: the configuration read back is 383 byte(s) and what was written is 384.", v.text);
	}

	@Test
	public void theLogSaysWhatWasSavedAndLoadedAndWriteAsksBeforeALoadedImage() {
		assertEquals("the working configuration image saved as a.bin (384 bytes, as edited, not as the sensor holds it)",
				ConfigImage.savedLine("a.bin", 384));
		assertEquals("a.bin: 384 bytes loaded as the working image; 4 differ from the sensor's. Nothing is written until Write",
				ConfigImage.loadedLine("a.bin", 384, 4));
		assertEquals("The configuration was loaded from a.bin, and 4 byte(s) of it differ from what the sensor holds. Write it to the sensor?",
				ConfigImage.writeQuestion("a.bin", 4));
	}
}
