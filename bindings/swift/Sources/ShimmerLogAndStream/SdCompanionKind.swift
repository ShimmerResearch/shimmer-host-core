import CShimmerHostCore
import ShimmerHostCore

// The files the firmware writes beside a data file (C ABI 22). Each kind has a root of its own on
// the card, with the data file's path under it: events/ for the event file, which has the data
// file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to it.

/// A kind of file the firmware writes beside a data file: `all` lists them, and
/// `LogAndStreamProtocol.sdCompanionPath(_:kind:fileExtension:)` and `sdDataPath(forCompanion:)`
/// give the paths either way.
public struct SdCompanionKind: Equatable, Sendable {
    /// Its number in the C ABI: `sdCompanionPath(_:kind:fileExtension:)`'s `kind`.
    public var index: Int
    /// Its name, the root of its tree on the card: "events", "audio".
    public var name: String
    /// Its files' extensions, each with its dot (".WAV", ".AFP"), one file for each beside a data
    /// file; empty for the event file, which has the data file's own name.
    public var extensions: [String]

    public init(index: Int, name: String, extensions: [String]) {
        self.index = index
        self.name = name
        self.extensions = extensions
    }

    /// Every kind, in the C ABI's order.
    public static var all: [SdCompanionKind] {
        (0..<shimmer_host_core_logandstream_sd_companion_kind_count()).map { kind -> SdCompanionKind in
            let count: UInt32 = shimmer_host_core_logandstream_sd_companion_extension_count(kind)
            let extensions: [String] = (0..<count).map { i -> String in
                string(shimmer_host_core_logandstream_sd_companion_extension(kind, i)) ?? ""
            }
            return SdCompanionKind(
                index: Int(kind), name: string(shimmer_host_core_logandstream_sd_companion_kind_name(kind)) ?? "",
                extensions: extensions)
        }
    }
}
