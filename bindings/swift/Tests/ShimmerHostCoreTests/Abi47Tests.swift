// C ABI 47 through the Swift binding: an ExG register bank replaced in the configuration under
// edit, the CRC a module image is checked against, why a module may not be updated as a code, and
// the platform that wrote a name record. Each on a device a conformance trace connects.

import Foundation
import ShimmerHostCore
import ShimmerIf820
import ShimmerLogAndStream
import Testing

private let bank = Data([0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03])

@Suite struct Abi47Tests {
    @Test func theBindingsCodesAreTheHeaders() throws {
        // SHIMMER_LOGANDSTREAM_NAME_PLATFORM_ and SHIMMER_IF820_REASON_, as the header numbers them.
        #expect(libraryAbiVersion() == 48)
        let text = try String(
            contentsOf: repository.appendingPathComponent("include/shimmer_host_core.h"), encoding: .utf8)
        func defined(_ name: String) -> Int32? {
            for line in text.split(whereSeparator: \.isNewline) where line.hasPrefix("#define \(name) ") {
                return Int32(line.split(separator: " ")[2])
            }
            return nil
        }
        #expect(NamePlatform.allCases.map(\.rawValue) == [
            defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN"), defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3"),
            defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R"),
            defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK"),
        ])
        #expect(If820Unsupported.allCases.map(\.rawValue) == [
            defined("SHIMMER_IF820_REASON_NONE"), defined("SHIMMER_IF820_REASON_UNKNOWN"),
            defined("SHIMMER_IF820_REASON_NOT_SHIMMER3R"), defined("SHIMMER_IF820_REASON_NOT_LOGANDSTREAM"),
            defined("SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD"), defined("SHIMMER_IF820_REASON_BUILD_NOT_REPORTED"),
        ])
    }

    @Test func aBankIsReplacedInTheConfigurationUnderEdit() throws {
        let p = LogAndStreamProtocol()
        try handshake(p, from: "logandstream/config_bytes_unchanged.trace", until: "writeconfig")
        let c = try #require(p.editConfiguration())
        let before = c.bytes
        #expect(throws: ShimmerLibraryError.refused("no ExG chip 2: the chips are 0 and 1")) {
            try c.setExgRegisters(2, bank)
        }
        #expect(throws: ShimmerLibraryError.refused("no ExG chip -1: the chips are 0 and 1")) {
            try c.setExgRegisters(-1, bank)
        }
        #expect(throws: ShimmerLibraryError.refused("an ExG chip's registers are 10 bytes, not 9")) {
            try c.setExgRegisters(0, bank.prefix(9))
        }
        #expect(throws: ShimmerLibraryError.refused("an ExG chip's registers are 10 bytes, not 20")) {
            try c.setExgRegisters(0, bank + bank)
        }
        #expect(c.bytes == before, "a refusal changes nothing")

        try c.setExgRegisters(1, bank)
        let after = c.bytes
        #expect(after.subdata(in: 20..<30) == bank)
        #expect(after.prefix(20) == before.prefix(20))
        #expect(after.dropFirst(30) == before.dropFirst(30))
        try c.setExgRegisters(0, bank)
        #expect(c.bytes.subdata(in: 10..<20) == bank)
    }

    @Test func anImageIsCheckedAgainstItsCrc() {
        #expect(if820Crc32(Data("123456789".utf8)) == 0xCBF4_3926)
        #expect(if820Crc32(Data()) == 0)
    }

    @Test(arguments: [
        ("if820_shimmer3r_v1_01_022", If820Unsupported.none),
        ("if820_refused_on_shimmer3", If820Unsupported.notShimmer3R),
        ("if820_refused_before_v1_01_022", If820Unsupported.firmwareTooOld),
    ])
    func whyAModuleMayNotBeUpdatedIsACode(_ trace: String, _ reason: If820Unsupported) throws {
        let p = LogAndStreamProtocol()
        #expect(try p.if820UnsupportedReason == .unknown, "before the handshake")
        try handshake(p, from: "logandstream/\(trace).trace", until: "if820unsupported")
        #expect(try p.if820UnsupportedReason == reason)
        #expect((p.if820Unsupported == nil) == (reason == .none))
    }

    @Test func aNameRecordSaysWhichPlatformWroteIt() throws {
        #expect(LogAndStreamProtocol().namesPlatform == nil, "no record read")
        let d = DockProtocol()
        for line in try lines(of: "logandstream/dock_connect_shimmer3r.trace") {
            let call = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard call[0] == "call" else { continue }
            let m = UInt64(call[2])!, w = UInt64(call[3])!
            switch call[1] {
            case "connect": _ = try d.connect(monotonicMs: m, wallMs: w)
            case "receive": _ = try d.receive(bytes(hex: call[4]), monotonicMs: m, wallMs: w)
            case "tick": _ = try d.tick(monotonicMs: m, wallMs: w)
            default: break
            }
        }
        #expect(d.namesPlatform == nil, "no record read")
        var record = try #require(
            d.buildNames(Names(btClassic: "Acme", ble: "Acme", usbProduct: "Acme", usbManufacturer: "Acme")))
        #expect(try d.readNames(record))
        #expect(d.namesPlatform == .shimmer3R)
        // The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now wrong.
        record[record.startIndex + 3] = UInt8(NamePlatform.shimmer3.rawValue << 1)
        #expect(try !d.readNames(record))
        #expect(d.namesPlatform == .shimmer3)
    }
}
