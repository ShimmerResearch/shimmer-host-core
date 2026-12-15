// The NeuroLynQ Span (C ABI 41) through SpanProtocol, with bytes captured from a Span and its nodes:
// the typed fields of its events (the staged traces check them line by line; here each is checked by
// name), its queries, a call refused unsent, a value that does not fit, and a disposed Span; and each
// of the Span's codes and functions as the header defines them, which the traces cannot see.

import 'dart:io';

import 'package:shimmer_host_core/neurolynq.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

Iterable<int> unhex(String text) => bytes(text.replaceAll(' ', ''));

// Captured from a Span (firmware 2.1.0) and two nodes.
final rxVer = unhex('24 02 09 01 03 07 0B 00 02 00 01 00 33 FD');
final rxSettingsTrial = unhex('24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8');
final rxAck = unhex('24 FF D9 B2');
final rxSettingsChannel20 = unhex('24 02 09 09 00 14 9B C8 00 00 03 34 AC F1');
final rxStatusNode1 = unhex('24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C');
final rxDataNode1 = unhex('24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E');
final rxSpectrum = unhex(
  '2402580907d4d3d3d2d2d2d2d2d2d2d1d1d0d0d0d2d1d1cecfcfcfcfd1cfcfcfcfcecfd1d0d0d0e0d0d2d3d0cfd0d0d0d1d0cfcfd1d0'
  'd0cfcfcfcfcfd3d0d0cfd4cfcfcfcff3f1cececfcfcfcfcfcfcfcfd3d2cfcfd0cfcfcfcfcfc110',
);

const t = 1790960000000;

Event only(Output output, EventType type) => output.events.singleWhere((e) => e.type == type);

SpanProtocol ready() {
  final span = SpanProtocol();
  expect(hex(span.connect(monotonicMs: 1000, wallMs: t).writes.single), '2403020103cadc');
  span.receive(rxVer.toList(), monotonicMs: 1005, wallMs: t + 5);
  final output = span.receive(rxSettingsTrial.toList(), monotonicMs: 1010, wallMs: t + 10);
  expect(
    only(output, EventType.spanSettings).spanSettings,
    const SpanSettings(channel: 19, group: 0x9BC8, address: 0, windowTicks: 820),
  );
  expect(only(output, EventType.initialised).message, startsWith('Span, firmware 2.1.0, channel 19'));
  expect(span.state, State.ready);
  return span;
}

/// The header, and its `#define`s.
final header = File('../../include/shimmer_host_core.h').readAsStringSync();

int defined(String name) {
  final m = RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header);
  expect(m, isNotNull, reason: '$name is not defined');
  return int.parse(m![1]!);
}

/// A Dart name in the header's form: requestData as REQUEST_DATA.
String snake(String name) => name.replaceAllMapped(RegExp('(?<=[a-z0-9])([A-Z])'), (m) => '_${m[1]}').toUpperCase();

