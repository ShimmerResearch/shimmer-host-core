// The chosen device: what it shows besides its row (battery, status, what its firmware has, MAC,
// Bluetooth module, clock, factory test, clock drift) and every command, enabled where
// bindings/CAPTURE.md says.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:shimmer_logandstream/shimmer_logandstream.dart' as sls;

import '../kit/capture_model.dart';
import '../kit/clock.dart';
import '../kit/device.dart';
import '../kit/figures.dart';
import '../kit/markers.dart';
import 'home.dart';
import 'views/calibration_view.dart';
import 'views/configure_view.dart';
import 'views/markers_view.dart';
import 'views/module_view.dart';
import 'views/names_view.dart';
import 'views/sd_card_view.dart';

class DevicePanel extends StatelessWidget {
  const DevicePanel(this.model, {super.key});
  final CaptureModel model;

  @override
  Widget build(BuildContext context) {
    final target = model.chosenTarget;
    final d = model.selected;
    if (target == null) {
      return const Card(
        child: Padding(padding: EdgeInsets.all(16), child: Text('Choose a device.')),
      );
    }
    if (d == null) {
      return Card(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(target.name, style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 8),
              FilledButton(onPressed: () => model.connect(target), child: const Text('Connect')),
            ],
          ),
        ),
      );
    }
    final f = d.figures();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [_Commands(model, d, f), const SizedBox(height: 8), _Details(model, d, f)],
    );
  }
}

class _Section extends StatelessWidget {
  const _Section(this.title, this.children);
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: 10),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(title, style: Theme.of(context).textTheme.labelLarge),
        const SizedBox(height: 4),
        Wrap(spacing: 6, runSpacing: 6, crossAxisAlignment: WrapCrossAlignment.center, children: children),
      ],
    ),
  );
}

class _Commands extends StatelessWidget {
  const _Commands(this.model, this.d, this.f);
  final CaptureModel model;
  final Device d;
  final DeviceFigures f;

  @override
  Widget build(BuildContext context) {
    final ready = f.ready && f.busy == null && !f.updatingModule;
    final readyOrStreaming = (f.ready || f.streaming) && f.busy == null && !f.updatingModule;
    final connected = f.connected;
    Widget button(String label, VoidCallback? onPressed) => OutlinedButton(onPressed: onPressed, child: Text(label));
    void run(Future<void> Function() body) => unawaited(body());
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Expanded(child: Text(f.name, style: Theme.of(context).textTheme.titleMedium)),
                if (f.ended)
                  FilledButton(onPressed: () => model.connect(d.target), child: const Text('Connect again'))
                else
                  OutlinedButton(
                    onPressed: connected ? () => run(d.disconnect) : null,
                    child: const Text('Disconnect'),
                  ),
              ],
            ),
            if (f.busy != null)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: Row(
                  children: [
                    const SizedBox.square(dimension: 14, child: CircularProgressIndicator(strokeWidth: 2)),
                    const SizedBox(width: 8),
                    Expanded(child: Text('${f.busy} holds the device until it ends; every other command waits.')),
                  ],
                ),
              ),
            _Section('Stream', [
              FilledButton(onPressed: ready ? () => run(d.startStreaming) : null, child: const Text('Start')),
              button('Stop', f.streaming ? () => run(d.stopStreaming) : null),
              if (f.recording == null)
                button('Record to CSV', f.streaming ? () => model.startRecording(d) : null)
              else
                FilledButton.tonal(
                  onPressed: () => run(d.stopRecording),
                  child: Text('Stop recording (${f.recordedRows})'),
                ),
            ]),
            if (f.recording != null)
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: SelectableText(f.recording!, style: Theme.of(context).textTheme.bodySmall),
              ),
            _Section('Read', [
              button('Battery', readyOrStreaming ? () => run(d.readBattery) : null),
              button('Status', readyOrStreaming ? () => run(d.readStatus) : null),
              button('Clock', ready ? () => run(d.readClock) : null),
              button('Bluetooth module', ready ? () => run(d.readBluetoothModule) : null),
            ]),
            _Section('Configure', [
              _Menu<double>(
                label: 'Sampling rate',
                enabled: ready,
                items: {for (final hz in CaptureModel.samplingRates) hz: '$hz Hz'},
                onSelected: (hz) => run(() => d.setSamplingRate(hz)),
              ),
              button(
                'Configure...',
                connected ? () => openView(context, (_) => ConfigureView(model, d), title: 'Configure') : null,
              ),
              button(
                'Calibration...',
                connected ? () => openView(context, (_) => CalibrationView(model, d), title: 'Calibration') : null,
              ),
              button(
                'Names...',
                connected ? () => openView(context, (_) => NamesView(model, d), title: 'Names') : null,
              ),
            ]),
            if (f.configurationResult != null)
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text(f.configurationResult!, style: Theme.of(context).textTheme.bodySmall),
              ),
            _Section('Device', [
              button('Set clock', ready ? () => run(d.setClock) : null),
              button('Toggle red LED', readyOrStreaming ? () => run(d.toggleLed) : null),
              button('Start logging', ready ? () => run(d.startLogging) : null),
              button('Stop logging', ready ? () => run(d.stopLogging) : null),
              button('Update SD config file', ready ? () => run(d.updateSdLogConfig) : null),
              button(
                'Event markers and audio...',
                connected
                    ? () => openView(context, (_) => MarkersView(model, d), title: 'Event markers and audio')
                    : null,
              ),
              button(
                'SD card...',
                connected ? () => openView(context, (_) => SdCardView(model, d), title: 'SD card') : null,
              ),
              button(
                'Bluetooth module update...',
                connected
                    ? () => openView(context, (_) => ModuleView(model, d), title: "Bluetooth module's update")
                    : null,
              ),
            ]),
            _Section('Tests', [
              _Menu<int>(
                label: 'Data-rate test',
                enabled: ready,
                items: {for (final s in CaptureModel.dataRateSeconds) s: '$s s'},
                onSelected: (s) => run(() => d.dataRateTest(s)),
              ),
              _Menu<int>(
                label: 'Factory self-test',
                enabled: ready,
                items: {for (var i = 0; i < factoryTestSuites.length; i++) i: factoryTestSuites[i]},
                onSelected: (suite) => run(() => d.factoryTest(suite)),
              ),
              if (f.measuringDrift)
                FilledButton.tonal(onPressed: d.stopDrift, child: const Text('Stop clock drift'))
              else
                _Menu<double>(
                  label: 'Clock drift',
                  enabled: ready,
                  items: {for (final s in CaptureModel.driftSeconds) s: 'every ${s.round()} s'},
                  onSelected: d.startDrift,
                ),
              button(
                'Save clock drift',
                (f.drift?.samples.isNotEmpty ?? false)
                    ? () => run(() async {
                        final file = await d.saveDrift(model.folder);
                        if (context.mounted) toast(context, 'Saved ${file.path}');
                      })
                    : null,
              ),
            ]),
          ],
        ),
      ),
    );
  }
}

