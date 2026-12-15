// Named fields, as the library gives a record of a Verisense payload, a factory test report and a
// file's records alike.

/// A field's value: a number or text.
public enum FieldValue: Equatable, Sendable {
    case number(Double)
    case text(String)
}

/// One named field of a record.
public struct Field: Equatable, Sendable {
    public var key: String
    public var value: FieldValue

    package init(key: String, value: FieldValue) {
        self.key = key
        self.value = value
    }
}

/// Named fields, in the order the library gives them.
public struct FieldRecord: Equatable, Sendable {
    public var fields: [Field]

    public init(fields: [Field]) {
        self.fields = fields
    }

    /// A field's value; nil for a field the payload does not hold.
    public subscript(key: String) -> FieldValue? {
        fields.first { $0.key == key }?.value
    }

    /// A number field's value; nil for a field the payload does not hold, or a text one.
    public func number(_ key: String) -> Double? {
        if case .number(let n) = self[key] { return n }
        return nil
    }

    /// A text field's value; nil for a field the payload does not hold, or a number one.
    public func text(_ key: String) -> String? {
        if case .text(let t) = self[key] { return t }
        return nil
    }
}

/// A record of fields, by its accessors.
package func fieldRecord(
    _ count: UInt32, key: (UInt32) -> UnsafePointer<CChar>?, number: (UInt32) -> Double,
    text: (UInt32) -> UnsafePointer<CChar>?
) -> FieldRecord {
    FieldRecord(
        fields: (0..<count).map { i -> Field in
            let k = string(key(i)) ?? ""
            if let t = string(text(i)) {
                return Field(key: k, value: .text(t))
            }
            return Field(key: k, value: .number(number(i)))
        })
}
