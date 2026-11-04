// The event log: what each device reported and what the app did, with the time and the device.

enum LogLevel { info, warning, error }

final class LogEntry {
  LogEntry(this.device, this.level, this.text, {DateTime? time}) : time = time ?? DateTime.now();

  final DateTime time;

  /// The device's name; empty for the app's own.
  final String device;
  final LogLevel level;
  final String text;

  /// `hh:mm:ss.mmm  device  text`, as saved.
  String get line {
    String two(int n) => n.toString().padLeft(2, '0');
    final clock =
        '${two(time.hour)}:${two(time.minute)}:${two(time.second)}.${time.millisecond.toString().padLeft(3, '0')}';
    final mark = switch (level) {
      LogLevel.error => 'ERROR ',
      LogLevel.warning => 'WARN  ',
      LogLevel.info => '',
    };
    return '$clock  ${device.isEmpty ? '-' : device}  $mark$text';
  }
}