/// A button that opens a menu of choices.
class _Menu<T> extends StatelessWidget {
  const _Menu({required this.label, required this.enabled, required this.items, required this.onSelected});
  final String label;
  final bool enabled;
  final Map<T, String> items;
  final void Function(T value) onSelected;

  @override
  Widget build(BuildContext context) => MenuAnchor(
    menuChildren: [
      for (final e in items.entries) MenuItemButton(onPressed: () => onSelected(e.key), child: Text(e.value)),
    ],
    builder: (context, controller, _) => OutlinedButton.icon(
      onPressed: enabled ? () => controller.isOpen ? controller.close() : controller.open() : null,
      icon: const Icon(Icons.arrow_drop_down, size: 18),
      label: Text(label),
    ),
  );
}

/// Opens a view: a side sheet on a wide window, a page on a narrow one.
void openView(BuildContext context, WidgetBuilder builder, {required String title}) {
  final wide = MediaQuery.sizeOf(context).width >= 900;
  if (wide) {
    showDialog<void>(
      context: context,
      builder: (context) => Dialog(
        insetPadding: const EdgeInsets.all(32),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 900, maxHeight: 820),
          child: Scaffold(
            appBar: AppBar(title: Text(title), automaticallyImplyLeading: false, actions: const [CloseButton()]),
            body: builder(context),
          ),
        ),
      ),
    );
  } else {
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => Scaffold(
          appBar: AppBar(title: Text(title)),
          body: builder(context),
        ),
      ),
    );
  }
}

