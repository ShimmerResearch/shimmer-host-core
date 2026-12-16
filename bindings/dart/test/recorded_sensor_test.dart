// The recorded sensor (the core's, C ABI 25) through the Dart binding: its test hooks (bindings/HOST.md)
// on a Verisense and on the recorded Shimmer3R, a hold kept across links; and what a replay cannot
// give, which the device keeps across the links a host opens to it: the link's checksum mode, its red
// LED, a status it pushes and its configuration read back as written. As the TypeScript binding's
// traceSensor tests check it.

import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

String trace(String name, [String dir = 'traces']) =>
    (dir == 'traces' ? traceFile(name) : File('../../conformance/$dir/$name.trace')).readAsStringSync();

Future<void> sleep(int ms) => Future.delayed(Duration(milliseconds: ms));

Uint8List bytes(String hex) =>
    Uint8List.fromList([for (var i = 0; i < hex.length; i += 2) int.parse(hex.substring(i, i + 2), radix: 16)]);

String hexOf(List<int> b) => b.map((x) => x.toRadixString(16).padLeft(2, '0')).join();

/// Every byte of the chunks, in order.
List<int> joined(List<Uint8List> chunks) => [for (final c in chunks) ...c];

/// Waits for [done], at most [ms]; whether it came.
Future<bool> eventually(bool Function() done, {int ms = 2000}) async {
  for (var waited = 0; !done() && waited < ms; waited += 10) {
    await sleep(10);
  }
  return done();
}

/// What the recorded Verisense answers a host from: what a host does on connecting first, then the
/// bootstrap, the calibration read and the stream.
RecordedSensor verisense() => RecordedSensor([
  trace('verisense_session_host_view', 'library-traces'),
  trace('verisense_session_bootstrap'),
  trace('verisense_session_calibration_read'),
  trace('verisense_session_streaming'),
]);

/// Every chunk a link sends, as it comes, and every loss it reports.
Future<(List<Uint8List>, List<String>)> opened(TraceSensor link) async {
  final received = <Uint8List>[];
  final lost = <String>[];
  await link.open(received.add, lost.add);
  return (received, lost);
}

