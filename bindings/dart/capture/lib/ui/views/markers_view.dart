// The event markers and audio view (bindings/CAPTURE.md): whether the firmware has the event
// markers and records audio, as the probes at READY answered; the markers turned on and off, and
// listed as they arrive, the newest first; and the event channel's status and the audio recorder's
// read. Their settings are in the configuration editor.

import 'dart:async';

import 'package:flutter/material.dart';

import '../../kit/capture_model.dart';
import '../../kit/device.dart';
import '../../kit/figures.dart';
import '../../kit/markers.dart';

class MarkersView extends StatelessWidget {
  const MarkersView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: model,
    builder: (context, _) {
      final ThemeData theme = Theme.of(context);
      final Device d = device;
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
              Text(f.eventStreaming ? 'On: the device sends each record' : 'Off'),
            ],
          ),
          const SizedBox(height: 6),
          if (stream != null) Text(stream, style: theme.textTheme.bodySmall),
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
            'or the link drops.',
            style: theme.textTheme.bodySmall,
          ),
        ],
      );
    },
  );
}