class _Details extends StatelessWidget {
  const _Details(this.model, this.d, this.f);
  final CaptureModel model;
  final Device d;
  final DeviceFigures f;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final rows = <(String, String)>[];
    final b = f.batteryDetail;
    if (b != null) {
      final charger = switch (b.chargerStatus) {
        0xC0 => 'suspended',
        0x40 => 'fully charged',
        0x80 => 'charging',
        0x00 => 'bad battery',
        final s => '0x${s.toRadixString(16)}',
      };
      rows.add((
        'Battery',
        '${b.volts.toStringAsFixed(2)} V, ${b.percent < 0 ? '-' : '${b.percent.toStringAsFixed(0)} %'}, $charger',
      ));
    }
    final s = f.status;
    if (s != null) {
      String flag(bool on, String name) => on ? name : '';
      final on = [
        flag(s.docked, 'docked'),
        flag(s.sensing, 'sensing'),
        flag(s.rtcSet, 'RTC set'),
        flag(s.sdLogging, 'SD logging'),
        flag(s.streaming, 'streaming'),
        flag(s.sdPresent, 'SD card in'),
        flag(s.sdError, 'SD error'),
        flag(s.redLedOn, 'red LED on'),
        flag(s.usbPluggedIn ?? false, 'USB'),
      ].where((x) => x.isNotEmpty).join(', ');
      rows.add(('Status', on.isEmpty ? 'nothing set' : on));
    }
    // The status's two audio flags, where the firmware records audio; and what the probes said.
    final String? audio = audioFlags(s, f.audio);
    if (audio != null) rows.add(('Audio', audio));
    rows.add(('Firmware has', 'event markers: ${asked(f.eventChannel)}; audio recording: ${asked(f.audio)}'));
    rows.add(('MAC address', f.macAddress ?? '-'));
    if (f.bluetoothModule != null) rows.add(('Bluetooth module', f.bluetoothModule!.trim()));
    final c = f.clock;
    if (c != null) {
      final device = DateTime.fromMillisecondsSinceEpoch(c.deviceMs.round()).toLocal();
      rows.add((
        'Clock',
        '${device.toString().substring(0, 23)} (local), ${clockDifference(c.offsetMs)} from this computer\'s, '
            'round trip ${c.roundTripMs.toStringAsFixed(0)} ms',
      ));
    }
    if (f.dataRateMessage != null) {
      rows.add((
        'Data rate',
        '${f.dataRateMessage}${f.dataRateSteadyKiBs == null ? '' : '; steady ${f.dataRateSteadyKiBs!.toStringAsFixed(1)} KiB/s from 1 s in'}',
      ));
    } else if (f.dataRate != null) {
      rows.add(('Data rate', f.dataRate!));
    }
    final drift = f.drift;
    if (drift != null) {
      final slope = drift.slope;
      rows.add((
        'Clock drift',
        slope.isNaN
            ? '${drift.samples.length} sample(s): measuring'
            : '${(slope * 1e6).toStringAsFixed(1)} ppm, ${(slope * 86400).toStringAsFixed(3)} s a day; '
                  '${drift.current.length} samples over ${drift.seconds.toStringAsFixed(0)} s',
      ));
    }
    final ft = f.factoryTest;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Device', style: theme.textTheme.titleSmall),
            const SizedBox(height: 4),
            Text(f.hardware ?? (f.connecting ? 'connecting...' : '-'), style: theme.textTheme.bodySmall),
            const SizedBox(height: 6),
            for (final (k, v) in rows)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(width: 120, child: Text(k, style: theme.textTheme.labelMedium)),
                    Expanded(child: SelectableText(v, style: theme.textTheme.bodySmall)),
                  ],
                ),
              ),
            if (ft != null) ...[
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: Text(
                      'Factory test: ${factoryTestSummary(ft)}',
                      style: theme.textTheme.labelLarge?.copyWith(
                        color: ft.verdict == sls.FactoryTestVerdict.fail ? theme.colorScheme.error : null,
                      ),
                    ),
                  ),
                  IconButton(
                    tooltip: 'Copy the report',
                    icon: const Icon(Icons.copy, size: 18),
                    onPressed: () => Clipboard.setData(ClipboardData(text: ft.report)),
                  ),
                  IconButton(
                    tooltip: 'Save the report',
                    icon: const Icon(Icons.save_alt, size: 18),
                    onPressed: () async {
                      final file = await d.saveFactoryReport(model.folder);
                      if (context.mounted) toast(context, 'Saved ${file.path}');
                    },
                  ),
                ],
              ),
              Container(
                constraints: const BoxConstraints(maxHeight: 240),
                width: double.infinity,
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: theme.colorScheme.surfaceContainerHighest,
                  borderRadius: BorderRadius.circular(6),
                ),
                child: SingleChildScrollView(child: _Report(ft.report)),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

/// The factory test's report, with PASS, FAIL and WARNING picked out.
class _Report extends StatelessWidget {
  const _Report(this.text);
  final String text;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final spans = <TextSpan>[];
    final mark = RegExp(r'PASS|FAIL|WARNING');
    var at = 0;
    for (final m in mark.allMatches(text)) {
      spans.add(TextSpan(text: text.substring(at, m.start)));
      final color = switch (m[0]) {
        'PASS' => Colors.green.shade700,
        'FAIL' => scheme.error,
        _ => Colors.orange.shade800,
      };
      spans.add(
        TextSpan(
          text: m[0],
          style: TextStyle(color: color, fontWeight: FontWeight.bold),
        ),
      );
      at = m.end;
    }
    spans.add(TextSpan(text: text.substring(at)));
    return SelectableText.rich(
      TextSpan(
        style: const TextStyle(fontFamily: 'Menlo', fontSize: 11),
        children: spans,
      ),
    );
  }
}
