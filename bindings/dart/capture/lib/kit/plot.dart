// The plot's panels, by the start of the library's channel names (the Java driver's), as
// bindings/CAPTURE.md lists them; the ring of samples the plot draws from; and the event markers
// drawn on it.

import 'markers.dart';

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

/// The input an event marker is of, which its line's colour says.
enum MarkerInput { button, ttl, other }

/// An event record drawn on the plot: a dashed vertical line at [x], with the library's words for
/// it beside it.
final class PlotMarker {
  const PlotMarker(this.x, this.label, this.input);

  /// On the plot's time axis, in seconds: the ring's.
  final double x;
  final String label;
  final MarkerInput input;
}

/// Where a record is drawn on the plot's time axis (bindings/CAPTURE.md): by its distance from the
/// latest sample the device sent, the low 24 bits of the record's ticks less that sample's raw
/// Timestamp, taken as a signed 24-bit difference, at 32768 ticks a second, added to where that
/// sample is. The records and the packets' timestamps are the one clock, so this holds on any axis,
/// and for a record that arrives after packets sampled later than its edge.
double markerX(int ticks, int latestTimestamp, double latestX) {
  var delta = ((ticks & 0xFFFFFF) - (latestTimestamp & 0xFFFFFF)) & 0xFFFFFF;
  if (delta >= 0x800000) delta -= 0x1000000;
  return latestX + delta / 32768;
}

/// A record as the plot draws it: an edge (type 1) or a loss of edges (type 4), placed by
/// [markerX], coloured for its input; null for the inputs' state (2) and a heartbeat (3), which are
/// listed but not drawn.
PlotMarker? plotMarker(Marker m, int latestTimestamp, double latestX) {
  if (m.kind != 1 && m.kind != 4) return null;
  final MarkerInput input = switch (m.channel) {
    0 => MarkerInput.button,
    1 => MarkerInput.ttl,
    _ => MarkerInput.other,
  };
  return PlotMarker(markerX(m.ticks, latestTimestamp, latestX), m.text, input);
}

/// Which of the markers at these positions (in logical pixels, in order) have their label drawn:
/// one that would sit on the last one labelled, closer than [gap], is left out; its line is drawn.
/// One exactly [gap] away is drawn.
List<bool> markerLabelled(List<double> positions, {double gap = 40}) {
  var last = double.negativeInfinity;
  final labelled = <bool>[];
  for (final double px in positions) {
    final bool drawn = px - last >= gap;
    if (drawn) last = px;
    labelled.add(drawn);
  }
  return labelled;
}

/// The event markers on a device's plot: at most the last 500, in time order, the earliest dropped
/// first.
final class PlotMarkers {
  /// The most markers kept.
  static const int limit = 500;

  final List<PlotMarker> markers = [];

  /// A marker drawn. A record can arrive after later samples, so it goes in at its time.
  void add(PlotMarker m) {
    var i = markers.length;
    while (i > 0 && markers[i - 1].x > m.x) {
      i--;
    }
    markers.insert(i, m);
    if (markers.length > limit) markers.removeRange(0, markers.length - limit);
  }

  void clear() => markers.clear();
}
