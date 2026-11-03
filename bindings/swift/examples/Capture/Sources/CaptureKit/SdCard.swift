// A Shimmer3R's SD card over Bluetooth in Shimmer Capture (bindings/CAPTURE.md): the card's folders
// and free space; the files ticked downloaded into a folder, under Consensys' backup layout or as
// the card lays them out, with progress, abort and resume; each verified, and the verified deleted
// from the card with the folders they leave empty. The library does the transfer; this does the
// folders and the files.

import Combine
import Foundation
import ShimmerLogAndStream

/// A file to download, with its size on the card.
public struct SdFile: Equatable, Sendable {
    public var path: String
    public var size: UInt64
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
    @Published public private(set) var run: SdRun?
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
            return await list("/")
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
            if let problem = await list(path) { return problem }
            at = path
            selected = []
            return nil
        }
    }

    /// Every entry of a folder, 16 at a time.
    private func list(_ path: String) async -> String? {
        var entries: [SdEntry] = []
        while true {
            let start = UInt16(clamping: entries.count)
            let r = await session.sd { try $0.sdListDirectory(path, start: start) }
            guard r.complete else { return r.message }
            entries += r.entries
            if r.figures.count < 2 || r.figures[1] != 1 || r.entries.isEmpty { break }
        }
        folders[path] = entries
        return nil
    }

    // MARK: Downloading

    /// The files ticked, folders walked (listing what has not been listed), downloaded into
    /// `folder`. What failed, or nil.
    public func download(into folder: URL) async -> String? {
        let picked = await working { () -> Result<[SdFile], SdProblem> in
            var files: [SdFile] = []
            for e in entries where selected.contains(Self.child(at, e.name)) && !e.nameTruncated {
                let path = Self.child(at, e.name)
                if e.directory {
                    if let problem = await walk(path, into: &files) { return .failure(SdProblem(problem)) }
                } else {
                    files.append(SdFile(path: path, size: e.size))
                }
            }
            return files.isEmpty ? .failure(SdProblem("nothing ticked to download")) : .success(files)
        }
        switch picked {
        case .failure(let problem): return problem.message
        case .success(let files):
            run = SdRun(mac: session.figures().macAddress, folder: folder, stamp: Self.importStamp(), consensys: consensys, files: files)
            session.note(.info, "downloading \(files.count) file(s), \(byteCount(files.reduce(0) { $0 + $1.size }))")
            return await resume()
        }
    }

    /// The files under a folder, listing what has not been listed.
    private func walk(_ dir: String, into files: inout [SdFile]) async -> String? {
        if folders[dir] == nil, let problem = await list(dir) { return problem }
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
                let target = r.consensys ? session.sdBackupPath(f.path, importStamp: r.stamp) : f.path
                let url = r.folder.appendingPathComponent(target)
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
                if let why = Self.unverified(url, size: f.size) {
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
    /// records decode. Why not, or nil if it is.
    public nonisolated static func unverified(_ url: URL, size: UInt64) -> String? {
        guard let data = try? Data(contentsOf: url) else { return "it cannot be read back" }
        if UInt64(data.count) != size { return "\(data.count) bytes where the card has \(size)" }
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

    /// Deletes the verified files from the card, then the folders they leave empty, deepest first,
    /// inside data/ only (the firmware deletes nothing else); a folder not listed here is left
    /// alone, and the card refuses one that is not empty. What failed, or nil.
    public func deleteVerified() async -> String? {
        guard var r = run, !r.verified.isEmpty else { return "nothing verified to delete" }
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
            while let dir = emptied.max(by: { depth($0) < depth($1) }) {
                emptied.removeAll { $0 == dir }
                guard dir.hasPrefix("data/"), folders[dir]?.isEmpty == true else { continue }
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
public func byteCount(_ n: UInt64) -> String {
    let d = Double(n)
    if n < 1024 { return "\(n) B" }
    if d < 1024 * 1024 { return String(format: "%.1f KB", d / 1024) }
    if d < 1024 * 1024 * 1024 { return String(format: "%.1f MB", d / 1024 / 1024) }
    return String(format: "%.2f GB", d / 1024 / 1024 / 1024)
}
