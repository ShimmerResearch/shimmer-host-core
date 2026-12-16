package com.shimmerresearch.hostcore.verisense;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Collections;

import org.junit.Test;

/**
 * A host's Verisense utilities (C ABI 23) as a host uses them; every vector of them is replayed by
 * {@link VerisenseVectorsTest}.
 */
public class VerisenseUtilitiesTest {

	@Test
	public void aUnitIsFoundByItsAdvertisedNameAndPairsWithItsPin() {
		VerisenseUtilities.AdvertisedName name = VerisenseUtilities.parseAdvertisedName("My-Trial-01-2107150342A9");
		assertEquals("My-Trial", name.prefix);
		assertEquals("01", name.passkeyId);
		assertEquals("2107150342A9", name.uniqueId);
		assertEquals("My-Trial-01-2107150342A9", VerisenseUtilities.buildAdvertisedName(name.prefix, name.passkeyId,
				name.uniqueId));
		assertNull(VerisenseUtilities.parseAdvertisedName("Verisense-2107150342A9"));
		assertNull(VerisenseUtilities.buildAdvertisedName("Verisense", " ", "2107150342A9"));
		assertEquals("42A9", VerisenseUtilities.macIdFromName("Verisense-01-2107150342a9"));
		assertNull(VerisenseUtilities.macIdFromName("Verisense-01-XYZ"));
		assertEquals("175169", VerisenseUtilities.pairingPin("Verisense-2107150342A9"));
		assertEquals("123456", VerisenseUtilities.defaultPasskeyForId("01"));
		assertNull(VerisenseUtilities.defaultPasskeyForId("00"));
	}

	@Test
	public void whatAUnitSyncsIsNamedAsEveryHostNamesIt() {
		assertEquals("180625_234516_00001.bin", VerisenseUtilities.uploadBinaryFileName(1529970316000L, 1));
		assertEquals("180627_000110_1A2B.calib", VerisenseUtilities.calibrationFileName(1530057670000L, 0x1A2B));
		assertEquals("190718_153455_Accel_00042.csv", VerisenseUtilities.parsedCsvFileName(1563464095000L, " Accel ", 42));
		assertEquals(Arrays.asList("TRIAL1", "P001", "2107150342A9"),
				VerisenseUtilities.sensorFolderSegments(" TRIAL1 ", "P001", "2107150342A9"));
		assertEquals("a (3).csv", VerisenseUtilities.applyDuplicateSuffix("a.csv", 3));
		assertEquals("a (2).csv", VerisenseUtilities.nextAvailableDuplicateFileName("a.csv", Arrays.asList("a.csv", "a (3).csv")));
		assertEquals("a.csv", VerisenseUtilities.nextAvailableDuplicateFileName("a.csv", Collections.<String>emptyList()));
		assertEquals("42A9", VerisenseUtilities.deviceFileTag("2107150342A9"));
		assertEquals("", VerisenseUtilities.deviceFileTag("A-B-C"));
		assertEquals("Not read yet", VerisenseUtilities.chargerStatusText(68, 9, 0, 7));
		assertEquals("2.1.3", VerisenseUtilities.firmwareVersionText(2, 1, 3));
	}

	/**
	 * Where the library refuses, its reason is the exception's message; a null string, or a number out
	 * of its field's range, is an argument error of the binding's own.
	 */
	@Test
	public void theUtilitiesRefuseWhatTheyCannotTake() {
		assertRefused("the ID \"2107150\" is not a Verisense ID: at least 8 hex digits",
				() -> VerisenseUtilities.pairingPin("2107150"));
		assertRefused("a parsed file's data source must not be empty",
				() -> VerisenseUtilities.parsedCsvFileName(0, "  ", 0));
		assertRefused("the participant ID must not hold a path separator",
				() -> VerisenseUtilities.sensorFolderSegments("T", "a/b", "S"));
		assertRefused("a duplicate's index is 2 or more, not 1", () -> VerisenseUtilities.applyDuplicateSuffix("a.csv", 1));
		assertRefused(null, () -> VerisenseUtilities.pairingPin(null));
		assertRefused(null, () -> VerisenseUtilities.defaultPasskeyForId(null));
		assertRefused(null, () -> VerisenseUtilities.uploadBinaryFileName(0, 65536));
		assertRefused(null, () -> VerisenseUtilities.calibrationFileName(0, -1));
		assertRefused(null, () -> VerisenseUtilities.firmwareVersionText(256, 0, 0));
		assertRefused(null, () -> VerisenseUtilities.firmwareVersionText(0, 0, 65536));
		assertRefused(null, () -> VerisenseUtilities.chargerStatusText(68, 9, 0, 256));
		assertRefused(null, () -> VerisenseUtilities.chargerStatusText(68, 9, 65536, 2));
		assertRefused(null, () -> VerisenseUtilities.nextAvailableDuplicateFileName("a.csv", Arrays.asList((String) null)));
	}

	/** The folders under a sensor's are the header's. */
	@Test
	public void theFoldersAreTheHeaders() throws IOException {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		assertTrue(header.contains("#define SHIMMER_VERISENSE_BINARY_FILES_FOLDER \"" + VerisenseUtilities.BINARY_FILES + "\""));
		assertTrue(header.contains(
				"#define SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER \"" + VerisenseUtilities.CALIBRATION_PARAMETERS + "\""));
		assertTrue(header.contains(
				"#define SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER \"" + VerisenseUtilities.SENSOR_CALIBRATION + "\""));
	}

	/** Refused with IllegalArgumentException: with the library's reason, {@code why}, where it gave one. */
	private static void assertRefused(String why, Runnable call) {
		try {
			call.run();
			fail("not refused");
		} catch (IllegalArgumentException expected) {
			if (why != null) {
				assertEquals(why, expected.getMessage());
			}
		}
	}
}
