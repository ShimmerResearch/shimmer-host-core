// The plot's panels, by the start of the library's channel names (the Java driver's), as
// bindings/CAPTURE.md lists them; and the ring of samples the plot draws from.

enum PlotPanel {
  lowNoiseAccel('Low-noise accel'),
  wideRangeAccel('Wide-range accel'),
  gyro('Gyro'),
  mag('Mag'),
  battery('Battery'),
  pressure('Pressure'),
  temperature('Temperature'),
  adc('ADC'),
  exg('ExG'),
  gsr('GSR'),
  ppg('PPG'),
  soundLevel('Sound level'),
  other('Other');

  const PlotPanel(this.title);
  final String title;
}

/// The panel a channel is drawn in; null for the timestamps and the reception figures, which are
/// not signals.
PlotPanel? plotPanel(String name) {
  if (name.contains('Timestamp') || name.startsWith('Packet_Reception_Rate')) return null;
  if (name.startsWith('Accel_LN_')) return PlotPanel.lowNoiseAccel;
  if (name.startsWith('Accel_WR_')) return PlotPanel.wideRangeAccel;
  if (name.startsWith('Gyro_')) return PlotPanel.gyro;
  if (name.startsWith('Mag_')) return PlotPanel.mag;
  if (name == 'Battery') return PlotPanel.battery;
  if (name.startsWith('Pressure_')) return PlotPanel.pressure;
  if (name.startsWith('Temperature_') || name == 'Skin_Temperature') return PlotPanel.temperature;
  if (RegExp(r'^(Int|Ext)_Exp_A\d+$').hasMatch(name)) return PlotPanel.adc;
  // The ExG status bytes are register readbacks, not signals: they go to Other.
  if (RegExp(r'^(ExG[12]_CH|Test_CHIP[12]_CH|ECG_|EMG_)').hasMatch(name) && !RegExp(r'_Status\d$').hasMatch(name)) {
    return PlotPanel.exg;
  }
  if (name.startsWith('GSR_')) return PlotPanel.gsr;
  if (RegExp(r'^PPG\d?_A\d+$').hasMatch(name)) return PlotPanel.ppg;
  // A panel of its own: a few dB of change would be lost on an axis shared with the battery's percentage.
  if (name == 'Sound_Level') return PlotPanel.soundLevel;
  return PlotPanel.other;
}

/// The last samples a device streamed, for the plot: a ring of the arrival time and every value.
final class SampleRing {
  SampleRing(int capacity) : capacity = capacity < 1 ? 1 : capacity;

  final int capacity;
  final List<double> _times = [];
  final List<List<double>> _rows = [];
  int _start = 0;

  void append(double time, List<double> values) {
    if (_rows.length < capacity) {
      _times.add(time);
      _rows.add(values);
    } else {
      _times[_start] = time;
      _rows[_start] = values;
      _start = (_start + 1) % capacity;
    }
  }

  void clear() {
    _times.clear();
    _rows.clear();
    _start = 0;
  }

  /// The samples within [seconds] of the last, oldest first, at most [limit] of them evenly spread.
  List<({double time, List<double> values})> recent(double seconds, int limit) {
    final count = _rows.length;
    if (count == 0) return const [];
    final last = _times[(_start + count - 1) % count];
    var first = count;
    while (first > 0 && _times[(_start + first - 1) % count] >= last - seconds) {
      first--;
    }
    final step = ((count - first) / (limit < 1 ? 1 : limit)).floor().clamp(1, count);
    return [
      for (var i = first; i < count; i += step)
        (time: _times[(_start + i) % count], values: _rows[(_start + i) % count]),
    ];
  }
}
