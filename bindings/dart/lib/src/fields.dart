// Named fields, as the library gives a record of a Verisense payload, a factory test report and a
// file's records alike.

/// A field of a record: a number or text, by a name the same in every release and binding.
final class Field {
  const Field.number(this.key, double this.number) : text = null;
  const Field.text(this.key, String this.text) : number = null;

  final String key;

  /// The field's number; null for a text field. A flag is 1 or 0.
  final double? number;

  /// The field's text; null for a number field. An enum's value is its name, as the Java driver
  /// and the firmware write it.
  final String? text;
}

/// Named fields, in order. A field a payload or block does not hold is not there.
final class FieldRecord {
  const FieldRecord(this.fields);
  final List<Field> fields;

  Field? operator [](String key) => fields.where((f) => f.key == key).firstOrNull;

  double? number(String key) => this[key]?.number;

  String? text(String key) => this[key]?.text;
}
