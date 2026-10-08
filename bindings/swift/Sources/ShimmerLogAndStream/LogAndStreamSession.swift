import Dispatch
import Foundation

/// The link to the device, for a `LogAndStreamSession`.
public protocol LogAndStreamTransport: AnyObject {
    /// Sends one write to the device, without waiting for a response. Called on the session's
    /// protocol queue, one write at a time and in order.
    func write(_ bytes: [UInt8]) throws
}

/// Runs a `LogAndStreamProtocol` for an application, so that a transport only moves bytes.
///
/// Every call into the protocol happens on one serial queue, so the protocol needs no lock, and a
/// `tickMs` timer drives its timeouts. Events reach `onEvent` in order on a second queue, so a slow
/// listener (a plot, a file) never holds up the bytes arriving; pass `.main` to have them on the
/// main queue.
///
/// A transport needs only this: open the link, call `connect()`, pass every notification to
/// `onBytes`, report a lost link with `onLinkLost`, and implement `LogAndStreamTransport.write`.
/// Any thread may call this class. `close()` it when done: that also frees the protocol and lets go
/// of the transport.
public final class LogAndStreamSession {

    public static let tickMs = 20

    public static let protocolQueueLabel = "LogAndStreamSession-protocol"
    public static let eventQueueLabel = "LogAndStreamSession-events"

    private let protocolQueue = DispatchQueue(label: LogAndStreamSession.protocolQueueLabel)
    private let onProtocolQueue = DispatchSpecificKey<Bool>()
    private let eventQueue: DispatchQueue
    private let onEvent: (Event) -> Void
    private let monotonicMs: () -> UInt64
    private let wallMs: () -> UInt64

    // On the protocol queue only.
    private var logAndStream: LogAndStreamProtocol? = LogAndStreamProtocol()
    private var transport: LogAndStreamTransport?
    private var ticker: DispatchSourceTimer?

    // Copies for other threads, refreshed after every call into the protocol.
    private let lock = NSLock()
    private var currentState = LogAndStreamProtocol.State.disconnected
    private var currentSamplingRate = Double.nan
    private var currentChannels: [Channel] = []
    private var closed = false

    /// - Parameters:
    ///   - eventQueue: where `onEvent` runs; by default a serial queue of the session's own.
    ///   - monotonicMs, wallMs: the clocks, for tests.
    public init(transport: LogAndStreamTransport,
                eventQueue: DispatchQueue? = nil,
                monotonicMs: @escaping () -> UInt64 = LogAndStreamProtocol.monotonicNowMs,
                wallMs: @escaping () -> UInt64 = LogAndStreamProtocol.wallNowMs,
                onEvent: @escaping (Event) -> Void) {
        self.transport = transport
        self.eventQueue = eventQueue ?? DispatchQueue(label: LogAndStreamSession.eventQueueLabel)
        self.onEvent = onEvent
        self.monotonicMs = monotonicMs
        self.wallMs = wallMs
        protocolQueue.setSpecific(key: onProtocolQueue, value: true)
    }

    deinit {
        ticker?.cancel()
    }

    /// Call once the link is open. Starts the handshake and the timeout timer.
    public func connect() {
        post {
            self.apply { try $0.connect(monotonicMs: self.monotonicMs(), wallMs: self.wallMs()) }
            self.startTicker()
        }
    }

    /// Bytes from the device, in the order they arrived.
    public func onBytes(_ bytes: [UInt8]) {
        post {
            self.apply { try $0.receive(bytes, monotonicMs: self.monotonicMs(), wallMs: self.wallMs()) }
        }
    }

    public func onBytes(_ data: Data) {
        onBytes([UInt8](data))
    }

    /// The transport lost the link. The protocol ends `disconnected`.
    public func onLinkLost(_ reason: String) {
        post {
            self.stopTicker()
            self.apply { try $0.linkLost(reason, monotonicMs: self.monotonicMs(), wallMs: self.wallMs()) }
        }
    }

    public func startStreaming() {
        post {
            self.apply { try $0.startStreaming(monotonicMs: self.monotonicMs(), wallMs: self.wallMs()) }
        }
    }

    public func stopStreaming() {
        post {
            self.apply { try $0.stopStreaming(monotonicMs: self.monotonicMs(), wallMs: self.wallMs()) }
        }
    }

    /// See `LogAndStreamProtocol.startDataRateTest`.
    public func startDataRateTest(durationMs: UInt32) {
        post {
            self.apply {
                try $0.startDataRateTest(durationMs: durationMs, monotonicMs: self.monotonicMs(), wallMs: self.wallMs())
            }
        }
    }

    /// Stops the timer, frees the protocol and lets go of the transport, once no call into the
    /// protocol is in progress. Events already queued are still delivered; nothing reaches the
    /// protocol afterwards. Does not close the transport. A second close does nothing.
    public func close() {
        lock.lock()
        let wasClosed = closed
        closed = true
        lock.unlock()
        if wasClosed {
            return
        }
        let finish = {
            self.stopTicker()
            self.logAndStream = nil
            self.transport = nil
        }
        if DispatchQueue.getSpecific(key: onProtocolQueue) == true {
            finish()
        } else {
            protocolQueue.sync(execute: finish)
        }
    }

    public var state: LogAndStreamProtocol.State {
        lock.lock()
        defer { lock.unlock() }
        return currentState
    }

    public var samplingRate: Double {
        lock.lock()
        defer { lock.unlock() }
        return currentSamplingRate
    }

    /// See `LogAndStreamProtocol.channels`: known from `initialised` on.
    public var channels: [Channel] {
        lock.lock()
        defer { lock.unlock() }
        return currentChannels
    }

    // MARK: On the protocol queue

    private var isClosed: Bool {
        lock.lock()
        defer { lock.unlock() }
        return closed
    }

    private func post(_ task: @escaping () -> Void) {
        protocolQueue.async {
            if !self.isClosed {
                task()
            }
        }
    }

    private func startTicker() {
        let timer = DispatchSource.makeTimerSource(queue: protocolQueue)
        timer.schedule(deadline: .now() + .milliseconds(Self.tickMs), repeating: .milliseconds(Self.tickMs))
        timer.setEventHandler { [weak self] in
            self?.tick()
        }
        timer.resume()
        ticker = timer
    }

    private func stopTicker() {
        ticker?.cancel()
        ticker = nil
    }

    private func tick() {
        guard !isClosed, let deadline = logAndStream?.nextDeadline else {
            return
        }
        let now = monotonicMs()
        if now >= deadline {
            apply { try $0.tick(monotonicMs: now, wallMs: self.wallMs()) }
        }
    }

    private func apply(_ call: (LogAndStreamProtocol) throws -> Output) {
        guard let p = logAndStream else {
            return
        }
        var events: [Event]
        do {
            let out = try call(p)
            events = out.events
            for write in out.writes {
                do {
                    try transport?.write(write)
                } catch {
                    // The command's timeout reports the consequence; this says why.
                    events.append(.error("write failed: \(error)"))
                }
            }
        } catch {
            events = [.error("\(error)")]
        }
        let state = p.state
        let samplingRate = p.samplingRate
        let channels = p.channels
        lock.lock()
        currentState = state
        currentSamplingRate = samplingRate
        currentChannels = channels
        lock.unlock()
        if events.isEmpty {
            return
        }
        let deliver = onEvent
        let delivered = events
        eventQueue.async {
            for event in delivered {
                deliver(event)
            }
        }
    }
}
