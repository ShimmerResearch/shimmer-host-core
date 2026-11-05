// The rule a scan and a BLE link apply (bindings/HOST.md, finding a Shimmer over BLE), held to what
// units advertise: a Shimmer3R the same name both ways, with its serial service; a Shimmer3 its stock
// BLE name, S3BLE-XXXX, while its device name is its Classic one.

import Testing

@testable import ShimmerLogAndStreamBLE

@Suite struct ShimmerNamesTests {
    let cyspp = "65333333-A115-11E2-9E9A-0800200CA100"

    @Test func aShimmer3RIsAShimmerByEitherNameOrItsService() {
        #expect(ShimmerNames.isShimmer(advertised: "Shimmer3R-86F8-BLE", device: "Shimmer3R-86F8-BLE", services: [cyspp]))
        // Renamed through the names view: still found by its service.
        #expect(ShimmerNames.isShimmer(advertised: "AcmeBLE-86F8-BLE", device: "AcmeBLE-86F8-BLE", services: [cyspp.lowercased()]))
    }

    @Test func aShimmer3AdvertisingItsStockBleNameIsAShimmer() {
        // What Shimmer3-BE69 (RN4678) showed on macOS: no service advertised.
        #expect(ShimmerNames.isShimmer(advertised: "S3BLE-BE69", device: "Shimmer3-BE69"))
        #expect(ShimmerNames.isShimmer(advertised: "S3BLE-BE69", device: nil))
        #expect(ShimmerNames.isShimmer(advertised: nil, device: "Shimmer3-BE69"))
    }

    @Test func otherDevicesAreNot() {
        #expect(!ShimmerNames.isShimmer(advertised: "Polar H10 1234", device: nil))
        #expect(!ShimmerNames.isShimmer(advertised: nil, device: nil))
        // A Shimmer3 renamed to something else says nothing else about itself.
        #expect(!ShimmerNames.isShimmer(advertised: "AcmeBLE-BE69", device: "Acme-BE69"))
    }

    @Test func aLinkMatchesEitherName() {
        #expect(ShimmerNames.matches("Shimmer3-BE69", advertised: "S3BLE-BE69", device: "Shimmer3-BE69"))
        #expect(ShimmerNames.matches("S3BLE-BE69", advertised: "S3BLE-BE69", device: "Shimmer3-BE69"))
        #expect(ShimmerNames.matches("Shimmer3R-2F31", advertised: "Shimmer3R-2F31-BLE", device: nil))
        #expect(!ShimmerNames.matches("Shimmer3-BE69", advertised: "S3BLE-BE69", device: nil))
        #expect(!ShimmerNames.matches("Shimmer3R-2F31", advertised: "Shimmer3R-86F8-BLE", device: "Shimmer3R-86F8-BLE"))
    }

    @Test func aScanListsTheDeviceNameFirst() {
        #expect(ShimmerNames.shown(advertised: "S3BLE-BE69", device: "Shimmer3-BE69") == "Shimmer3-BE69")
        #expect(ShimmerNames.shown(advertised: "S3BLE-BE69", device: nil) == "S3BLE-BE69")
        #expect(ShimmerNames.shown(advertised: "S3BLE-BE69", device: "") == "S3BLE-BE69")
        #expect(ShimmerNames.shown(advertised: nil, device: nil) == nil)
    }
}
