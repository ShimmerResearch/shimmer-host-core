// The window against the recorded sensor: connect, stream, record, and each view opened (the event
// markers turned on, listed, saved as CSV and turned off in theirs), with no layout errors (a widget
// that overflows fails the test). With SHIMMER_CAPTURE_SHOTS set to a
// folder, a screenshot of each step is saved there, in real fonts, for looking at.

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/capture_model.dart';
import 'package:shimmer_capture/kit/figures.dart';
import 'package:shimmer_capture/main.dart';

Future<String> loadTraceFile(String name) => File('assets/traces/$name.trace').readAsString();

final shots = Platform.environment['SHIMMER_CAPTURE_SHOTS'];

Future<void> loadFonts() async {
  final flutter = File(Platform.resolvedExecutable).parent.parent.parent.parent.parent.parent.path;
  final fonts = '$flutter/bin/cache/artifacts/material_fonts';
  if (!Directory(fonts).existsSync()) return;
  final roboto = FontLoader('Roboto');
  for (final w in ['Regular', 'Medium', 'Bold']) {
    roboto.addFont(File('$fonts/Roboto-$w.ttf').readAsBytes().then((b) => ByteData.sublistView(b)));
  }
  await roboto.load();
  final icons = FontLoader('MaterialIcons')
    ..addFont(File('$fonts/MaterialIcons-Regular.otf').readAsBytes().then((b) => ByteData.sublistView(b)));
  await icons.load();
}

Future<void> shot(WidgetTester tester, String name) async {
  final dir = shots;
  if (dir == null) return;
  await tester.runAsync(() async {
    final boundary = tester.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
    final image = await boundary.toImage(pixelRatio: 1);
    final png = await image.toByteData(format: ui.ImageByteFormat.png);
    await Directory(dir).create(recursive: true);
    await File('$dir/$name.png').writeAsBytes(png!.buffer.asUint8List());
  });
}

/// Time passes, in steps: real time, for the library's clock and the native calls, and the test's
/// own, for the timers the app started in it (the recorded sensor's replies, the protocol's ticks).
Future<void> wait(WidgetTester tester, int ms) async {
  for (var t = 0; t < ms; t += 20) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pump(const Duration(milliseconds: 20));
  }
}

void main() {
  testWidgets('connect the recorded sensor, stream, record, and open each view', (tester) async {
    await tester.runAsync(loadFonts);
    tester.view.physicalSize = const Size(1500, 950);
    tester.view.devicePixelRatio = 1;
    final folder = Directory.systemTemp.createTempSync('shimmer-capture-ui');
    final model = CaptureModel(loadTrace: loadTraceFile, folder: folder, ble: false);
    await tester.pumpWidget(RepaintBoundary(child: CaptureApp(model)));
    await shot(tester, '1-start');

    await tester.tap(find.widgetWithText(TextButton, 'Connect').first);
    // READY, and the two probes after it ended: the commands wait for them.
    bool connected() {
      final DeviceFigures? f = model.selected?.figures();
      return f != null && f.ready && f.probes > 0;
    }

    for (var i = 0; i < 80 && !connected(); i++) {
      await wait(tester, 100);
    }
    expect(connected(), isTrue);
    await shot(tester, '2-ready');

    await tester.tap(find.widgetWithText(FilledButton, 'Start'));
    await wait(tester, 800);
    await tester.tap(find.widgetWithText(OutlinedButton, 'Record to CSV'));
    await wait(tester, 2500);
    expect(model.selected!.figures().samples, greaterThan(50));
    await shot(tester, '3-streaming');

    await tester.tap(find.widgetWithText(Tab, 'Reception'));
    await tester.pumpAndSettle();
    await shot(tester, '4-reception');
    await tester.tap(find.widgetWithText(Tab, 'Log'));
    await tester.pumpAndSettle();
    await shot(tester, '5-log');
    await tester.tap(find.widgetWithText(Tab, 'Plot'));
    await tester.pumpAndSettle();

    await tester.tap(find.textContaining('Stop recording'));
    await wait(tester, 200);
    await tester.tap(find.widgetWithText(OutlinedButton, 'Stop'));
    await wait(tester, 500);
    expect(model.selected!.figures().ready, isTrue);

    for (final (button, name) in [
      ('Configure...', '6-configure'),
      ('Calibration...', '7-calibration'),
      ('Names...', '8-names'),
      ('SD card...', '9-sd-card'),
      ('Bluetooth module update...', '10-module'),
      ('Event markers and audio...', '11-markers'),
    ]) {
      await tester.tap(find.widgetWithText(OutlinedButton, button));
      await tester.pumpAndSettle();
      if (name == '8-names') {
        await tester.tap(find.widgetWithText(FilledButton, 'Read'));
        await wait(tester, 600);
        // The platform that wrote the record read.
        expect(find.text('Written by: Shimmer3R'), findsOneWidget);
      }
      if (name == '9-sd-card') {
        await tester.tap(find.widgetWithText(FilledButton, 'Read the card'));
        await wait(tester, 600);
      }
      if (name == '11-markers') {
        // The inputs' state at once, then the recorded press and its release, 1.5 s on.
        await tester.tap(find.widgetWithText(FilledButton, 'Markers on'));
        for (var i = 0; i < 40 && model.selected!.markers.records.length < 3; i++) {
          await wait(tester, 100);
        }
        expect(model.selected!.markers.records.length, 3);
        await tester.tap(find.widgetWithText(OutlinedButton, 'Read event status'));
        await wait(tester, 300);
        await tester.tap(find.widgetWithText(OutlinedButton, 'Read audio status'));
        await wait(tester, 300);
        expect(find.textContaining('Event channel: inputs 0x'), findsOneWidget);
        expect(find.textContaining('Audio recorder: mode '), findsOneWidget);
        // Saved as CSV where the recordings go; a file is opened from the platform's own picker.
        expect(find.widgetWithText(OutlinedButton, 'Open a file...'), findsOneWidget);
        await tester.tap(find.widgetWithText(OutlinedButton, 'Save as CSV'));
        await tester.pump();
        expect(find.textContaining('Saved to '), findsOneWidget);
        expect(
          folder.listSync().where((e) => e.uri.pathSegments.last.startsWith('events_live_')).length,
          1,
        );
      }
      await shot(tester, name);
      if (name == '11-markers') {
        await tester.tap(find.widgetWithText(OutlinedButton, 'Markers off'));
        await wait(tester, 300);
      }
      await tester.tap(find.byType(CloseButton));
      await tester.pumpAndSettle();
    }

    await tester.tap(find.widgetWithText(OutlinedButton, 'Disconnect'));
    await wait(tester, 300);
    model.dispose();
    await wait(tester, 100);
  });
}
