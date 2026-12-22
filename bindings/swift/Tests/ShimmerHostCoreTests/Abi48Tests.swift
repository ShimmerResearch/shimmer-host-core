// C ABI 48 through the Swift binding: an Infineon test build's image (the build a module runs,
// which modules it is offered to, when it has taken, and the sensor firmware it needs), and the
// Bluetooth module's label.

import Foundation
import ShimmerHostCore
import ShimmerIf820
import ShimmerLogAndStream
import Testing

private let v16 = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1"
private let v18 = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50"
private let v18Test254 = v18 + ", build=test_254"
private let v18Test249 = v18 + ", build=test_249"
private let rn4678 = "RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc"

@Suite struct Abi48Tests {
    @Test func theModuleHasOneLabel() {
        let p = LogAndStreamProtocol()
        #expect(p.bluetoothModuleLabel(v18Test249) == "IF820 v1.4.18.18 test_249")
        #expect(p.bluetoothModuleLabel(v16) == "IF820 v1.4.16.16")
        #expect(p.bluetoothModuleLabel(rn4678) == "RN4678 v1.23")
        #expect(p.bluetoothModuleLabel("RN4678 V1.24\r\n(c)Someone") == "RN4678 V1.24 (c)Someone")
        #expect(p.bluetoothModuleLabel("") == nil)
        let d = DockProtocol()
        #expect(d.bluetoothModuleLabel(v18) == "IF820 v1.4.18.18")
        #expect(d.bluetoothModuleLabel("  ") == nil)
    }

    @Test func aTestBuildIsNamedByTheBanner() {
        let p = LogAndStreamProtocol()
        #expect(p.if820ModuleBuild(v18Test249) == "test_249")
        #expect(p.if820ModuleVersion(v18Test249) == "1.4.18.18")
        #expect(p.if820ModuleBuild(v18) == nil)
        #expect(p.if820ModuleBuild(rn4678) == nil)
    }

    @Test func aSameVersionModuleIsOfferedABuildOnlyWhereTheImageReplacesIt() {
        let replaces = ["release", "test_254"]
        #expect(if820UpdateOffered(banner: v16, version: "1.4.18.18", build: "test_249", replaces: replaces))
        #expect(if820UpdateOffered(banner: v18, version: "1.4.18.18", build: "test_249", replaces: replaces))
        #expect(if820UpdateOffered(banner: v18Test254, version: "1.4.18.18", build: "test_249", replaces: replaces))
        #expect(!if820UpdateOffered(banner: v18Test249, version: "1.4.18.18", build: "test_249", replaces: replaces))
        #expect(!if820UpdateOffered(banner: v18, version: "1.4.18.18", build: "test_249"))
        #expect(!if820UpdateOffered(banner: rn4678, version: "1.4.18.18", build: "test_249", replaces: replaces))
        #expect(if820UpdateOffered(banner: v18Test254, version: "1.4.18.18", replaces: ["test_254"]))
    }

    @Test func anUpdateHasTakenWhenTheModuleRunsTheImagesVersionAndBuild() {
        #expect(if820UpdateInstalled(banner: v18Test249, version: "1.4.18.18", build: "test_249"))
        #expect(!if820UpdateInstalled(banner: v18Test254, version: "1.4.18.18", build: "test_249"))
        #expect(!if820UpdateInstalled(banner: v18, version: "1.4.18.18", build: "test_249"))
        #expect(if820UpdateInstalled(banner: v18, version: "1.4.18.18"))
        #expect(!if820UpdateInstalled(banner: v16, version: "1.4.18.18"))
    }

    /// The recorded Shimmer3R is on v1.01.022: a public release's image, not a test build's.
    @Test func aTestBuildNeedsASensorThatNamesTheBuild() throws {
        let p = LogAndStreamProtocol()
        #expect(try p.if820UnsupportedReason(testBuild: true) == .unknown)
        try handshake(p, from: "logandstream/if820_shimmer3r_v1_01_022.trace", until: "if820unsupported")
        #expect(try p.if820UnsupportedReason(testBuild: false) == .none)
        #expect(p.if820Unsupported(testBuild: false) == nil)
        #expect(try p.if820UnsupportedReason(testBuild: true) == .buildNotReported)
        #expect(
            p.if820Unsupported(testBuild: true)
                == "the module update needs LogAndStream v1.01.027 or later on the sensor, the first that names the module's test build")
    }
}
