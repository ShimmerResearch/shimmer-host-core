// A setting a configuration has, and the values it takes: a LogAndStream configuration's and a
// Verisense operational configuration's alike.

/// One value a setting takes, with the Java driver's label for it.
final class SettingOption {
  const SettingOption(this.value, this.label);
  final int value;
  final String label;
}

/// A setting a configuration has (`Configuration.settings`, `VerisenseOperationalConfig.settings`).
final class Setting {
  const Setting({
    required this.key,
    required this.label,
    required this.isText,
    required this.readOnly,
    required this.options,
  });

  /// Its name, e.g. "gyro_range": the same in every release and binding.
  final String key;

  /// What the Java driver calls it, for display.
  final String label;

  /// Text (a name: `Configuration.getText`, `Configuration.setText`) rather than a number.
  final bool isText;

  /// Why it can be read but not set; null if it can be set.
  final String? readOnly;

  /// The values it takes where it is a choice; empty for a number or text.
  final List<SettingOption> options;
}
