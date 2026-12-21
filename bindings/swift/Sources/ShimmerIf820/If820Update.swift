import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// How a Bluetooth module update ended. One not complete is a result, not a failure: its message
/// says why.
public struct ModuleUpdateResult: Equatable, Sendable {
    /// The module took the image (a good VERIFY) and is restarting on it.
    public var complete: Bool
    /// The host stopped it before VERIFY; the module keeps its firmware.
    public var cancelled: Bool
    /// Running it again could work: the link's or the stack's trouble, not the module's refusal.
    public var transient: Bool
    /// The module's status byte, when it refused.
    public var status: UInt8?
    public var message: String
    public var bytes: Int
    public var crc32: UInt32
    /// The write size it ended at.
    public var chunk: Int
    public var service: If820Update.Service?
    public var durationMs: UInt64

    public init(
        complete: Bool, cancelled: Bool, transient: Bool, status: UInt8?, message: String, bytes: Int, crc32: UInt32,
        chunk: Int, service: If820Update.Service?, durationMs: UInt64
    ) {
        self.complete = complete
        self.cancelled = cancelled
        self.transient = transient
        self.status = status
        self.message = message
        self.bytes = bytes
        self.crc32 = crc32
        self.chunk = chunk
        self.service = service
        self.durationMs = durationMs
    }
}

/// One update of a Shimmer3R's Bluetooth module (an IF820) with an image, as the
/// shimmer-host-core library runs it through its C ABI: fed what the link's update channel
/// reports, it returns the steps the link is to take (bindings/HOST.md). No I/O and no timers of
/// its own: the host calls `tick` at `nextDeadline`.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class If820Update {
    /// Which of the two update services a link found: the plain one, or the one for signed images.
    public typealias Service = If820Service

    /// What the link is to do, in order.
    public enum Step: Equatable, Sendable {
        /// Find the update service, its two characteristics, and subscribe: then `opened` or
        /// `openFailed` with this attempt.
        case open(attempt: UInt32)
        /// Connect to the same device again, then as `open`.
        case reconnect(attempt: UInt32)
        /// Drop the link.
        case drop
        /// Write with response, to the data characteristic or else the control point: then `written`.
        case write(id: UInt32, toData: Bool, bytes: Data)
        case progress(sent: Int, total: Int)
        case status(String)
        case finished(ModuleUpdateResult)
    }

    private let u: OpaquePointer

    /// An update with `image`, starting at `firstChunk` bytes a write (512 if 0; 20 at the least).
    /// An empty image makes an update whose `start` finishes it, saying so.
    public init(image: Data, firstChunk: UInt32 = 0) {
        guard let u = withBytes(image, { shimmer_host_core_if820_update_new($0, $1, firstChunk) }) else {
            preconditionFailure("the shimmer-host-core library could not make a module update")
        }
        self.u = u
    }

    deinit {
        shimmer_host_core_if820_update_free(u)
    }

    /// Opens the service.
    public func start(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_start(u, monotonicMs))
    }

    /// The channel is open for this attempt, on this service.
    public func opened(attempt: UInt32, service: Service, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_opened(u, attempt, service == .secure ? 1 : 0, monotonicMs))
    }

    /// This attempt could not open the channel: `transient` for the link's trouble, not for a
    /// device with no update service.
    public func openFailed(attempt: UInt32, why: String, transient: Bool, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(
            why.withCString {
                shimmer_host_core_if820_update_open_failed(u, attempt, $0, transient ? 1 : 0, monotonicMs)
            })
    }

    /// The write `id` ended: taken, or failed.
    public func written(id: UInt32, ok: Bool, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_written(u, id, ok ? 1 : 0, monotonicMs))
    }

    /// A status the control point notified.
    public func status(_ status: UInt8, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_status(u, UInt32(status), monotonicMs))
    }

    /// The link went, not at the update's asking.
    public func linkLost(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_link_lost(u, monotonicMs))
    }

    /// Stops it before VERIFY (ABORT; the module keeps its firmware); after VERIFY it runs to its end.
    public func cancel(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_cancel(u, monotonicMs))
    }

    /// The deadline has come.
    public func tick(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_if820_update_tick(u, monotonicMs))
    }

    /// When to `tick`, on the monotonic clock; nil for no deadline.
    public var nextDeadline: UInt64? {
        let d = shimmer_host_core_if820_update_next_deadline(u)
        return d < 0 ? nil : UInt64(d)
    }

    private func steps(_ code: Int32) throws -> [Step] {
        try check(code)
        var out: [Step] = []
        var count: UInt32 = 0
        while case let kind = shimmer_host_core_if820_update_next_step(u), kind != SHIMMER_IF820_STEP_NONE {
            let v = doubles(shimmer_host_core_if820_update_step_values(u, &count), count)
            let at = { (i: Int) -> Double in i < v.count ? v[i] : .nan }
            let text = string(shimmer_host_core_if820_update_step_text(u)) ?? ""
            switch kind {
            case SHIMMER_IF820_STEP_OPEN: out.append(.open(attempt: UInt32(at(0))))
            case SHIMMER_IF820_STEP_RECONNECT: out.append(.reconnect(attempt: UInt32(at(0))))
            case SHIMMER_IF820_STEP_DROP: out.append(.drop)
            case SHIMMER_IF820_STEP_WRITE:
                let bytes = data(shimmer_host_core_if820_update_step_bytes(u, &count), count)
                out.append(.write(id: UInt32(at(0)), toData: at(1) == 1, bytes: bytes))
            case SHIMMER_IF820_STEP_PROGRESS: out.append(.progress(sent: Int(at(0)), total: Int(at(1))))
            case SHIMMER_IF820_STEP_STATUS: out.append(.status(text))
            case SHIMMER_IF820_STEP_FINISHED:
                out.append(
                    .finished(
                        ModuleUpdateResult(
                            complete: at(0) == 1, cancelled: at(1) == 1, transient: at(2) == 1,
                            status: at(3) < 0 ? nil : UInt8(at(3)), message: text, bytes: Int(at(4)),
                            crc32: UInt32(at(5)), chunk: Int(at(6)),
                            service: at(7) < 0 ? nil : at(7) == 1 ? .secure : .plain, durationMs: UInt64(at(8)))))
            default:
                throw ShimmerLibraryError.unknownEvent(kind)
            }
        }
        return out
    }
}

