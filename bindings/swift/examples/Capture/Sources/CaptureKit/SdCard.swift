// A Shimmer3R's SD card over Bluetooth in Shimmer Capture (bindings/CAPTURE.md): the card's folders
// and free space; the files ticked downloaded into a folder, under Consensys' backup layout or as
// the card lays them out, with progress, abort and resume; each verified, and the verified deleted
// from the card with the folders they leave empty. The files the firmware writes beside a data file
// (events/, audio/) go with their session: downloaded after it with the layout off, left on the card
// and counted with it on. The library does the transfer and pairs the files; this does the folders
// and the files.

import Combine
import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

/// A file to download, with its size on the card.
public struct SdFile: Equatable, Sendable {
    public var path: String
    public var size: UInt64
    /// A file written beside a data file (an event file, a WAV, a fingerprint file), verified by the
    /// library's parser for its kind instead of `SdDataFile`.
    public var companion = false
}

/// A download: the device's MAC, where it goes, its files, those done and those verified (in
/// order). Kept after it ends, to resume and to delete from.
public struct SdRun: Sendable {
    public var mac: String?
    public var folder: URL
    /// The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss.
    public var stamp: String
    public var consensys: Bool
    public var files: [SdFile]
    public var done: Set<String> = []
    public var verified: [String] = []
    /// With Consensys backup layout on, the files written beside the data files it took that it
    /// left on the card.
    public var companionsLeft = 0
    /// The companion folders the card refused to list for a reason other than "not found": their
    /// sessions have none of that kind in this download.
    public var unlisted: [String] = []

    public var finished: Bool { done.count == files.count }
}

/// The download under way, for the progress bar.
public struct SdProgress: Sendable {
    public var index = 0
    public var count = 0
    public var path = ""
    public var total: UInt64 = 0
    public var done: UInt64 = 0
    /// Held already when it started: not counted in the rate.
    public var resumedFrom: UInt64 = 0
    public var started = monotonicSeconds()

    public var bytesPerSecond: Double {
        let s = monotonicSeconds() - started
        return s > 0 ? Double(done - min(done, resumedFrom)) / s : 0
    }

    public var secondsLeft: Double {
        bytesPerSecond > 0 ? Double(total - min(total, done)) / bytesPerSecond : .nan
    }
}

/// The bytes a download has written so far, counted on the session's queue and read by the window.
private final class Counter: @unchecked Sendable {
    private let lock = NSLock()
    private var value: UInt64 = 0
    func set(_ v: UInt64) { lock.lock(); value = v; lock.unlock() }
    func get() -> UInt64 { lock.lock(); defer { lock.unlock() }; return value }
}

@MainActor
public final class SdCard: ObservableObject {
    /// The free and total KiB; nil until read.
    @Published public private(set) var free: [Double]?
    /// Each folder listed, by its path ("/" the root).
    @Published public private(set) var folders: [String: [SdEntry]] = [:]
    /// The folder shown.
    @Published public private(set) var at = "/"
    /// The paths ticked in it.
    @Published public var selected: Set<String> = []
    /// Settable inside the module, for its tests.
    @Published public internal(set) var run: SdRun?
    @Published public private(set) var progress: SdProgress?
    @Published public private(set) var busy = false
    /// Consensys' backup layout: `<stamp>/<MAC>/<the card's path>`.
    @Published public var consensys = true

    public private(set) var session: DeviceSession

    public init(session: DeviceSession) {
        self.session = session
    }

    /// The device's session now: a new one (a reconnection) reads the card afresh, and keeps the
    /// download, to resume.
    public func attach(_ session: DeviceSession) {
        guard session !== self.session else { return }
        self.session = session
        free = nil
        folders = [:]
        at = "/"
        selected = []
    }

    public var entries: [SdEntry] { folders[at] ?? [] }
    public var resumable: Bool { run.map { !$0.finished && $0.mac == session.figures().macAddress } ?? false }

    public nonisolated static func child(_ dir: String, _ name: String) -> String { dir == "/" ? name : "\(dir)/\(name)" }
    public nonisolated static func parent(_ path: String) -> String {
        path.lastIndex(of: "/").map { String(path[..<$0]) } ?? "/"
    }

