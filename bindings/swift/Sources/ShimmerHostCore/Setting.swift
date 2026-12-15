// A setting a configuration has, and the values it takes.

/// One value a setting takes, with the Java driver's label for it.
public struct SettingOption: Equatable, Sendable {
    public var value: Int64
    public var label: String

    package init(value: Int64, label: String) {
        self.value = value
        self.label = label
    }
}

/// A setting a configuration has: a LogAndStream configuration's (`Configuration.settings`) or a
/// Verisense operational configuration's (`VerisenseOperationalConfig.settings`).
public struct Setting: Equatable, Sendable {
    /// Its name, e.g. "gyro_range": the same in every release and binding.
    public var key: String
    /// What the Java driver calls it, for display.
    public var label: String
    /// Text (a name: `getText(_:)`, `setText(_:to:)`) rather than a number.
    public var isText: Bool
    /// Why it can be read but not set; nil if it can be set.
    public var readOnly: String?
    /// The values it takes where it is a choice; empty for a number or text.
    public var options: [SettingOption]

    package init(key: String, label: String, isText: Bool, readOnly: String?, options: [SettingOption]) {
        self.key = key
        self.label = label
        self.isText = isText
        self.readOnly = readOnly
        self.options = options
    }
}
