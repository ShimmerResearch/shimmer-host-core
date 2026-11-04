// The window: the devices found, the device table, the chosen device with its commands, and the
// plot, the Reception chart and the log.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:shimmer_logandstream/shimmer_logandstream.dart' as sls;

import '../kit/capture_model.dart';
import '../kit/device.dart';
import '../kit/figures.dart';
import 'charts.dart';
import 'device_panel.dart';
import 'log_view.dart';

class HomePage extends StatelessWidget {
  const HomePage(this.model, {super.key});
  final CaptureModel model;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: model,
    builder: (context, _) => LayoutBuilder(
      builder: (context, box) {
        final wide = box.maxWidth >= 1100;
        final devices = DevicesPane(model);
        return Scaffold(
          appBar: AppBar(
            title: const Text('Shimmer Capture'),
            actions: [
              IconButton(
                tooltip: 'Copy summary',
                icon: const Icon(Icons.content_copy),
                onPressed: () {
                  Clipboard.setData(ClipboardData(text: model.summary()));
                  toast(context, "Copied the devices' figures, the platform and the library's version");
                },
              ),
              const SizedBox(width: 8),
            ],
          ),
          drawer: wide ? null : Drawer(child: SafeArea(child: devices)),
          body: SafeArea(
            child: wide
                ? Row(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      SizedBox(width: 300, child: devices),
                      const VerticalDivider(width: 1),
                      Expanded(child: _Main(model, wide: true)),
                    ],
                  )
                : _Main(model, wide: false),
          ),
        );
      },
    ),
  );
}

void toast(BuildContext context, String text) =>
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text), duration: const Duration(seconds: 4)));

/// The devices to connect, and the commands on all of them.
class DevicesPane extends StatelessWidget {
  const DevicesPane(this.model, {super.key});
  final CaptureModel model;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('Devices', style: theme.textTheme.titleMedium),
          const SizedBox(height: 8),
          FilledButton.tonalIcon(
            onPressed: model.scanning ? null : () => unawaited(model.scan()),
            icon: model.scanning
                ? const SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2))
                : const Icon(Icons.bluetooth_searching),
            label: Text(model.scanning ? 'Scanning...' : 'Scan for BLE'),
          ),
          const SizedBox(height: 6),
          Text(model.findStatus, style: theme.textTheme.bodySmall),
          const SizedBox(height: 8),
          Expanded(
            child: ListView(
              children: [
                for (final t in model.targets)
                  _TargetTile(
                    target: t,
                    device: model.deviceFor(t.id),
                    chosen: model.chosen == t.id,
                    onChoose: () => model.choose(t.id),
                    onConnect: () => model.connect(t),
                  ),
              ],
            ),
          ),
          const Divider(),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              OutlinedButton(onPressed: model.startAll, child: const Text('Start all')),
              OutlinedButton(onPressed: model.stopAll, child: const Text('Stop all')),
              OutlinedButton(onPressed: model.disconnectAll, child: const Text('Disconnect all')),
              OutlinedButton(onPressed: model.removeEnded, child: const Text('Remove ended')),
            ],
          ),
        ],
      ),
    );
  }
}

class _TargetTile extends StatelessWidget {
  const _TargetTile({
    required this.target,
    required this.device,
    required this.chosen,
    required this.onChoose,
    required this.onConnect,
  });
  final Target target;
  final Device? device;
  final bool chosen;
  final VoidCallback onChoose;
  final VoidCallback onConnect;

  @override
  Widget build(BuildContext context) {
    final f = device?.figures();
    final connected = f != null && (f.connected || f.connecting);
    final state = f == null
        ? null
        : f.connecting
        ? 'CONNECTING'
        : f.ended
        ? 'ENDED'
        : f.state == null
        ? null
        : stateName(f.state!);
    return Card(
      elevation: 0,
      color: chosen ? Theme.of(context).colorScheme.secondaryContainer : null,
      child: ListTile(
        dense: true,
        leading: Icon(target.transport == Transport.recorded ? Icons.play_circle_outline : Icons.bluetooth),
        title: Text(target.name),
        subtitle: Text([target.transport.label, ?state].join(' · ')),
        onTap: onChoose,
        trailing: connected ? const Icon(Icons.link) : TextButton(onPressed: onConnect, child: const Text('Connect')),
      ),
    );
  }
}

class _Main extends StatelessWidget {
  const _Main(this.model, {required this.wide});
  final CaptureModel model;
  final bool wide;