void main() {
  test('connect identifies the Span and reads its settings', () {
    final fresh = SpanProtocol();
    expect(fresh.state, State.disconnected);
    expect(fresh.spanVersion, isNull);
    expect(fresh.settings, isNull);
    fresh.dispose();
    final span = ready();
    expect(
      span.spanVersion,
      const SpanVersion(hardware: 7, firmwareIdentifier: 11, major: 2, minor: 1, internalVersion: 0),
    );
    expect(span.spanVersion!.firmwareText, '2.1.0');
    expect(span.settings, const SpanSettings(channel: 19, group: 0x9BC8, address: 0, windowTicks: 820));
    expect(span.nextDeadline, isNull);
    span.dispose();
  });

  test('a settings write ends with the settings read back and its result', () {
    final span = ready();
    span.writeSettings(
      const SpanSettings(channel: 20, group: 0x9BC8, address: 0, windowTicks: 820),
      monotonicMs: 1100,
      wallMs: t + 100,
    );
    span.receive(rxAck.toList(), monotonicMs: 1110, wallMs: t + 110);
    final output = span.receive(rxSettingsChannel20.toList(), monotonicMs: 1120, wallMs: t + 120);
    expect(only(output, EventType.spanSettings).spanSettings!.channel, 20);
    final result = only(output, EventType.spanResult).span!;
    expect(result.request, SpanRequest.writeSettings);
    expect(result.outcome, SpanOutcome.complete);
    expect(result.complete, isTrue);
    expect(span.settings!.channel, 20);
    span.dispose();
  });

  test("a node's status and reading arrive as typed events, each with its frame", () {
    final span = ready();
    span.setSweep(SpanProtocol.defaultWindowTicks, 1);
    final sent = span.requestStatus(SpanProtocol.broadcast, monotonicMs: 1100, wallMs: t + 100);
    expect(hex(sent.writes.single), '2401060905ffff9c0015cd');
    final status = only(span.receive(rxStatusNode1.toList(), monotonicMs: 1105, wallMs: t + 105), EventType.nodeStatus);
    expect(status.nodeStatus, const NodeStatus(status: 0, batteryAdc: 0x09FB, charger: 0xC0, usedKib: 2240));
    final frame = status.frame!;
    expect(frame.source, 1);
    expect(frame.destination, 0);
    expect(frame.am, 0x9D);
    expect(frame.rssiRaw, -23);
    expect(frame.rssiDbm, -68);
    expect(frame.monotonicMs, 1105);
    expect(frame.wallMs, t + 105);
    expect(hex(frame.payload), '00fb09c0c0080000');
    // The highest node 0x0001: one slot of 131 ticks, a 4 ms sweep.
    final swept = only(span.tick(monotonicMs: 1104, wallMs: t + 104), EventType.spanResult).span!;
    expect(swept.request, SpanRequest.requestStatus);
    expect(swept.message, 'GET_STATUS: to every node; 1 node(s) answered within the 4 ms sweep');

    span.requestData(1, monotonicMs: 1200, wallMs: t + 200);
    final output = span.receive(rxDataNode1.toList(), monotonicMs: 1205, wallMs: t + 205);
    expect(only(output, EventType.nodeData).nodeData, const NodeData(gsrRange: 0, gsrAdc: 0x02A8));
    final answered = only(output, EventType.spanResult).span!;
    expect(answered.request, SpanRequest.requestData);
    expect(answered.message, 'GET_DATA: node 0x0001 answered RSP_DATA');
    span.dispose();
  });

  test('a spectrum scan gives each MHz from 2400', () {
    final span = ready();
    expect(hex(span.spectrumScan(monotonicMs: 1100, wallMs: t + 100).writes.single), '2403020907afb9');
    final output = span.receive(rxSpectrum.toList(), monotonicMs: 1500, wallMs: t + 500);
    final spectrum = only(output, EventType.spectrum);
    expect(spectrum.spectrum, hasLength(86));
    expect(spectrum.spectrum!.every((point) => point != null), isTrue); // every point measured
    expect(spectrum.spectrum!.first, -89.0);
    expect(spectrum.values, spectrum.spectrum!.map((point) => point!).toList());
    expect(
      only(output, EventType.spanResult).span,
      const SpanResult(SpanRequest.spectrumScan, SpanOutcome.complete, 'spectrum scan: 86 points from 2400 MHz'),
    );
    span.dispose();
  });

  test('a call the nodes do not take ends at once, sends nothing, and the session goes on', () {
    final span = ready();
    final output = span.testCommand(
      SpanProtocol.broadcast,
      SpanTest.sdAndLed,
      subCode: 6,
      monotonicMs: 1100,
      wallMs: t + 100,
    );
    expect(output.writes, isEmpty);
    final result = only(output, EventType.spanResult).span!;
    expect(result.outcome, SpanOutcome.notSent);
    expect(result.complete, isFalse);
    expect(span.state, State.ready);
    expect(
      span.testCommand(SpanProtocol.broadcast, SpanTest.setLed, led: 3, monotonicMs: 1101, wallMs: t + 101).writes,
      hasLength(1),
    );
    span.dispose();
  });

  test('a value that does not fit its field throws, and a disposed Span throws', () {
    final span = ready();
    expect(() => span.requestData(0x10000, monotonicMs: 1100, wallMs: t + 100), throwsA(isA<RefusedCall>()));
    expect(() => span.setSweep(0x10000, SpanProtocol.defaultHighestAddress), throwsA(isA<RefusedCall>()));
    expect(
      () => span.writeSettings(
        const SpanSettings(channel: 256, group: 0, address: 0, windowTicks: 820),
        monotonicMs: 1100,
        wallMs: t + 100,
      ),
      throwsA(isA<RefusedCall>()),
    );
    expect(
      () => span.writeSettings(
        const SpanSettings(channel: 20, group: -1, address: 0, windowTicks: 820),
        monotonicMs: 1100,
        wallMs: t + 100,
      ),
      throwsA(isA<RefusedCall>()),
    );
    expect(
      () => span.testCommand(1, SpanTest.setLed, led: 256, monotonicMs: 1100, wallMs: t + 100),
      throwsA(isA<RefusedCall>()),
    );
    expect(span.state, State.ready);
    span.dispose();
    span.dispose(); // a second dispose does nothing
    expect(() => span.state, throwsStateError);
    expect(() => span.readSettings(monotonicMs: 1200, wallMs: t + 200), throwsStateError);
  });

  test("the Span's codes are the header's", () {
    final events = [
      EventType.spanSettings,
      EventType.spectrum,
      EventType.nodeData,
      EventType.nodeStatus,
      EventType.radioFrame,
      EventType.powerOnReset,
      EventType.spanResult,
    ];
    for (final e in events) {
      expect(e.code, defined('SHIMMER_EVENT_NEUROLYNQ_${snake(e.name)}'), reason: e.name);
    }
    expect(SpanRequest.values, hasLength(11));
    for (final r in SpanRequest.values) {
      expect(r.code, defined('SHIMMER_NEUROLYNQ_SPAN_REQUEST_${snake(r.name)}'), reason: r.name);
    }
    expect(SpanOutcome.values, hasLength(10));
    for (final o in SpanOutcome.values) {
      expect(o.code, defined('SHIMMER_NEUROLYNQ_SPAN_${snake(o.name)}'), reason: o.name);
    }
  });

  test("each of the header's Span functions is called by the binding", () {
    final inHeader = RegExp(r'\b(shimmer_host_core_neurolynq_span_\w+)\(').allMatches(header).map((m) => m[1]!).toSet();
    expect(inHeader, hasLength(28));
    final source = File('lib/src/neurolynq/span.dart').readAsStringSync();
    final called = RegExp(r'\b(shimmer_host_core_neurolynq_span_\w+)\b').allMatches(source).map((m) => m[1]!).toSet();
    expect(called, inHeader);
  });
}
