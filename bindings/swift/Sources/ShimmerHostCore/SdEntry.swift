// A file or directory on a device's SD card, as an SD result lists it (C ABI 14): what
// `Event.sdEntries` holds.

/// A file or directory on the card: a listing's entry, or a file's details.
public struct SdEntry: Equatable, Sendable {
    /// Its name in a listing; its path for a file's details.
    public var name: String
    public var directory: Bool
    /// It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file on
    /// a host can have (`..`, a `/`, a `\` or a `:` in it, and the like), which only a device that
    /// is not what it says sends.
    public var nameTruncated: Bool
    public var size: UInt64
    /// When it was last written, in milliseconds since the Unix epoch (the card's FAT date and time
    /// read as UTC); 0 if it has none.
    public var modifiedMs: Int64

    /// Its four values, as the C ABI gives them.
    public var values: [Double] {
        [directory ? 1 : 0, nameTruncated ? 1 : 0, Double(size), Double(modifiedMs)]
    }

    /// From its name and the C ABI's four values.
    public init(name: String, values v: [Double]) {
        self.name = name
        directory = v.count > 0 && v[0] != 0
        nameTruncated = v.count > 1 && v[1] != 0
        size = v.count > 2 ? UInt64(exactly: v[2].rounded(.towardZero)) ?? 0 : 0
        modifiedMs = v.count > 3 ? Int64(exactly: v[3].rounded(.towardZero)) ?? 0 : 0
    }
}
