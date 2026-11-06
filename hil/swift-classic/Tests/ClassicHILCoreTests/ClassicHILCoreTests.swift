// The runner's offline parts: its arguments, which items a run makes, the checks' arithmetic (as
// hil/test_checks.py holds the Python suite's) and the report. No port is opened.

import Foundation
import Testing

@testable import ClassicHILCore

@Suite struct OptionsTests {
    @Test func aUnitIsItsPortAndTakesItsNameAndPlatformFromIt() throws {
        let o = try parseOptions(["/dev/cu.Shimmer3R-86F8", "/dev/cu.Shimmer3-3E36:2"])
        #expect(o.units.map(\.name) == ["Shimmer3R-86F8", "Shimmer3-3E36"])
        #expect(o.units.map(\.platform) == ["shimmer3r", "shimmer3"])
        #expect(o.units.map(\.port) == ["/dev/cu.Shimmer3R-86F8", "/dev/cu.Shimmer3-3E36"])
        #expect(o.units.map(\.accelToleranceMs2) == [1, 2])
        #expect(!o.write && !o.long && o.items == nil && o.bench == "unnamed" && o.out == nil)
    }

    @Test func theFlags() throws {
        let o = try parseOptions([
            "--write", "--long", "--items", "stream.rest,classic.idle_start", "--bench", "bench-a", "--out", "x",
            "/dev/tty.Shimmer3-3E36",
        ])
        #expect(o.write && o.long)
        #expect(o.items == ["stream.rest", "classic.idle_start"])
        #expect(o.bench == "bench-a" && o.out == "x")
        #expect(o.units[0].name == "Shimmer3-3E36")
    }

    @Test func whatItRefuses() {
        for args in [
            [], ["--write"], ["/dev/cu.Shimmer3-3E36", "--fast"], ["--items", "stream.nothing", "/dev/cu.Shimmer3-3E36"],
            ["--items"], ["--items", "--write", "/dev/cu.Shimmer3-3E36"], ["Shimmer3-3E36"], ["/dev/"],
            ["/dev/cu.Shimmer3-3E36:x"], ["/dev/cu.Shimmer3-3E36:0"],
        ] {
            #expect(throws: UsageError.self, "\(args)") { try parseOptions(args) }
        }
    }
}

@Suite struct PlanTests {
    func planned(_ args: [String]) throws -> [String: Planned] {
        Dictionary(uniqueKeysWithValues: plan(try parseOptions(args + ["/dev/cu.Shimmer3R-86F8"])).map { ($0.id, $0.planned) })
    }

    @Test func theRoutineRunMakesTheQuickItemsAndWritesNothing() throws {
        let p = try planned([])
        for id in [
            "smoke.quick", "stream.rest", "classic.idle_start", "link.start_on_connected", "stream.in_stream",
            "link.data_rate", "link.reconnect_loop",
        ] {
            #expect(p[id] == .run, "\(id)")
        }
        guard case .notCovered(let write) = p["config.sampling_rate"], case .notCovered(let long) = p["stream.rollover"]
        else {
            Issue.record("the opt-ins ran without their flags")
            return
        }
        #expect(write.contains("--write") && long.contains("--long"))
        if case .run = p["stream.in_stream_overlap"] { Issue.record("overlap is not ported") }
        if case .run = p["soak.config_sessions"] { Issue.record("the soak is not ported") }
        #expect(p.count == catalogue.count)
    }

    @Test func theOptInsRunWithTheirFlags() throws {
        let p = try planned(["--write", "--long"])
        #expect(p["config.sampling_rate"] == .run && p["stream.rollover"] == .run)
    }

    @Test func itemsNarrowTheRunButDoNotOpenTheWrite() throws {
        #expect(try planned(["--items", "stream.rest"]) == ["stream.rest": .run])
        let p = try planned(["--items", "config.sampling_rate"])
        #expect(p.count == 1)
        if case .run = p["config.sampling_rate"] { Issue.record("an InfoMem write without --write") }
        #expect(try planned(["--items", "config.sampling_rate", "--write"]) == ["config.sampling_rate": .run])
    }

