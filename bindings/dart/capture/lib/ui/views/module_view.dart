// The Bluetooth module's update (bindings/CAPTURE.md): a Shimmer3R's IF820 updated over BLE with an
// image the user picks; nothing is bundled.

import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import '../../kit/capture_model.dart';
import '../../kit/cards.dart';
import '../../kit/configure.dart';
import '../../kit/device.dart';

class ModuleView extends StatefulWidget {
  const ModuleView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  State<ModuleView> createState() => _ModuleViewState();
}

class _ModuleViewState extends State<ModuleView> {
  String? path;
  List<int>? image;

  /// The image chosen, as the view shows it: its name, its size and its CRC-32.
  String? chosen;
  String? problem;

  Device get d => widget.device;

  Future<void> _choose() async {
    final file = await openFile();
    if (file == null) return;
    final bytes = await File(file.path).readAsBytes();
    final String line = moduleImageChosen(File(file.path).uri.pathSegments.last, bytes);
    setState(() {
      path = file.path;
      image = bytes;
      chosen = line;
      problem = null;
    });
  }

  Future<void> _update() async {
    final bytes = image;
    if (bytes == null) return;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text("Update the Bluetooth module?"),
        content: Text(
          '${d.target.name} with ${File(path!).uri.pathSegments.last} (${byteCount(bytes.length)}). '
          'Once the module has taken it, it restarts, which ends the session.',
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Cancel')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('Update')),
        ],
      ),
    );
    if (ok == true) unawaited(d.updateModule(bytes));
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.model,
    builder: (context, _) {
      final theme = Theme.of(context);
      final f = d.figures();
      final blocked = d.moduleUpdateBlocked;
      final r = f.moduleResult;
      return ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Row(
            children: [
              Expanded(child: Text('Module: ${f.bluetoothModuleLabel ?? 'not read'}')),
              OutlinedButton(
                onPressed: f.ready && !f.updatingModule ? () => unawaited(d.readBluetoothModule()) : null,
                child: const Text('Read'),
              ),
            ],
          ),
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              OutlinedButton(onPressed: f.updatingModule ? null : _choose, child: const Text('Choose the image...')),
              if (chosen != null) Text(chosen!),
            ],
          ),
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            children: [
              FilledButton(onPressed: image != null && blocked == null ? _update : null, child: const Text('Update')),
              OutlinedButton(onPressed: f.updatingModule ? d.cancelModuleUpdate : null, child: const Text('Cancel')),
            ],
          ),
          if (blocked != null && !f.updatingModule) ...[
            const SizedBox(height: 6),
            Text('Not now: $blocked', style: theme.textTheme.bodySmall),
          ],
          if (f.updatingModule) ...[
            const SizedBox(height: 12),
            LinearProgressIndicator(value: f.moduleTotal > 0 ? f.moduleSent / f.moduleTotal : null),
            const SizedBox(height: 4),
            Text(
              '${byteCount(f.moduleSent)} of ${byteCount(f.moduleTotal)}${f.moduleStatus == null ? '' : ': ${f.moduleStatus}'}',
            ),
            Text(
              'Every other command waits. Cancel stops it before the image is verified.',
              style: theme.textTheme.bodySmall,
            ),
          ],
          if (r != null) ...[
            const SizedBox(height: 12),
            Text(
              r.complete
                  ? 'Taken: the module restarts, which ends the session. Connect again to read its new version.'
                  : r.cancelled
                  ? 'Cancelled: the module keeps its firmware.'
                  : 'Not updated: ${r.message}',
              style: TextStyle(color: r.complete ? Colors.green.shade700 : theme.colorScheme.error),
            ),
            Text(
              '${r.message}; ${byteCount(r.bytes)}, CRC-32 0x${r.crc32.toRadixString(16).padLeft(8, '0')}, '
              '${r.chunk}-byte writes, ${(r.durationMs / 1000).toStringAsFixed(1)} s',
              style: theme.textTheme.bodySmall,
            ),
          ],
          if (problem != null) Text(problem!, style: TextStyle(color: theme.colorScheme.error)),
        ],
      );
    },
  );
}
