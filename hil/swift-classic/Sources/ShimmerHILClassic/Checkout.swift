// The checkout under test, for the report: where it is, and its commit.

import Foundation

/// The repository: five levels above this file (hil/swift-classic/Sources/ShimmerHILClassic/).
let repository = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()

func git(_ args: String...) -> String? {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
    process.arguments = ["-C", repository.path] + args
    let pipe = Pipe()
    process.standardOutput = pipe
    process.standardError = Pipe()
    do {
        try process.run()
    } catch {
        return nil
    }
    let out = pipe.fileHandleForReading.readDataToEndOfFile()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else { return nil }
    return String(decoding: out, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
}

/// The commit, "+dirty" if a tracked file has changed; "unknown" without git.
func commit() -> String {
    guard let head = git("rev-parse", "HEAD") else { return "unknown" }
    let dirty = git("status", "--porcelain", "--untracked-files=no").map { !$0.isEmpty } ?? false
    return head + (dirty ? "+dirty" : "")
}