  @override
  Widget build(BuildContext context) {
    final table = DeviceTable(model);
    final panel = DevicePanel(model);
    final tabs = _Tabs(model);
    if (!wide) {
      return ListView(
        padding: const EdgeInsets.all(8),
        children: [
          table,
          const SizedBox(height: 8),
          panel,
          const SizedBox(height: 8),
          SizedBox(height: 520, child: tabs),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 220),
          child: SingleChildScrollView(padding: const EdgeInsets.all(8), child: table),
        ),
        const Divider(height: 1),
        Expanded(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(
                width: 420,
                child: SingleChildScrollView(padding: const EdgeInsets.all(8), child: panel),
              ),
              const VerticalDivider(width: 1),
              Expanded(child: tabs),
            ],
          ),
        ),
      ],
    );
  }
}

class _Tabs extends StatelessWidget {
  const _Tabs(this.model);
  final CaptureModel model;

  @override
  Widget build(BuildContext context) => DefaultTabController(
    length: 3,
    child: Column(
      children: [
        const TabBar(
          tabs: [
            Tab(text: 'Plot'),
            Tab(text: 'Reception'),
            Tab(text: 'Log'),
          ],
        ),
        Expanded(
          child: TabBarView(
            physics: const NeverScrollableScrollPhysics(),
            children: [PlotView(model), ReceptionView(model), LogView(model)],
          ),
        ),
      ],
    ),
  );
}

/// A row per device, with the figures bindings/CAPTURE.md names.
class DeviceTable extends StatelessWidget {
  const DeviceTable(this.model, {super.key});
  final CaptureModel model;

  @override
  Widget build(BuildContext context) {
    if (model.devices.isEmpty) {
      return const Padding(
        padding: EdgeInsets.all(16),
        child: Text('No device connected. Connect the recorded sensor, or scan for a Shimmer.'),
      );
    }
    final theme = Theme.of(context);
    const columns = [
      'Device',
      'Link',
      'State',
      'Rate Hz',
      'Rx /s',
      'Samples',
      'Missing',
      'Reception',
      'PRR',
      'Delay ms',
      'Last sample',
      'Battery',
      'Link lost',
      'Errors',
      'Data rate',
      'Hardware / firmware',
    ];
    return SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: DataTable(
        showCheckboxColumn: false,
        headingRowHeight: 32,
        dataRowMinHeight: 28,
        dataRowMaxHeight: 36,
        columnSpacing: 18,
        columns: [for (final c in columns) DataColumn(label: Text(c))],
        rows: [
          for (final d in model.devices)
            () {
              final f = d.figures();
              final last = f.sinceLastMs;
              return DataRow(
                selected: model.chosen == d.target.id,
                color: f.ended ? WidgetStatePropertyAll(theme.disabledColor.withValues(alpha: 0.06)) : null,
                onSelectChanged: (_) => model.choose(d.target.id),
                cells: [
                  DataCell(Text(f.name)),
                  DataCell(Text(f.link)),
                  DataCell(_StateChip(f)),
                  DataCell(Text(formatted(f.rateHz, 1))),
                  DataCell(Text(f.rxPerSecond.toStringAsFixed(0))),
                  DataCell(Text('${f.samples}')),
                  DataCell(Text('${f.missing}')),
                  DataCell(Text(f.reception.isNaN ? '-' : '${f.reception.toStringAsFixed(2)} %')),
                  DataCell(Text(f.prr.isNaN ? '-' : '${f.prr.toStringAsFixed(1)} %')),
                  DataCell(Text('${formatted(f.delayMs, 0)} / ${formatted(f.worstDelayMs, 0)}')),
                  DataCell(
                    Text(
                      last == null ? '-' : '${(last / 1000).toStringAsFixed(1)} s ago${f.stalled ? ' (stalled)' : ''}',
                      style: f.stalled ? TextStyle(color: theme.colorScheme.error) : null,
                    ),
                  ),
                  DataCell(Text(f.battery.isNaN || f.battery < 0 ? '-' : '${f.battery.toStringAsFixed(0)} %')),
                  DataCell(Text('${f.linkLost}')),
                  DataCell(
                    Tooltip(
                      message: f.lastError ?? '',
                      child: Text(
                        '${f.errors}',
                        style: f.errors > 0 ? TextStyle(color: theme.colorScheme.error) : null,
                      ),
                    ),
                  ),
                  DataCell(Text(f.dataRate ?? '-')),
                  DataCell(Text(f.hardware ?? '-')),
                ],
              );
            }(),
        ],
      ),
    );
  }
}

class _StateChip extends StatelessWidget {
  const _StateChip(this.f);
  final DeviceFigures f;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = f.connecting
        ? 'CONNECTING'
        : f.ended
        ? 'ENDED'
        : f.state == null
        ? '-'
        : stateName(f.state!);
    final color = switch (f.state) {
      _ when f.ended => scheme.outline,
      sls.State.streaming => Colors.green.shade600,
      sls.State.ready => scheme.primary,
      sls.State.failed => scheme.error,
      _ => scheme.tertiary,
    };
    return Text(
      text,
      style: TextStyle(color: color, fontWeight: FontWeight.w600, fontFeatures: const [FontFeature.tabularFigures()]),
    );
  }
}
