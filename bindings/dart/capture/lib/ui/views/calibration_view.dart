// The calibration view (bindings/CAPTURE.md): each inertial sensor's calibration at each range, as
// the library reads them, chosen by sensor and range; the one in force shown, edited, and written
// (rounded by the library to what the device stores); the defaults put in, or reverted.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart' hide State;

import '../../kit/capture_model.dart';
import '../../kit/configure.dart';
import '../../kit/device.dart';

class CalibrationView extends StatefulWidget {
  const CalibrationView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  State<CalibrationView> createState() => _CalibrationViewState();
}

class _CalibrationViewState extends State<CalibrationView> {
  String? sensor;
  int? range;
  int _writes = -1;

  /// The values as edited: offset (3), sensitivity (3), alignment (9), as text.
  List<TextEditingController> fields = [for (var i = 0; i < 15; i++) TextEditingController()];

  Device get d => widget.device;

  @override
  void dispose() {
    for (final c in fields) {
      c.dispose();
    }
    super.dispose();
  }

  void _fill(CalibrationValues v) {
    final all = v.values;
    for (var i = 0; i < 15; i++) {
      fields[i].text = _number(all[i]);
    }
  }

  static String _number(double v) => v == v.roundToDouble() ? v.toStringAsFixed(0) : '$v';

  /// The range the configuration has in use for a sensor; null if it has none.
  int? _inUse(String key) {
    final setting = rangeSettings[key];
    final c = d.editConfiguration();
    if (setting == null || c == null) return null;
    try {
      return c.get(setting);
    } catch (_) {
      return null;
    } finally {
      c.dispose();
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.model,
    builder: (context, _) {
      final theme = Theme.of(context);
      final all = d.calibrations;
      if (all.isEmpty) return const Center(child: Text('The handshake has not read the calibrations yet.'));
      final sensors = <String>[];
      for (final c in all) {
        if (!sensors.contains(c.sensor)) sensors.add(c.sensor);
      }
      final chosenSensor = sensors.contains(sensor) ? sensor! : sensors.first;
      final ranges = all.where((c) => c.sensor == chosenSensor).toList();
      final inUse = _inUse(chosenSensor);
      final chosenRange = ranges.any((c) => c.range == range)
          ? range!
          : (ranges.any((c) => c.range == inUse) ? inUse! : ranges.first.range);
      final cal = ranges.firstWhere((c) => c.range == chosenRange);
      // Listed afresh after every write: the values in force taken again.
      if (sensor != chosenSensor || range != chosenRange || d.f.configurationWrites != _writes) {
        sensor = chosenSensor;
        range = chosenRange;
        _writes = d.f.configurationWrites;
        _fill(cal.inForce);
      }
      final f = d.figures();
      List<double>? edited() {
        final v = [for (final c in fields) double.tryParse(c.text.trim())];
        return v.any((x) => x == null) ? null : v.cast<double>();
      }

      Widget grid(String title, int from, int columns, int count) => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(title, style: theme.textTheme.labelLarge),
          const SizedBox(height: 4),
          for (var row = 0; row < count ~/ columns; row++)
            Row(
              children: [
                for (var col = 0; col < columns; col++)
                  Padding(
                    padding: const EdgeInsets.only(right: 8, bottom: 6),
                    child: SizedBox(
                      width: 110,
                      child: TextField(
                        controller: fields[from + row * columns + col],
                        decoration: const InputDecoration(isDense: true, border: OutlineInputBorder()),
                        onChanged: (_) => setState(() {}),
                      ),
                    ),
                  ),
              ],
            ),
        ],
      );

      final values = edited();
      return ListView(
        padding: const EdgeInsets.all(16),
        children: [
          // A Shimmer3's low-noise accelerometer still on the pre-2025 default, as the library warns
          // of it (`calibrationWarnings`): the values are shown and used as stored.
          for (final w in d.calibrationWarnings) ...[
            Text(w.message, style: TextStyle(color: theme.colorScheme.error)),
            const SizedBox(height: 8),
          ],
          Wrap(
            spacing: 16,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              DropdownButton<String>(
                value: chosenSensor,
                items: [for (final s in sensors) DropdownMenuItem(value: s, child: Text(sensorName(s)))],
                onChanged: (s) => setState(() {
                  sensor = s;
                  range = null;
                }),
              ),
              DropdownButton<int>(
                value: chosenRange,
                items: [
                  for (final c in ranges)
                    DropdownMenuItem(
                      value: c.range,
                      child: Text('${c.rangeLabel}${c.range == inUse ? ' (in use)' : ''}'),
                    ),
                ],
                onChanged: (r) => setState(() => range = r),
              ),
            ],
          ),
          const SizedBox(height: 8),
          Text(
            cal.own
                ? "The device's own, read from ${calibrationSource(cal.source)}"
                      "${cal.calibratedAtMs > 0 ? ', calibrated ${DateTime.fromMillisecondsSinceEpoch(cal.calibratedAtMs.round()).toLocal().toString().substring(0, 19)}' : ''}"
                : 'The defaults: the device was never calibrated at this range',
            style: theme.textTheme.bodyMedium,
          ),
          const SizedBox(height: 12),
          grid('Offset (raw counts), x y z', 0, 3, 3),
          grid('Sensitivity (counts per unit), x y z', 3, 3, 3),
          grid('Alignment, row by row', 6, 3, 9),
          const SizedBox(height: 8),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilledButton(
                onPressed: f.ready && values != null
                    ? () => unawaited(
                        d.writeCalibration(
                          cal.sensorId,
                          cal.range,
                          CalibrationValues(
                            offset: values.sublist(0, 3),
                            sensitivity: values.sublist(3, 6),
                            alignment: values.sublist(6, 15),
                          ),
                        ),
                      )
                    : null,
                child: const Text('Write'),
              ),
              OutlinedButton(
                onPressed: () => setState(() => _fill(cal.defaults)),
                child: const Text('Put the defaults in'),
              ),
              OutlinedButton(onPressed: () => setState(() => _fill(cal.inForce)), child: const Text('Revert')),
            ],
          ),
          if (values == null) Text('Every value must be a number.', style: TextStyle(color: theme.colorScheme.error)),
          if (f.configurationResult != null) ...[
            const SizedBox(height: 8),
            Text(f.configurationResult!, style: theme.textTheme.bodySmall),
          ],
          const SizedBox(height: 12),
          Text(
            'The device rebuilds its calibrations from its configuration when a configuration is written, '
            'so write a calibration after a configuration, not before. The device refuses a write while it '
            'is logging.',
            style: theme.textTheme.bodySmall,
          ),
        ],
      );
    },
  );
}
