import CShimmerHostCore
import Foundation
import ShimmerHostCore

// A multi-slot dock's own protocol (C ABI 18).

/// What a `SmartDockProtocol` call asked, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_REQUEST_).
public enum SmartDockRequest: Int32, CaseIterable, Sendable {
    case readOccupancy = 0
    case readActiveSlot = 1
    case selectSlot = 2
    case disconnectAllSlots = 3
}

/// How it ended, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_).
public enum SmartDockOutcome: Int32, CaseIterable, Sendable {
    case complete = 0
    /// The base answered `E`.
    case refused = 1
    /// No answer within 1000 ms, or 10000 ms for a slot change.
    case unanswered = 2
    /// The answer does not hold what it holds.
    case malformedReply = 3
    /// A slot change the base answered with another slot, or none.
    case otherSlot = 4
    /// The link was lost, or the protocol failed, first.
    case unfinished = 5
}

/// How a slot is routed, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_SLOT_): without its SD card, only the
/// Shimmer's UART; with it, the host sees the card as a USB drive too.
public enum SlotAccess: Int32, CaseIterable, Sendable {
    case withoutSdCard = 0
    case withSdCard = 1
}

/// The slot a base routes to the Shimmer's UART, numbered from 1, and how (`Event.activeSlot`).
public struct ActiveSlot: Equatable, Sendable {
    public var slot: Int
    public var access: SlotAccess

    public init(slot: Int, access: SlotAccess) {
        self.slot = slot
        self.access = access
    }
}

/// A base's version, as it answers SDV$: hardware 1 is a Base15, 2 a Base6.
public struct SmartDockVersion: Equatable, Sendable {
    public var hardware: Int
    public var firmwareIdentifier: Int
    public var major: Int
    public var minor: Int
    public var internalVersion: Int
}

/// How a `SmartDockProtocol` request ended (`Event.smartDock`): every call but `connect` ends with
/// exactly one, in the order the calls were made.
public struct SmartDockResult: Equatable, Sendable {
    public var request: SmartDockRequest
    public var outcome: SmartDockOutcome
    /// What was done, or why not.
    public var message: String

    public var complete: Bool { outcome == .complete }

    /// The request and the outcome as the C ABI gives them.
    public var values: [Double] { [Double(request.rawValue), Double(outcome.rawValue)] }

    /// From SMARTDOCK_RESULT's values and message; nil for codes this binding does not know.
    public init?(values v: [Double], message: String) {
        guard v.count >= 2, let request = SmartDockRequest(rawValue: Int32(v[0])),
            let outcome = SmartDockOutcome(rawValue: Int32(v[1]))
        else { return nil }
        self.request = request
        self.outcome = outcome
        self.message = message
    }
}

/// A multi-slot dock's command port: a Base6's or a Base15's, as Consensys's SmartDockUart and
/// SmartDockUartListener speak it. Which slots hold a Shimmer, which slot is routed to the
/// Shimmer's UART, a slot selected with or without its SD card, and every slot released.
///
/// A base is an FTDI FT4232 with four serial ports, two of which a host opens: this command port,
/// and the Shimmer's UART, which speaks the dock protocol (`DockProtocol`). Once `selectSlot` ends
/// complete (after the slot has settled: 1500 ms without its SD card, 6000 ms with it), the
/// Shimmer's UART is that slot's: the host connects a new `DockProtocol` on it, and ends that one
/// with `linkLost(reason:)` before it changes slot again (bindings/HOST.md).
///
/// Driven as `DockProtocol` is. Every request ends with one SMARTDOCK_RESULT (`Event.smartDock`), in the
/// order made; one command is in flight at a time. Both clocks default to now.
///
/// Not thread-safe: one thread (or one actor) at a time. The core's base is freed with it.
public final class SmartDockProtocol {
    private let b: OpaquePointer

    public init() {
        guard let b = shimmer_host_core_smartdock_new() else {
            preconditionFailure("the shimmer-host-core library could not make a base")
        }
        self.b = b
    }

    deinit {
        shimmer_host_core_smartdock_free(b)
    }

    // MARK: Calls from the host

