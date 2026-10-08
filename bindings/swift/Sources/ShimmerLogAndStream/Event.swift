import Foundation

/// Something the protocol reports.
public enum Event: Equatable {
    /// The state changed.
    case stateChanged(LogAndStreamProtocol.State)
    /// The handshake finished: the device is configured and ready to stream, and the channels are
    /// known. The text summarises the device, e.g. "Shimmer3R GSR+ (SR48-8-1), LogAndStream
    /// v1.01.018, 51.2 Hz, packet size 37".
    case initialised(String)
    /// One decoded data packet: one value per channel, in the order of
    /// `LogAndStreamProtocol.channels`, and the packet as received, without its header and checksum.
    case sample(values: [Double], packet: [UInt8])
    /// The protocol failed, for instance a command timed out.
    case error(String)
    /// Bytes were dropped, or something was ignored, for information.
    case discarded(String)
    /// The host reported that the link to the device was lost, for this reason.
    case linkLost(String)
    /// The data-rate test so far, every 250 ms while it measures.
    case dataRateProgress(DataRate)
    /// How the data-rate test ended; every test ends with exactly one. The message gives the
    /// figures, or why the test ended early.
    case dataRateResult(DataRate, message: String)
}

/// One column of every sample: a channel in one format, with its units. Names and units are the
/// Java driver's ObjectCluster channels', and the columns come in its order: each channel
/// calibrated, then raw.
public struct Channel: Equatable, CustomStringConvertible {
    public enum Format {
        /// Calibrated: the ObjectCluster's CAL.
        case calibrated
        /// As the device sent it: the ObjectCluster's UNCAL.
        case raw
    }

    public let name: String
    public let format: Format
    public let units: String

    public var description: String {
        "\(name) \(format == .calibrated ? "CALIBRATED" : "RAW") (\(units))"
    }
}

/// What the firmware's data-rate test measured: so far, in a `dataRateProgress` event, or in the
/// end, in the one `dataRateResult`. See `LogAndStreamProtocol.startDataRateTest`.
public struct DataRate: Equatable, CustomStringConvertible {
    /// Bytes received from the device's start ACK to the end of the test, whole packets or not.
    public let bytes: UInt64
    /// Over how long, in milliseconds on the monotonic clock.
    public let elapsedMs: UInt64
    /// Kibibytes per second (bytes / 1024 per second), as shimmer-capture-web reports it; 0 over no time.
    public let kibPerSecond: Double
    /// Whole test packets among those bytes.
    public let packets: UInt64
    /// Packets missing between them, by their counters.
    public let missingPackets: UInt64
    /// Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable.
    public let droppedBytes: UInt64
    /// In a result, whether the test measured for its whole duration and the device then stopped;
    /// if not, the event's message says why. Always false in progress.
    public let complete: Bool
    /// The seven figures as the C interface gives them, in its order.
    public let values: [Double]

    init(values: [Double]) {
        func figure(_ i: Int) -> Double {
            i < values.count && values[i].isFinite ? values[i] : 0
        }
        func count(_ i: Int) -> UInt64 {
            UInt64(max(0, figure(i)))
        }
        bytes = count(0)
        elapsedMs = count(1)
        kibPerSecond = figure(2)
        packets = count(3)
        missingPackets = count(4)
        droppedBytes = count(5)
        complete = figure(6) != 0
        self.values = values
    }

    public var description: String {
        "\(bytes) bytes in \(elapsedMs) ms, \(String(format: "%.2f", kibPerSecond)) KiB/s: \(packets) packets, "
            + "\(missingPackets) missing, \(droppedBytes) bytes dropped\(complete ? "" : " (incomplete)")"
    }
}

/// Everything one call into the protocol produced: what to write to the device, each as one write
/// and in order, then the events.
public struct Output {
    public let writes: [[UInt8]]
    public let events: [Event]

    public var isEmpty: Bool {
        writes.isEmpty && events.isEmpty
    }
}
