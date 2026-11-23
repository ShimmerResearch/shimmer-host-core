// The event markers and audio view (bindings/CAPTURE.md): whether the firmware has the event
// markers and records audio, as the probes at READY answered; the markers turned on and off, and
// listed as they arrive, the newest first; the list saved as CSV; an event file, a WAV or a
// fingerprint file opened from this host and what the library read of it shown; and the event
// channel's status and the audio recorder's read. Their settings are in the configuration editor.

import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import '../../kit/capture_model.dart';
import '../../kit/device.dart';
import '../../kit/figures.dart';
import '../../kit/markers.dart';

class MarkersView extends StatefulWidget {
  const MarkersView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  State<MarkersView> createState() => _MarkersViewState();
}

class _MarkersViewState extends State<MarkersView> {
  /// The file last opened: what the library read of it, or its refusal.
  OpenedFile? opened;

  /// Where the list was last saved, or why it was not.
  String? saved;

  /// Opens a file from this host: an event file (no extension), a WAV or a fingerprint file.
  Future<void> _open() async {
    final XFile? file = await openFile();
    if (file == null) return;
    final List<int> bytes = await File(file.path).readAsBytes();
    final OpenedFile result = widget.device.openFile(file.name, bytes);
    if (mounted) setState(() => opened = result);
  }

  /// Saves the list as CSV where a recording is saved.
  void _save() {
    String text;
    try {
      text = 'Saved to ${widget.device.saveMarkersCsv(widget.model.folder).path}';
    } catch (e) {
      text = '$e';
    }
    setState(() => saved = text);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.model,
    builder: (context, _) {
      final ThemeData theme = Theme.of(context);
      final Device d = widget.device;
      final OpenedFile? file = opened;
      final String? savedTo = saved;
      final DeviceFigures f = d.figures();
      final bool idle = f.ready && f.busy == null;
      // From READY, and each only where its probe said yes.
      final bool events = idle && f.eventChannel == true;
      final bool audio = idle && f.audio == true;
      final String? flags = audioFlags(f.status, f.audio);
      final EventMarkers markers = d.markers;
      final String? stream = f.eventStream;
      final String? eventStatus = f.eventStatus;
      final String? audioStatus = f.audioStatus;
      return ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text('The firmware has event markers: ${asked(f.eventChannel)}; audio recording: ${asked(f.audio)}.'),
          if (flags != null) Text(flags),
          const SizedBox(height: 4),
          Text(
            'Asked once, when the device is READY. Their settings are in Configure..., where the firmware has '
            'them: Button Mode, What Else Starts Logging and Record TTL Input; Audio Recording and Sound Level.',
            style: theme.textTheme.bodySmall,
          ),
          const SizedBox(height: 16),
          Text('Event markers', style: theme.textTheme.titleSmall),
          const SizedBox(height: 4),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              FilledButton(
                onPressed: events ? () => unawaited(d.setEventStream(true)) : null,
                child: const Text('Markers on'),
              ),
              OutlinedButton(
                onPressed: events ? () => unawaited(d.setEventStream(false)) : null,
                child: const Text('Markers off'),
              ),
              OutlinedButton(onPressed: d.clearMarkers, child: const Text('Clear')),
              OutlinedButton(
                onPressed: markers.all.isEmpty ? null : _save,
                child: const Text('Save as CSV'),
              ),
              OutlinedButton(onPressed: () => unawaited(_open()), child: const Text('Open a file...')),
              Text(f.eventStreaming ? 'On: the device sends each record' : 'Off'),
            ],
          ),
          const SizedBox(height: 6),
          if (stream != null) Text(stream, style: theme.textTheme.bodySmall),
          if (savedTo != null) Text(savedTo, style: theme.textTheme.bodySmall),
          if (file != null)
            SelectableText(
              file.lines.join('\n'),
              style: theme.textTheme.bodySmall?.copyWith(
                fontFamily: 'monospace',
                color: file.refused ? theme.colorScheme.error : null,
              ),
            ),
          Text(markers.summary, style: theme.textTheme.bodySmall),
          const SizedBox(height: 4),
          for (final Marker m in markers.records)
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(width: 60, child: Text('${m.seq}')),
                SizedBox(width: 170, child: Text('${m.seconds.toStringAsFixed(3)} s')),
                Expanded(child: Text(m.text)),
              ],
            ),
          const SizedBox(height: 16),
          Text('Status', style: theme.textTheme.titleSmall),
          const SizedBox(height: 4),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              OutlinedButton(
                onPressed: events ? () => unawaited(d.readEventStatus()) : null,
                child: const Text('Read event status'),
              ),
              OutlinedButton(
                onPressed: audio ? () => unawaited(d.readAudioStatus()) : null,
                child: const Text('Read audio status'),
              ),
            ],
          ),
          const SizedBox(height: 6),
          if (eventStatus != null) Text('Event channel: $eventStatus'),
          if (audioStatus != null) Text('Audio recorder: $audioStatus'),
          const SizedBox(height: 12),
          Text(
            'The markers and both status reads are from READY, each only where the firmware has it. Once on, the '
            'device sends every button and TTL record on this connection, in any state, until they are turned off '
            'or the link drops; while it streams, each edge and each loss of edges is drawn on the plot at its time. '
            'Save as CSV writes every record since Clear where recordings go. Open a file reads an event file (no '
            'extension: its records replace the list until a record arrives live), a WAV (.WAV) or a fingerprint '
            'file (.AFP), copied off the card or downloaded with its session.',
            style: theme.textTheme.bodySmall,
          ),
        ],
      );
    },
  );
}