    /// This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01.
    public nonisolated static func importStamp(_ date: Date = Date()) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd_HH.mm.ss"
        return f.string(from: date)
    }

    // MARK: Reading the card

    /// The free space and the card's root. What failed, or nil.
    public func open() async -> String? {
        await working {
            let space = await session.sd { try $0.sdFreeSpace() }
            guard space.complete else { return space.message }
            free = space.figures
            folders = [:]
            at = "/"
            selected = []
            return await list("/")?.message
        }
    }

    /// Shows a folder, listing it the first time. What failed, or nil.
    public func openFolder(_ path: String) async -> String? {
        if folders[path] != nil {
            at = path
            selected = []
            return nil
        }
        return await working {
            if let refused = await list(path) { return refused.message }
            at = path
            selected = []
            return nil
        }
    }

    /// Every entry of a folder, 16 at a time. The result that refused it, or nil.
    private func list(_ path: String) async -> SdResult? {
        var entries: [SdEntry] = []
        while true {
            let start = UInt16(clamping: entries.count)
            let r = await session.sd { try $0.sdListDirectory(path, start: start) }
            guard r.complete else { return r }
            entries += r.entries
            if r.figures.count < 2 || r.figures[1] != 1 || r.entries.isEmpty { break }
        }
        folders[path] = entries
        return nil
    }

    // MARK: Downloading

    /// The files ticked, folders walked (listing what has not been listed), downloaded into
    /// `folder`. Before any is downloaded, the companion folders of the sessions they are taken from
    /// are listed; with Consensys backup layout off each data file brings its companions, and with it
    /// on they are counted and left on the card. What failed, or nil.
    public func download(into folder: URL) async -> String? {
        let layout = consensys
        let picked = await working { () -> Result<SdRun, SdProblem> in
            var files: [SdFile] = []
            for e in entries where selected.contains(Self.child(at, e.name)) && !e.nameTruncated {
                let path = Self.child(at, e.name)
                if e.directory {
                    if let refused = await walk(path, into: &files) { return .failure(SdProblem(refused.message)) }
                } else {
                    files.append(SdFile(path: path, size: e.size))
                }
            }
            if files.isEmpty { return .failure(SdProblem("nothing ticked to download")) }
            let ticked = sdTicked(files, consensys: layout) { self.session.sdDataPathForCompanion($0) != nil }
            if ticked.isEmpty {
                return .failure(SdProblem("with Consensys backup layout, the files written beside a data file stay on the card"))
            }
            let kinds = companionKinds()
            let unlisted = await listCompanions(of: ticked, kinds: kinds)
            var taken: [SdFile] = []
            var left = 0
            for f in ticked where !taken.contains(where: { $0.path == f.path }) {
                taken.append(f)
                let companions = self.companions(of: f, kinds: kinds)
                if layout {
                    left += companions.count
                } else {
                    let notTaken = companions.filter { c in !taken.contains { $0.path == c.path } }
                    taken += notTaken
                }
            }
            return .success(SdRun(
                mac: session.figures().macAddress, folder: folder, stamp: Self.importStamp(), consensys: layout,
                files: taken, companionsLeft: left, unlisted: unlisted))
        }
        switch picked {
        case .failure(let problem): return problem.message
        case .success(let r):
            run = r
            session.note(.info, "downloading \(r.files.count) file(s), \(byteCount(r.files.reduce(0) { $0 + $1.size }))"
                + (r.consensys ? ", leaving \(r.companionsLeft) companion file(s) on the card" : ""))
            return await resume()
        }
    }

    /// The kinds of file written beside a data file that the device has, in the library's order: the
    /// event file where its probe said it has the event markers, the WAV and the fingerprint file
    /// where it said it records audio; none where it was not asked.
    private func companionKinds() -> [SdCompanionKind] {
        let f = session.figures()
        return SdCompanionKind.all.filter {
            ($0.name == "events" && f.eventChannel == true) || ($0.name == "audio" && f.audio == true)
        }
    }

    /// Lists the folder of each session a file under data/ is taken from, under each kind's root, as
    /// a folder is (once): the sessions in the order their first files come, and for each the kinds in
    /// the library's order. A listing refused as not found (FatFs 4 or 5) means that session has none
    /// of that kind; any other refusal is returned, and that session has none of that kind in this
    /// download.
    private func listCompanions(of files: [SdFile], kinds: [SdCompanionKind]) async -> [String] {
        var sessions: [String] = []
        for f in files where f.path.hasPrefix("data/") {
            let dir = Self.parent(f.path)
            if !sessions.contains(dir) { sessions.append(dir) }
        }
        var refusals: [String] = []
        for dir in sessions {
            for kind in kinds {
                guard let companions = session.sdCompanionPath(dir, kind: kind.index), folders[companions] == nil,
                    let refused = await list(companions)
                else { continue }
                if refused.status != 4 && refused.status != 5 {
                    refusals.append(refused.message)
                    session.note(.warning, "\(companions): not listed, so its files stay (\(refused.message))")
                }
            }
        }
        return refusals
    }

    /// A data file's companions, of the kinds given, in the library's order of kinds and extensions
    /// (the event file; the WAV, then the fingerprint file), where its session's listing has them.
    private func companions(of file: SdFile, kinds: [SdCompanionKind]) -> [SdFile] {
        guard file.path.hasPrefix("data/") else { return [] }
        var out: [SdFile] = []
        for kind in kinds {
            let extensions: [Int?] = kind.extensions.isEmpty ? [nil] : kind.extensions.indices.map { Optional($0) }
            for e in extensions {
                guard let path = session.sdCompanionPath(file.path, kind: kind.index, fileExtension: e) else { continue }
                let dir = Self.parent(path)
                if let entry = folders[dir]?.first(where: { !$0.directory && Self.child(dir, $0.name) == path }) {
                    out.append(SdFile(path: path, size: entry.size, companion: true))
                }
            }
        }
        return out
    }

    /// The files under a folder, listing what has not been listed. The result that refused a
    /// listing, or nil.
    private func walk(_ dir: String, into files: inout [SdFile]) async -> SdResult? {
        if folders[dir] == nil, let refused = await list(dir) { return refused }
        for e in folders[dir] ?? [] where !e.nameTruncated {
            let path = Self.child(dir, e.name)
            if e.directory {
                if let problem = await walk(path, into: &files) { return problem }
            } else {
                files.append(SdFile(path: path, size: e.size))
            }
        }
        return nil
    }

    /// Carries on with the download: a file already whole in the folder is not read again, one part
    /// held resumes from its size. Stops at the first that does not finish (aborted, the card lost).
    /// What failed, or nil.
    public func resume() async -> String? {
        guard var r = run else { return "nothing to resume" }
        return await working {
            let counter = Counter()
            var p = SdProgress(count: r.files.count, total: r.files.reduce(0) { $0 + $1.size })
            progress = p
            let ticker = Task { @MainActor [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(nanoseconds: 250_000_000)
                    self?.progress?.done = counter.get()
                }
            }
            defer {
                ticker.cancel()
                progress = nil
            }
            for (index, f) in r.files.enumerated() {
                p.index = index
                p.path = f.path
                progress = p
                if r.done.contains(f.path) {
                    p.done += f.size
                    counter.set(p.done)
                    continue
                }
                // The library's backup path is empty for a card path that would leave the folder: it
                // is asked in both layouts, as the library's word on the path. Then the file itself
                // must lie inside the folder. Both before anything is made on disk.
                let accepted = session.sdBackupPath(f.path, importStamp: r.stamp)
                let target = r.consensys ? accepted : f.path
                guard !accepted.isEmpty, let url = sdFileInside(r.folder, target) else {
                    return "SD card: \(f.path): not downloaded: it would be written outside \(r.folder.path)"
                }
                do {
                    try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                } catch {
                    return "\(url.deletingLastPathComponent().path): \(error.localizedDescription)"
                }
                let held = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? UInt64) ?? nil
                let offset = held.map { $0 <= f.size ? $0 : 0 } ?? 0
                let base = p.done
                p.done += offset
                p.resumedFrom += offset
                counter.set(p.done)
                progress = p
                if offset < f.size {
                    if held == nil || offset == 0 { FileManager.default.createFile(atPath: url.path, contents: nil) }
                    let handle: FileHandle
                    do {
                        handle = try FileHandle(forWritingTo: url)
                        try handle.truncate(atOffset: offset)
                    } catch {
                        return "\(target): \(error.localizedDescription)"
                    }
                    let failed = Counter()
                    let result = await session.sd({ try $0.sdDownload(f.path, offset: offset) }) { at, bytes in
                        do {
                            try handle.seek(toOffset: at)
                            try handle.write(contentsOf: bytes)
                        } catch {
                            failed.set(1)
                        }
                        counter.set(base + at + UInt64(bytes.count))
                    }
                    try? handle.close()
                    guard result.complete else { return result.message }
                    if failed.get() != 0 { return "\(target): a write to the file failed" }
                } else {
                    session.note(.info, "\(f.path): already whole in the folder")
                }
                r.done.insert(f.path)
                if let why = Self.unverified(url, size: f.size, companion: f.companion) {
                    session.note(.warning, "\(f.path): not verified, so not to be deleted (\(why))")
                } else {
                    r.verified.append(f.path)
                    session.note(.info, "\(f.path): verified, \(byteCount(f.size))")
                }
                run = r
                p.done = base + f.size
                counter.set(p.done)
            }
            session.note(.info, "downloaded \(r.done.count) file(s), \(r.verified.count) verified, into "
                + (r.consensys ? r.folder.appendingPathComponent(r.stamp).path : r.folder.path))
            return nil
        }
    }

    /// Stops the download under way.
    public func abort() {
        session.note(.info, "aborting the download")
        session.sdAbort()
    }

    /// A file downloaded whole and read by the library as a logged file: its header parses, its
    /// records decode; a companion read instead by the library's parser for its kind (the WAV by
    /// its header, with its length). Why not, or nil if it is.
    public nonisolated static func unverified(_ url: URL, size: UInt64, companion: Bool = false) -> String? {
        guard let data = try? Data(contentsOf: url) else { return "it cannot be read back" }
        if UInt64(data.count) != size { return "\(data.count) bytes where the card has \(size)" }
        if companion {
            do {
                _ = try CompanionFile(name: url.lastPathComponent).read(data)
            } catch ShimmerLibraryError.refused(let why) {
                return why
            } catch {
                return "\(error)"
            }
            return nil
        }
        let reader = SdDataFile()
        do {
            _ = try reader.receive(data)
            _ = try reader.finish()
        } catch {
            return "\(error)"
        }
        return reader.records > 0 ? nil : "no records"
    }

    // MARK: Deleting

    /// Deletes the verified files from the card, in the order they were downloaded, then the folders
    /// they leave empty, deepest first, inside data/ and, where the device has them, events/ and
    /// audio/ (the firmware deletes nothing else); at one depth in the order their files were
    /// downloaded, so a session's folder under data/ before its companions'. A folder not listed
    /// here is left alone, and the card refuses one that is not empty. What failed, or nil.
    public func deleteVerified() async -> String? {
        guard var r = run, !r.verified.isEmpty else { return "nothing verified to delete" }
        let roots = ["data/"] + companionKinds().map { $0.name + "/" }
        return await working {
            var problem: String?
            var emptied: [String] = []
            for path in r.verified {
                let result = await session.sd { try $0.sdDelete(path) }
                guard result.complete else {
                    problem = problem ?? result.message
                    continue
                }
                r.verified.removeAll { $0 == path }
                let dir = Self.parent(path)
                folders[dir]?.removeAll { Self.child(dir, $0.name) == path }
                if !emptied.contains(dir) { emptied.append(dir) }
            }
            run = r
            let depth = { (p: String) in p.split(separator: "/").count }
            // max(by:) takes the first of the deepest: the order the folders were emptied in.
            while let dir = emptied.max(by: { depth($0) < depth($1) }) {
                emptied.removeAll { $0 == dir }
                guard roots.contains(where: { dir.hasPrefix($0) }), folders[dir]?.isEmpty == true else { continue }
                let result = await session.sd { try $0.sdDelete(dir) }
                guard result.complete else {
                    problem = problem ?? result.message
                    continue
                }
                folders[dir] = nil
                let parent = Self.parent(dir)
                folders[parent]?.removeAll { Self.child(parent, $0.name) == dir }
                if !emptied.contains(parent) { emptied.append(parent) }
            }
            while at != "/", folders[at] == nil { at = Self.parent(at) }
            selected = []
            return problem
        }
    }

    /// Runs `body` as the view's one step at a time.
    private func working<T>(_ body: () async -> T) async -> T {
        busy = true
        defer { busy = false }
        return await body()
    }
}