    @Test func itemOrderIsTheCatalogues() throws {
        let ids = plan(try parseOptions(["/dev/cu.Shimmer3R-86F8"])).map { $0.id }
        #expect(ids == catalogue.map { $0.id })
    }
}

@Suite struct ChecksTests {
    /// `count` samples at 51.2 Hz (640 ticks), arriving on time, from `start` ticks.
    func stream(count: Int, start: Double = 1000, rate: Double = 51.2) -> SampleStream {
        var s = SampleStream(rateHz: rate)
        let period = (ticksHz / rate).rounded()
        for i in 0..<count {
            s.ticks.append((start + Double(i) * period).truncatingRemainder(dividingBy: timestampModulus))
            s.arrived.append(Double(i) / rate)
            s.calibratedMs.append(Double(i) * period * 1000 / ticksHz)
            s.accel.append((0, 0, 9.81))
        }
        return s
    }

    @Test func theEffectiveRate() {
        #expect(effectiveRateHz("shimmer3", 51.2) == 51.2)
        #expect(effectiveRateHz("shimmer3r", 51.2) == 51.2)
        // 25 Hz divides to 1311 ticks, odd: a Shimmer3R samples every 1310 (DEV-1238).
        #expect(effectiveRateHz("shimmer3", 25) == ticksHz / 1311)
        #expect(effectiveRateHz("shimmer3r", 25) == ticksHz / 1310)
    }

    @Test func aCleanStreamPasses() {
        let f = figures(stream(count: 512), "shimmer3r")
        #expect(f.samples == 512 && f.missing == 0 && f.repeated == 0)
        #expect(abs(f.measuredHz - 51.2) < 1e-9)
        #expect(abs(f.longestSilenceS - 1 / 51.2) < 1e-9)
        #expect(abs(f.accelMs2! - 9.81) < 1e-9)
        #expect(failures(f).isEmpty)
    }

    @Test func gapsAndRepeatsAreCountedByTheUnitsTimestamps() {
        var s = stream(count: 200)
        s.ticks.removeSubrange(50..<53)
        s.arrived.removeSubrange(50..<53)
        s.ticks.insert(s.ticks[99], at: 100)
        s.arrived.insert(s.arrived[99], at: 100)
        let f = figures(s, "shimmer3")
        #expect(f.missing == 3 && f.repeated == 1)
        let problems = failures(f)
        #expect(problems.contains { $0.hasPrefix("3 samples missing") })
        #expect(problems.contains { $0.hasPrefix("a timestamp repeated 1") })
        // A smoke's 20 % allows the loss, not the repeat.
        #expect(failures(f, maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: nil).count == 1)
    }

    @Test func theCounterWrapIsNoGap() {
        let s = stream(count: 100, start: timestampModulus - 640 * 10 + 100)
        let f = figures(s, "shimmer3")
        #expect(f.missing == 0)
        #expect(wraps(s.ticks) == 1)
        #expect(timelineFaults(s).isEmpty)
    }

    @Test func silenceRateAndAccelFail() {
        var s = stream(count: 100)
        s.arrived[60] += 1.5
        for i in 61..<100 { s.arrived[i] += 1.5 }
        s.accel = s.accel.map { _ in (0, 0, 12) }
        let problems = failures(figures(s, "shimmer3"))
        #expect(problems.contains { $0.hasPrefix("the stream went silent for 1.5") })
        #expect(problems.contains { $0.hasPrefix("accel at rest is 12.00") })
        #expect(failures(figures(s, "shimmer3"), accelToleranceMs2: nil).count == 1)
        // Configured at 51.2 Hz, sampling at 102.4: the rate is off.
        var fast = stream(count: 100, rate: 102.4)
        fast.rateHz = 51.2
        #expect(failures(figures(fast, "shimmer3")).contains { $0.hasPrefix("the rate is 102.400 Hz") })
    }

    @Test func tooFewSamples() {
        #expect(failures(figures(stream(count: 1), "shimmer3")) == ["only 1 sample(s) arrived"])
    }

