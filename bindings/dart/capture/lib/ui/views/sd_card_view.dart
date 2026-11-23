// The SD card view (bindings/CAPTURE.md): a Shimmer3R's card over Bluetooth, its folders, a
// download of the files ticked (Consensys' backup layout, progress, abort, resume) with the files
// written beside each data file, and the verified deleted.

import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';

import '../../kit/capture_model.dart';
import '../../kit/configure.dart';
import '../../kit/device.dart';
import '../../kit/sd_card.dart';

class SdCardView extends StatefulWidget {
  const SdCardView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  State<SdCardView> createState() => _SdCardViewState();
}

class _SdCardViewState extends State<SdCardView> {
  String? problem;

  SdCard get card => widget.model.sdCard(widget.device);

  Future<void> _do(Future<String?> Function() body) async {
    final p = await body();
    if (mounted) setState(() => problem = p);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.model,
    builder: (context, _) {
      final theme = Theme.of(context);
      final c = card;
      final f = widget.device.figures();
      final idle = !c.busy && f.ready;
      final parts = c.at == '/' ? <String>[] : c.at.split('/');
      final p = c.progress;
      final run = c.run;
      return ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              FilledButton(onPressed: idle ? () => _do(c.open) : null, child: const Text('Read the card')),
              if (c.free != null)
                Text('${byteCount(c.free![0].round() * 1024)} free of ${byteCount(c.free![1].round() * 1024)}'),
              if (c.busy && p == null)
                const SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2)),
            ],
          ),
          if (problem != null) ...[
            const SizedBox(height: 8),
            Text(problem!, style: TextStyle(color: theme.colorScheme.error)),
          ],
          const SizedBox(height: 12),
          if (c.free != null) ...[
            Wrap(
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                TextButton(onPressed: idle ? () => _do(() => c.openFolder('/')) : null, child: const Text('/')),
                for (var i = 0; i < parts.length; i++) ...[
                  const Text(' / '),
                  TextButton(
                    onPressed: idle ? () => _do(() => c.openFolder(parts.sublist(0, i + 1).join('/'))) : null,
                    child: Text(parts[i]),
                  ),
                ],
              ],
            ),
            DataTable(
              headingRowHeight: 30,
              dataRowMinHeight: 26,
              dataRowMaxHeight: 32,
              columns: const [
                DataColumn(label: Text('')),
                DataColumn(label: Text('Name')),
                DataColumn(label: Text('Size'), numeric: true),
                DataColumn(label: Text('Last written')),
              ],
              rows: [
                for (final e in c.entries)
                  () {
                    final path = SdCard.child(c.at, e.name);
                    return DataRow(
                      cells: [
                        DataCell(
                          Checkbox(
                            value: c.selected.contains(path),
                            onChanged: e.nameTruncated || !idle
                                ? null
                                : (on) => setState(() => on == true ? c.selected.add(path) : c.selected.remove(path)),
                          ),
                        ),
                        DataCell(
                          e.directory && !e.nameTruncated
                              ? TextButton.icon(
                                  onPressed: idle ? () => _do(() => c.openFolder(path)) : null,
                                  icon: const Icon(Icons.folder, size: 16),
                                  label: Text(e.name),
                                )
                              : Text(e.name + (e.nameTruncated ? ' (name cut short)' : '')),
                        ),
                        DataCell(Text(e.directory ? '' : byteCount(e.size))),
                        DataCell(
                          Text(
                            e.modifiedMs == 0
                                ? '-'
                                : DateTime.fromMillisecondsSinceEpoch(
                                    e.modifiedMs,
                                    isUtc: true,
                                  ).toLocal().toString().substring(0, 19),
                          ),
                        ),
                      ],
                    );
                  }(),
              ],
            ),
            const SizedBox(height: 12),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Consensys backup layout'),
              subtitle: const Text(
                '<stamp>/<MAC>/<path on the card>, for "Import Data From Backup Directory"; the event files, WAVs '
                'and fingerprint files stay on the card. Off, they come with each data file, at their paths on '
                'the card.',
              ),
              value: c.consensys,
              onChanged: c.busy ? null : (v) => setState(() => c.consensys = v),
            ),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                FilledButton(
                  onPressed: idle && c.selected.isNotEmpty
                      ? () => _do(() => c.download(Directory('${widget.model.folder.path}/SD card')))
                      : null,
                  child: const Text('Download selected'),
                ),
                OutlinedButton(onPressed: p != null ? c.abort : null, child: const Text('Abort')),
                OutlinedButton(
                  onPressed: idle && c.resumable ? () => _do(c.resume) : null,
                  child: const Text('Resume'),
                ),
                OutlinedButton(
                  onPressed: idle && (run?.verified.isNotEmpty ?? false)
                      ? () async {
                          final ok = await showDialog<bool>(
                            context: context,
                            builder: (context) => AlertDialog(
                              title: const Text('Delete from the card?'),
                              content: Text(
                                '${run!.verified.length} verified file(s), and the folders they leave empty, '
                                'from ${widget.device.target.name}.',
                              ),
                              actions: [
                                TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Cancel')),
                                FilledButton(
                                  onPressed: () => Navigator.pop(context, true),
                                  child: const Text('Delete'),
                                ),
                              ],
                            ),
                          );
                          if (ok == true) await _do(c.deleteVerified);
                        }
                      : null,
                  child: const Text('Delete verified from the card'),
                ),
              ],
            ),
          ],
          if (p != null) ...[
            const SizedBox(height: 12),
            LinearProgressIndicator(value: p.total > 0 ? p.done / p.total : null),
            const SizedBox(height: 4),
            Text(
              '${p.path}: file ${p.index + 1} of ${p.count}, ${byteCount(p.done)} of ${byteCount(p.total)}, '
              '${byteCount(p.bytesPerSecond.round())}/s'
              '${p.secondsLeft.isNaN ? '' : ', ${p.secondsLeft.toStringAsFixed(0)} s left'}',
              style: theme.textTheme.bodySmall,
            ),
          ],
          if (run != null) ...[
            const SizedBox(height: 12),
            Text('The last download', style: theme.textTheme.titleSmall),
            Text(
              'Into ${run.consensys ? '${run.folder.path}/${run.stamp}' : run.folder.path}',
              style: theme.textTheme.bodySmall,
            ),
            if (run.consensys)
              Text(
                '${run.companionsLeft} companion file(s) (events/, audio/) left on the card',
                style: theme.textTheme.bodySmall,
              ),
            for (final why in run.unlisted)
              Text(why, style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.error)),
            for (final file in run.files)
              Text(
                '${file.path}: ${!run.done.contains(file.path)
                    ? 'not downloaded'
                    : run.verified.contains(file.path)
                    ? 'verified'
                    : 'downloaded, not verified (see the log)'}',
                style: theme.textTheme.bodySmall,
              ),
          ],
        ],
      );
    },
  );
}
