import CShimmerLogAndStream
import Foundation

/// The core library's version, e.g. "0.1.0".
public func libraryVersion() -> String {
    String(cString: shimmer_logandstream_version())
}

/// The C ABI version of the library linked, which is the version of the header it was built with
/// (`SHIMMER_LOGANDSTREAM_ABI_VERSION`).
public func libraryAbiVersion() -> UInt32 {
    shimmer_logandstream_abi_version()
}

/// Milliseconds on a clock that never jumps, for the `monotonicMs` arguments.
public func monotonicMs() -> UInt64 {
    clock_gettime_nsec_np(CLOCK_MONOTONIC) / 1_000_000
}

/// Milliseconds since the Unix epoch, for the `wallMs` arguments.
public func wallMs() -> UInt64 {
    clock_gettime_nsec_np(CLOCK_REALTIME) / 1_000_000
}

/// A string the core returned; nil for NULL.
func string(_ text: UnsafePointer<CChar>?) -> String? {
    text.map { String(cString: $0) }
}

/// The bytes as the C ABI takes them: never a NULL pointer, even for none.
func withBytes<R>(_ data: Data, _ body: (UnsafePointer<UInt8>, UInt32) -> R) -> R {
    if data.isEmpty {
        return withUnsafePointer(to: UInt8(0)) { body($0, 0) }
    }
    return data.withUnsafeBytes { buffer in
        body(buffer.bindMemory(to: UInt8.self).baseAddress!, UInt32(buffer.count))
    }
}

/// A copy of the bytes the core returned, which last only until its next call.
func data(_ bytes: UnsafePointer<UInt8>?, _ count: UInt32) -> Data {
    bytes.map { Data(bytes: $0, count: Int(count)) } ?? Data()
}

/// A copy of the values the core returned.
func doubles(_ values: UnsafePointer<Double>?, _ count: UInt32) -> [Double] {
    values.map { Array(UnsafeBufferPointer(start: $0, count: Int(count))) } ?? []
}

/// An input call's outcome.
func check(_ code: Int32) throws {
    if code == SHIMMER_ERROR_INTERNAL {
        throw LogAndStreamError.internalFailure
    }
    if code < 0 {
        throw LogAndStreamError.refusedCall(code)
    }
}

/// The channel list as the core gives it, for a protocol or an SD data file.
func readChannels(
    count: UInt32, name: (UInt32) -> UnsafePointer<CChar>?, units: (UInt32) -> UnsafePointer<CChar>?,
    format: (UInt32) -> Int32
) throws -> [Channel] {
    try (0..<count).map { i in
        guard let f = Format(rawValue: format(i)) else {
            throw LogAndStreamError.refusedCall(format(i))
        }
        return Channel(name: string(name(i)) ?? "", format: f, units: string(units(i)) ?? "")
    }
}

extension Array where Element == Channel {
    /// Where a channel is in `Event.values`; nil if there is none.
    func index(of name: String, _ format: Format) -> Int? {
        firstIndex { $0.name == name && $0.format == format }
    }
}