    @Test func theTimelineMustStepAsTheTicksDo() {
        var s = stream(count: 20)
        for i in 10..<20 { s.calibratedMs[i] += 512_000 }  // a wrong unwrap's 512 s leap
        #expect(timelineFaults(s) == ["sample 10: the timeline stepped 512019.531 ms where the ticks stepped 19.531 ms"])
        var unstamped = stream(count: 20)
        unstamped.ticks[5] = 0
        unstamped.calibratedMs[5] = unstamped.calibratedMs[4]
        #expect(timelineFaults(unstamped).isEmpty)
        var many = stream(count: 20)
        for i in stride(from: 1, to: 20, by: 2) { many.calibratedMs[i] += 5 }
        let faults = timelineFaults(many)
        #expect(faults.count == 4 && faults[3] == "and 16 more")
    }
}

@Suite struct ReportTests {
    @Test func anItemIsTheWorstOfItsRuns() {
        var r = Results()
        r.record("stream.rest", .pass, "a")
        r.record("stream.rest", .fail, "b")
        r.record("stream.rest", .pass, "c")
        r.record("config.sampling_rate", .notCovered, "d")
        r.record("config.sampling_rate", .pass, "e")
        #expect(r.items["stream.rest"] == ItemResult(status: .fail, notes: ["a", "b", "c"], runs: 3))
        #expect(r.items["config.sampling_rate"]?.status == .notCovered)
        #expect(r.anyFailed)
    }

    @Test func theReportIsThePythonSuitesFormat() throws {
        var r = Results()
        r.record("stream.rest", .pass, String(repeating: "x", count: 1500))
        r.record("stream.rest", .pass, String(repeating: "y", count: 1500))
        r.record("classic.idle_start", .fail, "took 1800 ms")
        let c = ReportContext(
            commit: "abc+dirty", libraryVersion: "0.1.0", abi: 19, bench: "bench-a", os: "macOS Version 26.1 (Build 25B78)",
            created: Date(timeIntervalSince1970: 0), durationS: 42)
        let units = [
            UnitRecord(name: "Shimmer3R-86F8", platform: "shimmer3r", port: "/dev/cu.Shimmer3R-86F8", mac: "EC06D80D86F8"),
            UnitRecord(name: "Shimmer3-3E36", platform: "shimmer3", port: "/dev/cu.Shimmer3-3E36"),
        ]
        let data = try reportJSON(c, units: units, results: r)
        #expect(data.last == 0x0A)
        let json = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(json["schema"] as? String == "shimmer-logandstream-hil-report/1")
        #expect(json["kind"] as? String == "automated")
        #expect(json["subject"] as? String == "shimmer-logandstream")
        #expect(json["binding"] as? String == "swift")
        #expect(json["os"] as? String == "macOS Version 26.1 (Build 25B78)")
        #expect(json["operator"] as? String == "")
        #expect(json["commit"] as? String == "abc+dirty")
        #expect(json["created"] as? String == "1970-01-01T00:00:00Z")
        #expect(json["duration_s"] as? Int == 42)
        let library = try #require(json["library"] as? [String: Any])
        #expect(library["binding"] as? String == "swift" && library["abi"] as? Int == 19)
        let u = try #require(json["units"] as? [[String: Any]])
        #expect(u.count == 2 && u[0]["transports"] as? [String] == ["classic"])
        #expect(u[0]["mac"] as? String == "EC06D80D86F8" && u[1]["mac"] is NSNull && u[1]["identity"] is NSNull)
        let results = try #require(json["results"] as? [[String: Any]])
        #expect(results.map { $0["id"] as? String } == ["classic.idle_start", "stream.rest"])
        #expect(results[0]["status"] as? String == "fail" && results[1]["status"] as? String == "pass")
        #expect(results[1]["runs"] as? Int == 2 && (results[1]["note"] as? String)?.count == 2000)
    }

    @Test func notCoveredIsWrittenAsThePythonSuiteWritesIt() {
        #expect(Status.notCovered.rawValue == "not_covered")
    }

    @Test func theReportsFolder() {
        let name = outDirectoryName(started: Date())
        #expect(name.hasSuffix("-swift-classic") && name.count == "yyyyMMdd-HHmmss-swift-classic".count)
    }
}
