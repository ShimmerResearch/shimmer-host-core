// The event log: what each device reported and what the app did, filtered to errors, or warnings
// and errors; copied or saved.

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../kit/capture_model.dart';
import '../kit/event_log.dart';
import '../kit/recording.dart';
import 'home.dart';

class LogView extends StatefulWidget {
  const LogView(this.model, {super.key});
  final CaptureModel model;

  @override
  State<LogView> createState() => _LogViewState();
}

class _LogViewState extends State<LogView> {
  LogLevel minimum = LogLevel.info;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final entries = widget.model.log.where((e) => e.level.index >= minimum.index).toList();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.all(8),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              SegmentedButton<LogLevel>(
                segments: const [
                  ButtonSegment(value: LogLevel.info, label: Text('All')),
                  ButtonSegment(value: LogLevel.warning, label: Text('Warnings and errors')),
                  ButtonSegment(value: LogLevel.error, label: Text('Errors')),
                ],
                selected: {minimum},
                onSelectionChanged: (s) => setState(() => minimum = s.first),
              ),
              OutlinedButton(
                onPressed: () => Clipboard.setData(ClipboardData(text: widget.model.logText(minimum: minimum))),
                child: const Text('Copy'),
              ),
              OutlinedButton(
                onPressed: () async {
                  final folder = widget.model.folder;
                  await folder.create(recursive: true);
                  final file = File(
                    '${folder.path}/${deviceFileName('shimmer-capture-log', device: 'all', started: DateTime.now(), extension: 'txt')}',
                  );
                  await file.writeAsString(widget.model.logText(minimum: minimum));
                  if (context.mounted) toast(context, 'Saved ${file.path}');
                },
                child: const Text('Save'),
              ),
            ],
          ),
        ),
        Expanded(
          child: ListView.builder(
            reverse: true,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            itemCount: entries.length,
            itemBuilder: (context, i) {
              final e = entries[entries.length - 1 - i];
              final color = switch (e.level) {
                LogLevel.error => theme.colorScheme.error,
                LogLevel.warning => Colors.orange.shade800,
                LogLevel.info => null,
              };
              return SelectableText(
                e.line,
                style: TextStyle(fontFamily: 'Menlo', fontSize: 11.5, color: color),
              );
            },
          ),
        ),
      ],
    );
  }
}
