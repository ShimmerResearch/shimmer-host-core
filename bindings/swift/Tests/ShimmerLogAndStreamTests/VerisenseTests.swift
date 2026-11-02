// What the Verisense vectors do not show of the Swift API: the refusals it adds, and a host's use of
// the classes together (VerisenseVectorTests replays every call's behaviour).

import Foundation
import ShimmerLogAndStream
import Testing

/// The Java driver's default operational configuration, with Bluetooth, USB, the device and
/// recording on.
let verisenseDefaults = bytes(
    hex: "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00"
        + "183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001")

@Suite struct VerisenseTests {
    @Test func aHostReadsTheProductionConfigurationAndEditsTheOperationalOneOnItsBoard() throws {
        let m = VerisenseMessages()
        #expect(try m.request(.readProductionConfig) == Data([0x13, 0, 0]))
        let received = try m.receive(bytes(hex: "330d005a985801260918400101025b00"))
        try #require(received.count == 1)
        guard case .message(let header, let payload) = received[0] else {
            Issue.record("not a message: \(received[0])")
            return
        }
        #expect(header == 0x33)
        let p = try m.parsePayload(.productionConfig, payload)
        #expect(p.fields.text("verisense_id") == "180926015898")
        #expect(p.entries.isEmpty)
        #expect(p.fields["charger_chip"] == nil)
        let n = { (key: String) in Int(p.fields.number(key) ?? -1) }
        let c = try VerisenseOperationalConfig(
            verisenseDefaults,
            board: VerisenseBoard(
                hardwareMajor: n("hardware_major"), hardwareMinor: n("hardware_minor"),
                firmwareMajor: n("firmware_major"), firmwareMinor: n("firmware_minor"),
                firmwareInternal: n("firmware_internal")))
        #expect(c.bytes.count == 92)
        #expect(c.settings.allSatisfy { !$0.isText && $0.readOnly == nil })
        #expect(try c.setSensorEnabled("accel1", true) == ["accel1_rate set to 4"])
        let write = try m.writeOperationalConfig(c.bytes)
        #expect(write.first == 0x24 && write.count == 95)
        // Firmware v1.02.091 has no BLE link reads.
        #expect(throws: LogAndStreamError.self) {
            try m.readBleLinkParameters(bytes(hex: "5a985801260918400101025b00"))
        }
    }

    @Test func aRequestThatTakesSomethingIsBuiltByItsOwnMethod() throws {
        let m = VerisenseMessages()
        for r in [VerisenseRequest.writeTime, .writeOperationalConfig, .readBleLinkParameters] {
            #expect(throws: LogAndStreamError.self) { try m.request(r) }
        }
        #expect(try m.writeTime(0).count == 10)
    }

    @Test func aBoardThatIsNotAVerisensesIsRefused() {
        let board = VerisenseBoard(
            hardwareMajor: 65, hardwareMinor: 1, firmwareMajor: 2, firmwareMinor: 1, firmwareInternal: 3)
        #expect(throws: LogAndStreamError.self) {
            try VerisenseOperationalConfig(verisenseDefaults, board: board)
        }
    }
}
