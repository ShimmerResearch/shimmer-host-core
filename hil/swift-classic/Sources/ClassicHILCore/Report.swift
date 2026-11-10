// The report, in the Python suite's format (hil/conftest.py): schema
// shimmer-logandstream-hil-report/1, an item's status the worst of its runs (fail, then
// not_covered, then pass), and its notes joined, at most 2000 characters.

import Foundation

public enum Status: String, Equatable {
    case pass
    case notCovered = "not_covered"
    case fail

    /// The worse of two runs wins.
    public var rank: Int {
        switch self {
        case .pass: return 0
        case .notCovered: return 1
        case .fail: return 2
        }
    }
}

public struct ItemResult: Equatable {
    public var status: Status = .pass
    public var notes: [String] = []
    public var runs = 0
}

public struct Results: Equatable {
    public private(set) var items: [String: ItemResult] = [:]

    public init() {}

    public mutating func record(_ id: String, _ status: Status, _ note: String) {
        var r = items[id] ?? ItemResult()
        r.runs += 1
        if status.rank > r.status.rank {
            r.status = status
        }
        r.notes.append(note)
        items[id] = r
    }

    public var anyFailed: Bool {
        items.values.contains { $0.status == .fail }
    }
}

/// A unit as the report gives it: what the handshake said of it, where a link reached it.
public struct UnitRecord: Equatable {
    public var name: String
    public var platform: String
    public var port: String
    public var mac: String?
    /// The library's INITIALISED text.
    public var identity: String?
    /// Hardware, firmware and expansion board, as the handshake read them.
    public var firmware: String?

    public init(
        name: String, platform: String, port: String, mac: String? = nil, identity: String? = nil,
        firmware: String? = nil
    ) {
        self.name = name
        self.platform = platform
        self.port = port
        self.mac = mac
        self.identity = identity
        self.firmware = firmware
    }
}

public struct ReportContext {
    public var commit: String
    public var libraryVersion: String
    public var abi: UInt32
    public var bench: String
    /// The host's operating system and version, never its name. The operator is always empty (hil/SPEC.md).
    public var os: String
    public var created: Date
    public var durationS: Int

    public init(
        commit: String, libraryVersion: String, abi: UInt32, bench: String, os: String, created: Date,
        durationS: Int
    ) {
        self.commit = commit
        self.libraryVersion = libraryVersion
        self.abi = abi
        self.bench = bench
        self.os = os
        self.created = created
        self.durationS = durationS
    }
}

public func reportObject(_ c: ReportContext, units: [UnitRecord], results: Results) -> [String: Any] {
    let iso = ISO8601DateFormatter()
    func orNull(_ s: String?) -> Any { s ?? NSNull() }
    return [
        "schema": "shimmer-logandstream-hil-report/1",
        "kind": "automated",
        "binding": "swift",
        "subject": "shimmer-logandstream",
        "commit": c.commit,
        "library": ["version": c.libraryVersion, "abi": Int(c.abi), "binding": "swift"] as [String: Any],
        "os": c.os,
        "bench": c.bench,
        "operator": "",
        "created": iso.string(from: c.created),
        "duration_s": c.durationS,
        "units": units.map { u -> [String: Any] in
            [
                "name": u.name, "platform": u.platform, "port": u.port, "mac": orNull(u.mac),
                "transports": ["classic"], "identity": orNull(u.identity), "firmware": orNull(u.firmware),
            ]
        },
        "results": results.items.keys.sorted().map { id -> [String: Any] in
            let r = results.items[id]!
            return [
                "id": id, "status": r.status.rawValue, "runs": r.runs,
                "note": String(r.notes.joined(separator: "; ").prefix(2000)),
            ]
        },
    ]
}

public func reportJSON(_ c: ReportContext, units: [UnitRecord], results: Results) throws -> Data {
    var json = try JSONSerialization.data(
        withJSONObject: reportObject(c, units: units, results: results), options: [.prettyPrinted, .sortedKeys])
    json.append(0x0A)
    return json
}

/// The report's folder under hil/out: `<time>-swift-classic`.
public func outDirectoryName(started: Date) -> String {
    let stamp = DateFormatter()
    stamp.locale = Locale(identifier: "en_US_POSIX")
    stamp.dateFormat = "yyyyMMdd-HHmmss"
    return "\(stamp.string(from: started))-swift-classic"
}
