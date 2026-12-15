// What the Verisense vectors do not show of the Swift API: the refusals it adds, and a host's use of
// the classes together (VerisenseVectorTests replays every call's behaviour).

import Foundation
import ShimmerHostCore
import ShimmerVerisense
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
        #expect(throws: ShimmerLibraryError.self) {
            try m.readBleLinkParameters(bytes(hex: "5a985801260918400101025b00"))
        }
    }

    @Test func aRequestThatTakesSomethingIsBuiltByItsOwnMethod() throws {
        let m = VerisenseMessages()
        for r in [VerisenseRequest.writeTime, .writeOperationalConfig, .readBleLinkParameters] {
            #expect(throws: ShimmerLibraryError.self) { try m.request(r) }
        }
        #expect(try m.writeTime(0).count == 10)
    }

    @Test func aBoardThatIsNotAVerisensesIsRefused() {
        let board = VerisenseBoard(
            hardwareMajor: 65, hardwareMinor: 1, firmwareMajor: 2, firmwareMinor: 1, firmwareInternal: 3)
        #expect(throws: ShimmerLibraryError.self) {
            try VerisenseOperationalConfig(verisenseDefaults, board: board)
        }
    }

    /// A stream payload of the LIS2DW12's whole FIFO, 32 samples of zeros, its last at these ticks.
    func accel1Payload(_ ticks: Int) -> Data {
        var p = Data(count: 4 + 192 + 2)
        p[0] = 0x02
        p[1] = UInt8(ticks & 0xFF)
        p[2] = UInt8((ticks >> 8) & 0xFF)
        p[3] = UInt8((ticks >> 16) & 0xFF)
        return p
    }

    @Test func aHostDecodesAStreamWithTheConfigurationItWasMadeWith() throws {
        let board = VerisenseBoard(
            hardwareMajor: 61, hardwareMinor: 4, firmwareMajor: 1, firmwareMinor: 2, firmwareInternal: 110)
        let c = try VerisenseOperationalConfig(verisenseDefaults, board: board)
        try c.setSensorEnabled("accel1", true)
        let s = VerisenseDataStream(c)
        // The stream holds a copy: turning the sensor off afterwards does not reach it.
        try c.setSensorEnabled("accel1", false)
        let first = try s.decode(accel1Payload(32768))
        #expect(first.fields.number("sensor_id") == 2)
        #expect(first.fields.number("end_time_ms") == 1000)
        #expect(first.fields["continuous"] == nil)
        #expect(first.times.count == 32 && first.times.last == 1000)
        #expect(first.channels.map(\.name) == ["Accel1_X", "Accel1_Y", "Accel1_Z"])
        #expect(first.channels[0].units == "m/(s^2)" && first.channels[0].hasRaw)
        #expect(first.values("Accel1_Y") == first.calibrated[1])
        #expect(first.rawValues("Accel1_Z") == [Double](repeating: 0, count: 32))
        #expect(first.values("Gyro_X") == nil)
        #expect(try s.decode(accel1Payload(32768 + 1311)).fields["continuous"] != nil)
        #expect(throws: ShimmerLibraryError.self) { try s.decode(Data(count: 5)) }
    }

    @Test func aFileIsAlwaysReadWithWhatItCannotReadAsItsProblems() {
        let none = VerisenseDataFile.read(Data())
        #expect(none.payloads.isEmpty && none.problems.isEmpty)
        let cut = VerisenseDataFile.read(Data([0, 0, 10, 0]))
        #expect(cut.payloads.isEmpty)
        #expect(cut.problems.map { $0.text("kind") } == ["CUT_SHORT"])
        #expect(cut.problems.first?.number("available") == 4)
        #expect(VerisenseDataFile.recoverRtc([]).isEmpty)
        #expect(VerisenseDataFile.recoverRtc([Data(), Data()]).count == 2)
    }
}
