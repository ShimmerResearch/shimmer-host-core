// shimmer-hil-classic: the HIL suite (hil/README.md) through the Swift binding's
// LogAndStreamProtocol, over Bluetooth Classic on macOS, on real Shimmer3 and Shimmer3R units. The
// routine run is short and writes nothing; --write and --long opt in to the InfoMem write and the
// ten-minute stream. The report is the Python suite's format, in
// hil/out/<time>-swift-classic/report.json.
//
//     swift run -c release shimmer-hil-classic /dev/cu.Shimmer3R-86F8 /dev/cu.Shimmer3-3E36:2
//     swift run -c release shimmer-hil-classic --items stream.rest,classic.idle_start /dev/cu.Shimmer3R-86F8
//
// Nothing here opens a port until it is run with a unit's port named.

import ClassicHILCore
import Foundation
import ShimmerLogAndStream

setvbuf(stdout, nil, _IOLBF, 0)  // each line as it comes, also into a pipe

let options: Options = {
    do {
        return try parseOptions(Array(CommandLine.arguments.dropFirst()))
    } catch {
        fputs("\(error)\n\(usage)\n", stderr)
        exit(2)
    }
}()

let started = Date()
let bench = Bench(options.units)
var results = Results()
var linked = false
print("shimmer-logandstream \(libraryVersion()) (ABI \(libraryAbiVersion())), Swift binding, Bluetooth Classic")

for unit in options.units {
    for (id, planned) in plan(options) {
        switch planned {
        case .notCovered(let why):
            let note = "\(unit.name) classic: \(why)"
            print("\n\(id) on \(unit.name)\n  NOT_COVERED: \(note)")
            results.record(id, .notCovered, note)
            continue
        case .run:
            break
        }
        if linked {
            Thread.sleep(forTimeInterval: settleS)  // a unit takes a moment to accept the next link
        }
        linked = true
        print("\n\(id) on \(unit.name)")
        var log: [String] = []
        let say = { (line: String) in
            log.append(line)
            print("  \(line)")
        }
        let status: Status
        let note: String
        do {
            let problems = try itemRuns[id]!(bench, unit, say)
            status = problems.isEmpty ? .pass : .fail
            note = "\(unit.name) classic: " + (problems.isEmpty ? (log.last ?? "") : problems.joined(separator: "; "))
        } catch {
            status = .fail
            note = "\(unit.name) classic: \(error)"
        }
        print("  \(status.rawValue.uppercased()): \(note)")
        results.record(id, status, note)
    }
}

// MARK: The report, in the Python suite's format

let context = ReportContext(
    commit: commit(), libraryVersion: libraryVersion(), abi: libraryAbiVersion(), bench: options.bench,
    os: "macOS \(ProcessInfo.processInfo.operatingSystemVersionString)", created: Date(),
    durationS: Int(Date().timeIntervalSince(started).rounded()))
let units = options.units.map { bench.records[$0.name]! }
let out = options.out.map { URL(fileURLWithPath: $0) }
    ?? repository.appendingPathComponent("hil/out/\(outDirectoryName(started: started))")
do {
    try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
    try reportJSON(context, units: units, results: results).write(to: out.appendingPathComponent("report.json"))
} catch {
    fputs("FAIL: the report was not written: \(error)\n", stderr)
    exit(1)
}

print("")
for id in results.items.keys.sorted() {
    let r = results.items[id]!
    print("\(r.status.rawValue.uppercased().padding(toLength: 12, withPad: " ", startingAt: 0)) \(id) (\(r.runs) run(s))")
}
print("report: \(out.appendingPathComponent("report.json").path)")
exit(results.anyFailed ? 1 : 0)
