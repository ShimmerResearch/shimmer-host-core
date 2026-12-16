import CShimmerHostCore
import Foundation

/// The core library's version, e.g. "0.1.0".
public func libraryVersion() -> String {
    String(cString: shimmer_host_core_version())
}

/// The C ABI version of the library linked, which is the version of the header it was built with
/// (`SHIMMER_HOST_CORE_ABI_VERSION`).
public func libraryAbiVersion() -> UInt32 {
    shimmer_host_core_abi_version()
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
package func string(_ text: UnsafePointer<CChar>?) -> String? {
    text.map { String(cString: $0) }
}

/// The bytes as the C ABI takes them: never a NULL pointer, even for none.
package func withBytes<R>(_ data: Data, _ body: (UnsafePointer<UInt8>, UInt32) -> R) -> R {
    if data.isEmpty {
        return withUnsafePointer(to: UInt8(0)) { body($0, 0) }
    }
    return data.withUnsafeBytes { buffer in
        body(buffer.bindMemory(to: UInt8.self).baseAddress!, UInt32(buffer.count))
    }
}

/// A copy of the bytes the core returned, which last only until its next call.
package func data(_ bytes: UnsafePointer<UInt8>?, _ count: UInt32) -> Data {
    bytes.map { Data(bytes: $0, count: Int(count)) } ?? Data()
}

/// A copy of the values the core returned.
package func doubles(_ values: UnsafePointer<Double>?, _ count: UInt32) -> [Double] {
    values.map { Array(UnsafeBufferPointer(start: $0, count: Int(count))) } ?? []
}

/// An input call's outcome.
package func check(_ code: Int32) throws {
    if code == SHIMMER_ERROR_INTERNAL {
        throw ShimmerLibraryError.internalFailure
    }
    if code < 0 {
        throw ShimmerLibraryError.refusedCall(code)
    }
}