    /// Call once the port is open: SDV$, the base's version (a Base15's or a Base6's), then SDQ$;
    /// an OCCUPANCY, READY and INITIALISED naming the base, or an ERROR and FAILED.
    public func connect(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_smartdock_connect($0, $1, $2) }
    }

    /// Bytes read from the port, in the order they arrived.
    public func receive(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { b, m, w in
            withBytes(data) { shimmer_host_core_smartdock_receive(b, $0, $1, m, w) }
        }
    }

    /// Call when `nextDeadline` is due: a command unanswered, a command to send again, or a slot
    /// settled.
    public func tick(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_smartdock_tick($0, $1, $2) }
    }

    /// The port went: every request not yet ended ends unfinished; DISCONNECTED for good.
    public func linkLost(reason: String, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_smartdock_link_lost($0, reason, $1, $2) }
    }

    /// SDQ$: an OCCUPANCY, then its result.
    public func readOccupancy(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_smartdock_read_occupancy($0, $1, $2) }
    }

    /// SDP$: an ACTIVE_SLOT, then its result.
    public func readActiveSlot(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_smartdock_read_active_slot($0, $1, $2) }
    }

    /// Routes `slot` (from 1) to the Shimmer's UART, without its SD card (SDP,NN$) or with it
    /// (SDC,NN$). Once the base confirms it and it has settled, an ACTIVE_SLOT and the result. A
    /// slot the base does not have fails the protocol.
    public func selectSlot(
        _ slot: UInt32, access: SlotAccess = .withoutSdCard, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) {
            shimmer_host_core_smartdock_select_slot($0, slot, access.rawValue, $1, $2)
        }
    }

    /// SDD$, routing no slot: an ACTIVE_SLOT of none, then its result.
    public func disconnectAllSlots(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_smartdock_disconnect_all_slots($0, $1, $2) }
    }

    // MARK: Queries

    /// DISCONNECTED, CONNECTING, READY or FAILED.
    public var state: State {
        get throws {
            let code = shimmer_host_core_smartdock_state(b)
            try check(code)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return state
        }
    }

    /// When to call `tick()` next, on the monotonic clock; nil if nothing is pending.
    public var nextDeadline: UInt64? {
        let deadline = shimmer_host_core_smartdock_next_deadline(b)
        return deadline < 0 ? nil : UInt64(deadline)
    }

    /// The base's version as SDV$ gave it; nil before.
    public var smartDockVersion: SmartDockVersion? {
        let items = (Int32(SHIMMER_DEVICE_HARDWARE_VERSION)...Int32(SHIMMER_DEVICE_FIRMWARE_INTERNAL))
            .map { Int(shimmer_host_core_smartdock_base(b, $0)) }
        guard items.allSatisfy({ $0 >= 0 }) else { return nil }
        return SmartDockVersion(
            hardware: items[0], firmwareIdentifier: items[1], major: items[2], minor: items[3],
            internalVersion: items[4])
    }

    /// How many slots the base has: 15 or 6 once identified, else 0.
    public var slotCount: Int {
        Int(max(0, shimmer_host_core_smartdock_slot_count(b)))
    }

    // MARK: Internals

    private func call(_ monotonic: UInt64?, _ wall: UInt64?, _ f: (OpaquePointer, UInt64, UInt64) -> Int32)
        throws -> Output
    {
        try check(f(b, monotonic ?? monotonicMs(), wall ?? wallMs()))
        return try drain()
    }

    private func drain() throws -> Output {
        var count: UInt32 = 0
        var writes: [Data] = []
        while let write = shimmer_host_core_smartdock_next_write(b, &count) {
            writes.append(data(write, count))
        }
        var events: [Event] = []
        while case let kind = shimmer_host_core_smartdock_next_event(b), kind != SHIMMER_EVENT_NONE {
            events.append(try event(kind))
        }
        return Output(writes: writes, events: events)
    }

    private func event(_ kind: Int32) throws -> Event {
        guard let type = EventType(rawValue: kind) else { throw ShimmerLibraryError.unknownEvent(kind) }
        if type == .stateChanged {
            let code = shimmer_host_core_smartdock_event_state(b)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return Event(type: type, state: state)
        }
        var count: UInt32 = 0
        let values = doubles(shimmer_host_core_smartdock_event_values(b, &count), count)
        return Event(type: type, message: string(shimmer_host_core_smartdock_event_text(b)), values: values)
    }
}

/// A Consensys Base6's or Base15's event values.
extension Event {
    /// OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first.
    public var occupancy: [Bool]? {
        type == .occupancy ? values.map { $0 != 0 } : nil
    }

    /// ACTIVE_SLOT's: the slot routed, or nil for none (and for other events).
    public var activeSlot: ActiveSlot? {
        guard type == .activeSlot, values.count >= 2, values[0] >= 1,
            let access = SlotAccess(rawValue: Int32(values[1]))
        else { return nil }
        return ActiveSlot(slot: Int(values[0]), access: access)
    }

    /// SMARTDOCK_RESULT's.
    public var smartDock: SmartDockResult? {
        type == .smartDockResult ? SmartDockResult(values: values, message: message ?? "") : nil
    }
}
