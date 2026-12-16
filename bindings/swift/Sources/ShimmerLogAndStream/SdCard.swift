import ShimmerHostCore

// A Shimmer3R's SD card over Bluetooth, as the library reads it (C ABI 14).

/// The SD card's commands: an SD result's `command`.
public enum SdCommand: Int, Sendable {
    case freeSpace = 0xC8
    case listDirectory = 0xCC
    case fileInfo = 0xC2
    case delete = 0xCA
    case download = 0xC4
}

/// How an SD card call ended (`LogAndStreamProtocol.sdFreeSpace`, `sdListDirectory`,
/// `sdFileInfo`, `sdDelete` or `sdDownload`).
public struct SdResult: Equatable, Sendable {
    /// Its opcode, as the C ABI gives it (`SdCommand`).
    public var commandCode: Int
    /// The device did it: a one-shot answered OK, a download read to the end of its file.
    public var complete: Bool
    /// The device's status: a one-shot reply's (0xF0 unavailable, 0xF1 busy, 0xF2 bad arguments,
    /// or the card's FatFs result), or how a download's last window ended (0 delivered, 1 end of
    /// file, 2 aborted, 3 card lost, 4 filesystem error, 6 denied, 7 not found); nil if the device
    /// gave none.
    public var status: Int?
    /// The command's figures: the free and total KiB; a listing's start and 1 if more entries
    /// follow; a download's end (where to resume), windows, re-reads and start. Empty otherwise.
    public var figures: [Double]
    /// A listing's entries, or the file a file's details describe.
    public var entries: [SdEntry]
    public var message: String

    public var command: SdCommand? { SdCommand(rawValue: commandCode) }

    /// Its values, as the C ABI gives them.
    public var values: [Double] {
        [complete ? 1 : 0, Double(commandCode), status.map(Double.init) ?? -1] + figures
    }

    /// From SD_RESULT's values, its entries and its message.
    public init(values v: [Double], entries: [SdEntry], message: String) {
        complete = v.count > 0 && v[0] != 0
        commandCode = v.count > 1 ? Int(v[1]) : 0
        status = v.count > 2 && v[2] >= 0 ? Int(v[2]) : nil
        figures = Array(v.dropFirst(3))
        self.entries = entries
        self.message = message
    }
}