void main() {
  test('what it answers, from its traces', () {
    final shimmer = RecordedSensor([trace('shimmer3r_session')]);
    expect(shimmer.protocol, RecordedProtocol.logAndStream);
    expect(shimmer.name, 'Shimmer3R (recorded)');
    final device = verisense();
    expect((device.protocol, device.verisense, device.name), (RecordedProtocol.verisense, true, 'Verisense (recorded)'));
    expect(device.link().verisense, isTrue);
    expect(() => RecordedSensor(['hello']), throwsA(isA<InvalidArgument>()));
    shimmer.dispose();
    device.dispose();
  });

  test('writes are answered in the order they were made, each in turn as the reply before it is reported sent', () async {
    // GET_SHIMMER_VERSION twice, then GET_FW_VERSION, all made before a reply has come: answered in
    // that order, as a device answers, though GET_FW_VERSION's reply was recorded sooner after its
    // write (DEV-1741). The later two come from reporting the sends before them.
    final device = RecordedSensor([trace('shimmer3r_session')]);
    final link = device.link();
    final (received, _) = await opened(link);
    for (final w in ['3f', '3f', '2e']) {
      await link.write(bytes(w));
    }
    const expected = 'ff250a' 'ff250a' 'ff2f030001000110';
    await eventually(() => joined(received).length >= expected.length ~/ 2, ms: 5000);
    expect(hexOf(joined(received)), expected);
    await link.close();
    device.dispose();
  });

  test("the hooks hold a request's answers until released, fail the next of a kind once, and drop the link", () async {
    final device = verisense();
    final link = device.link();
    final (received, lost) = await opened(link);

    final hold = link.holdReplies([0x1c]);
    await link.write(bytes('1c0000'));
    await sleep(60);
    expect(hold.held, 1);
    expect(received, isEmpty, reason: 'held');
    // Other requests are answered meanwhile.
    await link.write(bytes('150000'));
    await sleep(60);
    expect(received.map((r) => hexOf(r).substring(0, 2)), ['35']);
    hold.release();
    expect(hold.held, 0);
    await sleep(60);
    expect(received.map((r) => hexOf(r).substring(0, 2)), ['35', '3c']);

    // The next calibration read NACKed; the one after it answered as recorded.
    received.clear();
    device.failNext([0x1d, 0x00, 0x00], [0x7d, 0x00, 0x00]);
    await link.write(bytes('1d0000'));
    await sleep(30);
    await link.write(bytes('1d0000'));
    await sleep(60);
    expect(hexOf(received[0]), '7d0000');
    expect(received[1][0], 0x3d);

    expect(device.drop('out of range'), isTrue);
    expect(lost, ['out of range']);
    await expectLater(link.write(bytes('1c0000')), throwsStateError);
    expect(device.drop(), isFalse, reason: 'none open');
    expect(device.writes.length, link.writes.length, reason: 'its one link made every write');
  });

  test(
    "a hold set before a connection holds that connection's writes; a released write on a link since closed is not answered",
    () async {
      final device = verisense();
      final hold = device.holdReplies([0x13]);
      final first = device.link();
      final (received, _) = await opened(first);
      await first.write(bytes('130000'));
      await first.close();
      final second = device.link();
      final (again, _) = await opened(second);
      await second.write(bytes('130000'));
      expect(hold.held, 2);
      hold.release();
      await sleep(60);
      expect(received, isEmpty, reason: "the closed link's write unanswered");
      expect(again[0][0], 0x33);
      await second.close();
    },
  );

  test('the hooks act on the recorded Shimmer3R as well: a held battery read, and a drop the session reports', () async {
    final device = RecordedSensor([trace('shimmer3r_session'), trace('status_read_on_demand_while_ready')]);
    final link = device.link();
    final ended = <String>[];
    final s = ShimmerSession(link, onEnded: (why, _) => ended.add(why));
    try {
      await s.start();
      expect(s.state, State.ready);
      // GET_VBATT (0x95) held: the read waits until it is released.
      final hold = link.holdReplies([0x95]);
      var read = false;
      final battery = s.readBattery().then((_) => read = true);
      await sleep(200);
      expect(hold.held, 1);
      expect(read, isFalse);
      hold.release();
      await battery;
      expect(read, isTrue);

      expect(device.drop('switched off'), isTrue);
      await sleep(50);
      expect(ended, hasLength(1), reason: '$ended');
    } finally {
      await s.close();
    }
  });

  test('each link starts with no checksum, whatever the link before it set', () async {
    final device = RecordedSensor([trace('shimmer3r_session')]);
    final first = device.link();
    final (got, _) = await opened(first);
    await first.write(Uint8List.fromList([0x3f]));
    expect(await eventually(() => joined(got).length >= 3), isTrue);
    await sleep(30);
    expect(joined(got), [0xff, 0x25, 0x0a], reason: 'the version, with no checksum');
    got.clear();
    // SET_CRC for two bytes: its ACK comes in the new mode, with the CRC-16 of the ACK.
    await first.write(Uint8List.fromList([0x8b, 0x02]));
    expect(await eventually(() => joined(got).length >= 3), isTrue);
    await sleep(30);
    expect(joined(got), [0xff, 0xf4, 0x65]);
    got.clear();
    await first.write(Uint8List.fromList([0x3f]));
    expect(await eventually(() => joined(got).length > 3), isTrue, reason: 'the version, with its checksum');
    expect(joined(got).take(3), [0xff, 0x25, 0x0a]);
    await first.close();

    final second = device.link();
    final (again, _) = await opened(second);
    await second.write(Uint8List.fromList([0x3f]));
    expect(await eventually(() => joined(again).length >= 3), isTrue);
    await sleep(30);
    expect(joined(again), [0xff, 0x25, 0x0a], reason: 'a new link has no checksum');
    await second.close();
  });

  test(
    'what a replay cannot give, the device keeps: its red LED, a status it pushes, and a configuration read back as written, across links',
    () async {
      final device = RecordedSensor([
        trace('shimmer3r_session'),
        trace('status_read_on_demand_while_ready'),
        trace('red_led_toggled'),
        trace('config_bytes_written'),
      ]);
      final statuses = <bool>[];
      var written = -1;
      final s = ShimmerSession(
        device.link(),
        onEvent: (e, _) {
          if (e.type == EventType.status) statuses.add(e.status!.redLedOn);
        },
      );
      try {
        await s.start();
        expect((await s.readStatus()).redLedOn, isFalse);
        await s.toggleLed();
        expect((await s.readStatus()).redLedOn, isTrue, reason: 'the toggled LED, in the status');
        // A status the device pushes, framed for the link (the handshake's 1-byte checksum), reaches
        // the session.
        final pushed = statuses.length;
        device.push([0x8a, 0x71, 0x25 | 0x80, 0x00]);
        await sleep(50);
        expect(statuses.length, greaterThan(pushed), reason: 'the pushed status');

        // A configuration written reads back as written: a byte the recordings never wrote.
        final config = Uint8List.fromList(s.configuration);
        config[3] ^= 0x04;
        final result = await s.writeConfiguration(config);
        expect(result.complete, isTrue, reason: result.message);
        expect(s.configuration[3], config[3]);
        written = config[3];
      } finally {
        await s.close();
      }
      // The device keeps its state across links: the LED stays on, the configuration as written.
      final again = ShimmerSession(device.link());
      try {
        await again.start();
        expect((await again.readStatus()).redLedOn, isTrue);
        expect(again.configuration[3], written);
      } finally {
        await again.close();
      }
    },
  );
}
