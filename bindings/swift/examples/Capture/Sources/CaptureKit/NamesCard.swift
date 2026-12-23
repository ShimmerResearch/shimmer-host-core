// The device's names in Shimmer Capture (bindings/CAPTURE.md): the name record read, the four names
// edited (each previewed as the device will show it, and checked as it would take it), written and
// read back, the stock names restored, and the reboot on disconnect armed. The library does the
// record; this holds the fields.

import Combine
import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

@MainActor
public final class NamesCard: ObservableObject {
    /// The names as typed.
    @Published public var typed = Names(btClassic: "", ble: "", usbProduct: "", usbManufacturer: "")
    /// The record last read, or read back; nil before.
    @Published public private(set) var record: NameRecord?
    /// "Written by: " and the platform that wrote the record read (`namePlatformName`), whether the
    /// record is valid or not; nil before one is read.
    @Published public private(set) var writtenBy: String?
    /// The last result's message, and whether it was done.
    @Published public private(set) var result: (message: String, complete: Bool)?
    @Published public private(set) var busy = false

    public let session: DeviceSession

    public init(session: DeviceSession) {
        self.session = session
    }

    /// What the library says of a name as typed: its limit, why not, the name it makes.
    public func check(_ field: NameField) -> (limit: Int, problem: String?, preview: String) {
        session.nameCheck(field, typed[field])
    }

    /// Every name as typed is one the device takes.
    public var writable: Bool {
        record != nil && NameField.allCases.allSatisfy { check($0).problem == nil }
    }

    /// Whether the record holds this hardware's stock names.
    public var stock: Bool {
        guard let record else { return false }
        return NameField.allCases.allSatisfy { record.names[$0] == session.stockName($0) }
    }

    /// Reads the record into the fields. What failed, or nil.
    public func read() async -> String? { await names { try $0.readNames() } }

    /// Writes the names as typed and reads them back. What failed, or nil.
    public func write() async -> String? {
        let names = typed
        return await self.names { try $0.writeNames(names) }
    }

    /// Writes the stock names and reads them back. What failed, or nil.
    public func restoreStock() async -> String? { await names { try $0.restoreStockNames() } }

    /// Arms the reboot on disconnect. What failed, or nil.
    public func armReboot() async -> String? {
        busy = true
        defer { busy = false }
        let e = await session.await({ try $0.setRebootOnDisconnect(true) }) {
            $0.type == .commandResult && $0.values.count > 1 && Int($0.values[1]) == 0xB7
        }
        let complete = e?.values.first == 1
        result = (e?.message ?? "the reboot on disconnect did not finish", complete)
        return complete ? nil : result?.message
    }

    private func names(_ body: @escaping (LogAndStreamProtocol) throws -> Output) async -> String? {
        busy = true
        defer { busy = false }
        let e = await session.await(body) { $0.type == .namesResult }
        let r = e?.names
        result = (r?.message ?? "the names call did not finish", r?.complete == true)
        record = session.names()
        writtenBy = record == nil ? nil : namePlatformName(session.namesPlatform()).map { "Written by: \($0)" }
        if let record { typed = record.names }
        return r?.complete == true ? nil : result?.message
    }
}

/// The platform that wrote a name record, as the Names card shows it (`namesPlatform`, C ABI 47):
/// "Shimmer3", "Shimmer3R", "Shimmer4 SDK" or "unknown"; nil before a record is read.
public func namePlatformName(_ platform: NamePlatform?) -> String? {
    guard let platform else { return nil }
    switch platform {
    case .shimmer3: return "Shimmer3"
    case .shimmer3R: return "Shimmer3R"
    case .shimmer4Sdk: return "Shimmer4 SDK"
    case .unknown: return "unknown"
    }
}
