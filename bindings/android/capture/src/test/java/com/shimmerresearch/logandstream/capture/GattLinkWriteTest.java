package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/**
 * How long each piece of a BLE write is (bindings/HOST.md, "Writes out"): the ATT payload of the
 * MTU, and no more than the device's module takes. A Shimmer3R's IF820 on module firmware v1.4.16.16
 * never answers a write of 64 bytes or more.
 */
public class GattLinkWriteTest {
	private static final GattLink.Profile SHIMMER3R = GattLink.Profile.of("Shimmer3R-5307-BLE");
	private static final GattLink.Profile SHIMMER3 = GattLink.Profile.of("Shimmer3-6217");

	@Test
	public void aShimmer3rTakesFewerThan64BytesInOneWrite() {
		assertTrue(GattLink.SHIMMER3R_MAX_WRITE < 64);
		assertEquals(GattLink.SHIMMER3R_MAX_WRITE, SHIMMER3R.maxWrite);
	}

	@Test
	public void aShimmer3rWriteGoesInPiecesOf20WhateverTheMtu() {
		assertEquals(20, GattLink.pieceSize(517, SHIMMER3R));
		assertEquals(20, GattLink.pieceSize(247, SHIMMER3R));
		assertEquals(20, GattLink.pieceSize(23, SHIMMER3R));
	}

	@Test
	public void aShimmer3WriteGoesInPiecesOfTheAttPayload() {
		assertEquals(514, GattLink.pieceSize(517, SHIMMER3));
		assertEquals(157, GattLink.pieceSize(160, SHIMMER3));
		assertEquals(20, GattLink.pieceSize(23, SHIMMER3));
	}

	@Test
	public void a132ByteSetInfomemToAShimmer3rIsSevenWrites() {
		int piece = GattLink.pieceSize(517, SHIMMER3R);
		int writes = (132 + piece - 1) / piece;
		assertEquals(7, writes);
	}
}