private struct SdProblem: Error {
    var message: String
    init(_ message: String) { self.message = message }
}

/// Bytes as the app shows them: 512 B, 2.9 KB, 1.4 MB, 14.84 GB.
/// The file `relative` (a path on the card, or its backup path) names under `folder`, or nil where
/// it would lie anywhere else: `..`, or a link taking it out (bindings/CAPTURE.md). A file is made
/// only inside the folder chosen.
public func sdFileInside(_ folder: URL, _ relative: String) -> URL? {
    guard !relative.isEmpty else { return nil }
    let base = folder.standardizedFileURL.resolvingSymlinksInPath().path
    let target = folder.appendingPathComponent(relative).standardizedFileURL.resolvingSymlinksInPath()
    return target.path.hasPrefix(base + "/") ? target : nil
}

public func byteCount(_ n: UInt64) -> String {
    let d = Double(n)
    if n < 1024 { return "\(n) B" }
    if d < 1024 * 1024 { return String(format: "%.1f KB", d / 1024) }
    if d < 1024 * 1024 * 1024 { return String(format: "%.1f MB", d / 1024 / 1024) }
    return String(format: "%.2f GB", d / 1024 / 1024 / 1024)
}

/// The files ticked that a download takes, before the data files' companions join them
/// (bindings/CAPTURE.md): each once; a file written beside a data file that is ticked itself
/// (`companion` says so of its path) as a companion, read by its kind's parser; with Consensys
/// backup layout, without those, which stay on the card.
public func sdTicked(_ files: [SdFile], consensys: Bool, companion: (String) -> Bool) -> [SdFile] {
    var out: [SdFile] = []
    for f in files where !out.contains(where: { $0.path == f.path }) {
        if !companion(f.path) {
            out.append(f)
        } else if !consensys {
            out.append(SdFile(path: f.path, size: f.size, companion: true))
        }
    }
    return out
}
