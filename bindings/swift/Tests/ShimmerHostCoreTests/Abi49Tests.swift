// C ABI 49 through the Swift binding: a docked unit's configuration given the card's calibration
// file, a calibration typed for a range not in use, and the dump to write back to the card, on the
// recorded Shimmer3 a conformance trace connects through its dock.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream
import Testing

/// The MPU9x50 gyro's dump sensor ID.
private let gyro: UInt32 = 30
private let offset = [1.0, -2.0, 3.0]
private let sensitivity = [14.5, 14.5, 14.5]
private let alignment = [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0]

/// Why a configuration change was refused, or nil if it was not.
private func refusal(_ body: () throws -> Void) -> String? {
    do {
        try body()
        return nil
    } catch ShimmerLibraryError.refused(let why) {
        return why
    } catch {
        return nil
    }
}

/// A dock that has replayed every call of the trace.
private func docked(_ trace: String) throws -> DockProtocol {
    let d = DockProtocol()
    for line in try lines(of: trace) {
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
    return d
}

/// The recorded Shimmer3's card file, as the trace of a range change with it gives it.
private func cardFile() throws -> Data {
    let trace = "logandstream/dock_range_change_with_the_cards_calibration_file.trace"
    guard let line = try lines(of: trace).first(where: { $0.hasPrefix("call\thostcalibrations") && !$0.contains("\t-\t") })
    else {
        throw ShimmerLibraryError.refused("no hostcalibrations call with a file in \(trace)")
    }
    return bytes(hex: line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)[4])
}

@Suite struct Abi49Tests {
    @Test func theBindingIsAtAbi49() {
        #expect(libraryAbiVersion() == 53)
    }

    @Test func aDockedConfigurationIsGivenTheCardsCalibrationFile() throws {
        let d = try docked("logandstream/dock_connect_shimmer3.trace")
        let c = try #require(d.editConfiguration())
        let before = c.bytes
        #expect(c.calibrationDump == nil, "no file given")

        // Refusals say why and change nothing; the values must be 3, 3 and 9.
        let range99 = refusal {
            try c.setCalibrationForRange(
                sensorId: gyro, range: 99, offset: offset, sensitivity: sensitivity, alignment: alignment, calibTimeMs: 0)
        }
        #expect(range99?.contains("at range 99") == true, "\(range99 ?? "not refused")")
        let before1970 = refusal {
            try c.setCalibrationForRange(
                sensorId: gyro, range: 0, offset: offset, sensitivity: sensitivity, alignment: alignment, calibTimeMs: -1)
        }
        #expect(before1970?.contains("before 1970") == true, "\(before1970 ?? "not refused")")
        #expect(throws: ShimmerLibraryError.invalidArgument("a calibration's offset is 3 values, not 2")) {
            try c.setCalibrationForRange(
                sensorId: gyro, range: 0, offset: [1, -2], sensitivity: sensitivity, alignment: alignment, calibTimeMs: 0)
        }
        #expect(c.bytes == before, "a refusal changes nothing")
        #expect(try c.applyCalibrationDump(Data()) == 0)
        #expect(c.calibrationDump == nil, "nothing taken")

        // A calibration typed for the range not in use changes no byte; nor does the file.
        let other: Int64 = try c.get("gyro_range") == 0 ? 1 : 0
        try c.setCalibrationForRange(
            sensorId: gyro, range: UInt32(other), offset: offset, sensitivity: sensitivity, alignment: alignment,
            calibTimeMs: 1_797_000_000_000)
        #expect(c.bytes == before, "a range not in use: no byte changes")
        let taken = try c.applyCalibrationDump(try cardFile())
        #expect(taken >= 8, "\(taken) records")
        #expect(c.bytes == before, "the file changes no byte")
        let written = try #require(c.calibrationDump)
        #expect(written.subdata(in: 2..<4) == Data([3, 0]), "a Shimmer3's")

        // The file given after the typed calibration leaves it: the range change writes it.
        try c.set("gyro_range", to: other)
        #expect(c.bytes.subdata(in: 55..<61) == Data([0, 1, 0xFF, 0xFE, 0, 3]), "the typed offsets")
    }
}
