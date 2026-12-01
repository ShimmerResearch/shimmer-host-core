// How long each piece of a BLE write is (bindings/HOST.md, "Writes out"): what one write without
// response carries, at least 20, and no more than the device's module takes. A Shimmer3R's IF820 on
// module firmware v1.4.16.16 never answers a write of 64 bytes or more.

import Testing

@testable import ShimmerLogAndStreamBLE

@Suite struct GattWriteTests {
    @Test func aShimmer3RsModuleTakesFewerThan64BytesInOneWrite() {
        #expect(GattProfile.shimmer3RMaxWrite < 64)
        #expect(GattProfile.shimmer3R.maxWrite == GattProfile.shimmer3RMaxWrite)
        #expect(GattProfile.shimmer3.maxWrite == nil)
    }

    @Test func aShimmer3RsWritesGoInPiecesOf20WhateverTheLinkCarries() {
        for carried in [514, 512, 244, 182, 20] {
            #expect(GattProfile.shimmer3R.writePiece(carried: carried) == 20)
        }
    }

    @Test func aShimmer3sWritesGoInPiecesOfWhatTheLinkCarriesAtLeast20() {
        #expect(GattProfile.shimmer3.writePiece(carried: 514) == 514)
        #expect(GattProfile.shimmer3.writePiece(carried: 157) == 157)
        #expect(GattProfile.shimmer3.writePiece(carried: 0) == 20)
    }
}
