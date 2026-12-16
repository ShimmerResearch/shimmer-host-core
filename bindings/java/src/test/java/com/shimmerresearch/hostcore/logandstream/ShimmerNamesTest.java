package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;
import java.util.Collections;

import org.junit.Test;

/**
 * The rule a scan and a BLE link apply (bindings/HOST.md, finding a Shimmer over BLE), held to what
 * units advertise: a Shimmer3R the same name both ways, with its serial service; a Shimmer3 its stock
 * BLE name, S3BLE-XXXX, while its device name is its Classic one.
 */
public class ShimmerNamesTest {
	private static final String CYSPP = "65333333-A115-11E2-9E9A-0800200CA100";

	@Test
	public void aShimmer3RIsAShimmerByItsNameOrItsService() {
		assertTrue(ShimmerNames.isShimmer("Shimmer3R-86F8-BLE", "Shimmer3R-86F8-BLE", Arrays.asList(CYSPP)));
		assertTrue(ShimmerNames.isShimmer("Shimmer3R-86F8-BLE", null, null));
		// Renamed through the names view: still found by its service.
		assertTrue(ShimmerNames.isShimmer("AcmeBLE-86F8-BLE", null, Arrays.asList(CYSPP.toLowerCase())));
	}

	@Test
	public void aShimmer3AdvertisingItsStockBleNameIsAShimmer() {
		// What a Shimmer3 (RN4678) advertises: its stock BLE name, and no service.
		assertTrue(ShimmerNames.isShimmer("S3BLE-BE69", "Shimmer3-BE69", Collections.<String>emptyList()));
		assertTrue(ShimmerNames.isShimmer("S3BLE-BE69", null, null));
		assertTrue(ShimmerNames.isShimmer(null, "Shimmer3-BE69", null));
	}

	@Test
	public void otherDevicesAreNot() {
		assertFalse(ShimmerNames.isShimmer("Polar H10 1234", null, null));
		assertFalse(ShimmerNames.isShimmer(null, null, null));
		assertFalse(ShimmerNames.isShimmer("AcmeBLE-BE69", "Acme-BE69", null));
	}

	@Test
	public void aNameAskedForMatchesEitherName() {
		assertTrue(ShimmerNames.matches("Shimmer3-BE69", "S3BLE-BE69", "Shimmer3-BE69"));
		assertTrue(ShimmerNames.matches("S3BLE-BE69", "S3BLE-BE69", null));
		assertFalse(ShimmerNames.matches("Shimmer3-BE69", "S3BLE-BE69", null));
		assertFalse(ShimmerNames.matches("Shimmer3R-2F31", "Shimmer3R-86F8-BLE", "Shimmer3R-86F8-BLE"));
	}

	@Test
	public void aScanListsTheDeviceNameFirst() {
		assertEquals("Shimmer3-BE69", ShimmerNames.shown("S3BLE-BE69", "Shimmer3-BE69"));
		assertEquals("S3BLE-BE69", ShimmerNames.shown("S3BLE-BE69", null));
		assertEquals("S3BLE-BE69", ShimmerNames.shown("S3BLE-BE69", ""));
		assertNull(ShimmerNames.shown(null, null));
	}
}
