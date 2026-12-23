// The names view (bindings/CAPTURE.md): the names the device advertises, read, each field previewed
// as the device will show it, written and read back; the stock names restored; the reboot on
// disconnect armed.

import 'package:flutter/material.dart';
import 'package:shimmer_host_core/logandstream.dart';

import '../../kit/capture_model.dart';
import '../../kit/device.dart';
import '../../kit/names_card.dart';

const _labels = {
  NameField.btClassic: 'Bluetooth Classic',
  NameField.ble: 'BLE',
  NameField.usbProduct: 'USB product',
  NameField.usbManufacturer: 'USB manufacturer',
};

class NamesView extends StatefulWidget {
  const NamesView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  State<NamesView> createState() => _NamesViewState();
}

class _NamesViewState extends State<NamesView> {
  final controllers = {for (final f in NameField.values) f: TextEditingController()};

  NamesCard get card => widget.model.namesCard(widget.device);

  @override
  void initState() {
    super.initState();
    _fromCard();
  }

  void _fromCard() {
    for (final f in NameField.values) {
      controllers[f]!.text = card.typed[f]!;
    }
  }

  @override
  void dispose() {
    for (final c in controllers.values) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _do(Future<String?> Function() body) async {
    await body();
    if (mounted) setState(_fromCard);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.model,
    builder: (context, _) {
      final theme = Theme.of(context);
      final c = card;
      final idle = !c.busy && widget.device.figures().ready;
      final record = c.record;
      final writtenBy = c.writtenBy;
      final result = c.result;
      return ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              FilledButton(onPressed: idle ? () => _do(c.read) : null, child: const Text('Read')),
              if (record != null)
                Text(
                  !record.valid
                      ? 'Not valid: the device uses its stock names'
                      : c.stock
                      ? 'The stock names'
                      : "The device's own names",
                ),
              if (writtenBy != null) Text(writtenBy, style: theme.textTheme.bodySmall),
              if (c.busy) const SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2)),
            ],
          ),
          const SizedBox(height: 16),
          for (final field in NameField.values)
            () {
              final check = c.check(field);
              return Padding(
                padding: const EdgeInsets.only(bottom: 12),
                child: TextField(
                  controller: controllers[field],
                  enabled: record != null,
                  decoration: InputDecoration(
                    labelText: '${_labels[field]} (at most ${check.limit} characters)',
                    border: const OutlineInputBorder(),
                    helperText: check.problem == null ? 'Shows as ${check.preview}' : null,
                    errorText: record != null ? check.problem : null,
                  ),
                  onChanged: (text) => setState(() => c.typed[field] = text),
                ),
              );
            }(),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilledButton(onPressed: idle && c.writable ? () => _do(c.write) : null, child: const Text('Write')),
              OutlinedButton(
                onPressed: idle ? () => _do(c.restoreStock) : null,
                child: const Text('Restore the stock names'),
              ),
              OutlinedButton(
                onPressed: idle ? () => _do(c.armReboot) : null,
                child: const Text('Reboot on disconnect'),
              ),
            ],
          ),
          if (result != null) ...[
            const SizedBox(height: 12),
            Text(result.message, style: TextStyle(color: result.complete ? null : theme.colorScheme.error)),
          ],
          const SizedBox(height: 12),
          Text(
            'The device takes new names only at its next Bluetooth start: arm the reboot on disconnect, '
            'or restart it. It refuses a write while it is logging.',
            style: theme.textTheme.bodySmall,
          ),
        ],
      );
    },
  );
}