/// Whether an image of version `latest` is an update for the module whose banner this is
/// (`readBluetoothModuleVersion`'s text): only for an IF820 on an older version.
public func if820UpdateAvailable(banner: String, latest: String) -> Bool {
    banner.withCString { b in latest.withCString { shimmer_host_core_if820_update_available(b, $0) } } == 1
}

/// Whether an image is an update for the module whose banner this is (C ABI 48). The image is
/// EZ-Serial `version`; `build` is its test build's name, nil for a public release; `replaces` are
/// the builds of its own version it replaces, "release" for the public one. An older version is
/// always offered it and a newer one never. The same version is offered it only when the build the
/// module runs is listed and is not the image's own: Infineon's test builds all report the same
/// version, and their names can't be put in order.
public func if820UpdateOffered(banner: String, version: String, build: String? = nil, replaces: [String] = []) -> Bool {
    banner.withCString { b in
        version.withCString { v in
            (build ?? "").withCString { u in
                replaces.joined(separator: ",").withCString { r in
                    shimmer_host_core_if820_update_offered(b, v, u, r)
                }
            }
        }
    } == 1
}

/// Whether the module whose banner this is now runs the image of `version` and `build` (nil for a
/// public release) (C ABI 48): what a host checks once an update has run. A newer version counts;
/// the same version only with the same build.
public func if820UpdateInstalled(banner: String, version: String, build: String? = nil) -> Bool {
    banner.withCString { b in
        version.withCString { v in
            (build ?? "").withCString { u in shimmer_host_core_if820_update_installed(b, v, u) }
        }
    } == 1
}

/// The CRC-32 (IEEE) of `data`: the one the update's VERIFY carries (C ABI 47). A host checks a
/// downloaded image against the CRC its source gives before it sends it.
public func if820Crc32(_ data: Data) -> UInt32 {
    withBytes(data) { shimmer_host_core_if820_crc32($0, $1) }
}
