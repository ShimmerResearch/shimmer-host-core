// The runner's arguments, and which items a run makes: the routine items always, the InfoMem write
// only with --write, the ten-minute stream only with --long, and the rest reported not_covered,
// with why.

import Foundation

public let usage = """
    usage: shimmer-hil-classic [--items a,b] [--write] [--long] [--bench name] [--out dir] PORT[:ACCEL_TOL] ...
      PORT       the serial port macOS made for a paired unit, e.g. /dev/cu.Shimmer3R-86F8
      ACCEL_TOL  the unit's accel_tolerance_ms2 (default 1), for one holding only its default calibration
      --items    only these items (comma-separated)
      --write    also config.sampling_rate: writes InfoMem, verifies on a fresh link, restores
      --long     also stream.rollover: ten minutes of streaming
      --bench    the bench's name in the report (default "unnamed")
      --out      where report.json goes (default hil/out/<time>-swift-classic)
    """

public struct UsageError: Error, CustomStringConvertible, Equatable {
    public var description: String
    public init(_ description: String) { self.description = description }
}

/// One unit: the serial port macOS made for it, the name that port carries, its platform as that
/// name says (the handshake's hardware version overrides it once known), and its accel tolerance.
/// Not `Unit`, which is Foundation's.
public struct HilUnit: Equatable {
    public var port: String
    public var name: String
    public var platform: String
    public var accelToleranceMs2: Double

    /// From `PORT[:ACCEL_TOL]`.
    public init(spec: String) throws {
        let parts = spec.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false).map(String.init)
        guard parts[0].hasPrefix("/dev/"), parts[0].count > 5 else {
            throw UsageError("\(spec): a unit is its serial port, e.g. /dev/cu.Shimmer3R-86F8")
        }
        port = parts[0]
        var name = String(parts[0].dropFirst(5))
        for prefix in ["cu.", "tty."] where name.hasPrefix(prefix) {
            name = String(name.dropFirst(prefix.count))
        }
        self.name = name
        platform = name.hasPrefix("Shimmer3R") ? "shimmer3r" : "shimmer3"
        if parts.count > 1 {
            guard let tolerance = Double(parts[1]), tolerance > 0 else {
                throw UsageError("\(spec): the accel tolerance after the colon must be a positive number")
            }
            accelToleranceMs2 = tolerance
        } else {
            accelToleranceMs2 = 1
        }
    }
}

public struct Options: Equatable {
    public var units: [HilUnit] = []
    public var items: Set<String>?
    public var write = false
    public var long = false
    public var bench = "unnamed"
    public var out: String?

    public init() {}
}

public func parseOptions(_ arguments: [String]) throws -> Options {
    var o = Options()
    var rest = arguments[...]
    func value(_ flag: String) throws -> String {
        guard let v = rest.popFirst(), !v.hasPrefix("--") else { throw UsageError("\(flag) needs a value") }
        return v
    }
    while let a = rest.popFirst() {
        switch a {
        case "--items":
            let ids = try value(a).split(separator: ",").map(String.init)
            for id in ids where !catalogue.contains(where: { $0.id == id }) {
                throw UsageError("no item \(id); the items are \(catalogue.map { $0.id }.joined(separator: ", "))")
            }
            o.items = Set(ids)
        case "--write":
            o.write = true
        case "--long":
            o.long = true
        case "--bench":
            o.bench = try value(a)
        case "--out":
            o.out = try value(a)
        default:
            if a.hasPrefix("--") {
                throw UsageError("unknown option \(a)")
            }
            o.units.append(try HilUnit(spec: a))
        }
    }
    guard !o.units.isEmpty else {
        throw UsageError("name at least one unit by its serial port")
    }
    return o
}

// MARK: The items

/// When an item runs.
public enum Gate: Equatable {
    /// Every run: short, and changes nothing on a unit.
    case quick
    /// Only with --write: it writes InfoMem.
    case write
    /// Only with --long: it takes minutes.
    case long
    /// Not in this runner yet; why.
    case notPorted(String)
}

/// Every item of the Python suite (hil/README.md), in the order this runner makes them.
public let catalogue: [(id: String, gate: Gate)] = [
    ("smoke.quick", .quick),
    ("stream.rest", .quick),
    ("classic.idle_start", .quick),
    ("link.start_on_connected", .quick),
    ("stream.in_stream", .quick),
    ("link.data_rate", .quick),
    ("link.reconnect_loop", .quick),
    ("config.sampling_rate", .write),
    ("stream.rollover", .long),
    ("stream.in_stream_overlap", .notPorted("not yet in the Swift Classic runner")),
    ("soak.config_sessions", .notPorted("the opt-in soak is not in the Swift Classic runner")),
]

public enum Planned: Equatable {
    case run
    case notCovered(String)
}

/// What a run does with each item: every item, or only those named with --items.
public func plan(_ o: Options) -> [(id: String, planned: Planned)] {
    catalogue.filter { o.items?.contains($0.id) ?? true }.map { item -> (id: String, planned: Planned) in
        switch item.gate {
        case .quick:
            return (item.id, .run)
        case .write:
            return (item.id, o.write ? .run : .notCovered("writes InfoMem: an opt-in, with --write"))
        case .long:
            return (item.id, o.long ? .run : .notCovered("ten minutes: an opt-in, with --long"))
        case .notPorted(let why):
            return (item.id, .notCovered(why))
        }
    }
}
