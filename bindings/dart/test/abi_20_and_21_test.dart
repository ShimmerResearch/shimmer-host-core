// The calls of C ABI 20 and 21 through the Dart binding, beyond what the traces and vectors replay:
// a Verisense's session, firmware update, calibration blob and factory test report (20), and the
// last small commands (21). The same checks as the Swift binding's.

import 'dart:convert';
import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/verisense.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

List<String> traceLines(String name) => File('../../conformance/traces/$name').readAsLinesSync();

void main() {
  group('the last small commands (C ABI 21)', () {
    final calls = <String, Output Function(LogAndStreamProtocol)>{
      'set_crc_mode': (p) => p.setCrcMode(0, monotonicMs: 1010, wallMs: 2010),
      'update_calibration_dump': (p) => p.updateCalibrationDump(monotonicMs: 1010, wallMs: 2010),
      'read_configuration': (p) => p.readConfiguration(monotonicMs: 1010, wallMs: 2010),
      'set_real_time_clock_at': (p) => p.setRealTimeClockAt(1767225600000, monotonicMs: 1010, wallMs: 2010),
      'inquire': (p) => p.inquire(monotonicMs: 1010, wallMs: 2010),
      'read_calibration_dump': (p) => p.readCalibrationDump(monotonicMs: 1010, wallMs: 2010),
      'write_running_settings': (p) => p.writeRunningSettings(100, [1, 2, 3], 5, true, monotonicMs: 1010, wallMs: 2010),
      'read_configuration_memory': (p) => p.readConfigurationMemory(0, 4, monotonicMs: 1010, wallMs: 2010),
      'write_configuration_memory': (p) => p.writeConfigurationMemory(0, [1], monotonicMs: 1010, wallMs: 2010),
      'read_expansion_board_memory': (p) => p.readExpansionBoardMemory(0, 4, monotonicMs: 1010, wallMs: 2010),
      'write_expansion_board_memory': (p) => p.writeExpansionBoardMemory(0, [1], monotonicMs: 1010, wallMs: 2010),
    };
    for (final MapEntry(key: name, value: call) in calls.entries) {
      test('$name is from READY only', () {
        final p = LogAndStreamProtocol();
        expect(p.crcMode, 0);
        expect(p.crcFailures, 0);
        expect(p.memoryRead, isNull);
        expect(p.editOlderConfiguration(), isNull);
        p.connect(monotonicMs: 1000, wallMs: 2000);
        final out = call(p);
        expect(out.writes, isEmpty);
        expect(out.events.first.message, '$name() not sent; called in state Connecting');
        expect(p.state, State.connecting);
        p.dispose();
      });
    }

    test("the dock's clock set time is none before it is read", () {
      final d = DockProtocol();
      expect(d.clockSetTime, isNull);
      d.dispose();
      expect(DockRequest.enterBootloader.code, 10);
    });
  });

  group("a Verisense's factory test report (C ABI 20)", () {
    test('reads into the same shape', () {
      final line = traceLines(
        'verisense/factory_report_verisense_sr68_9_0.trace',
      ).firstWhere((l) => l.startsWith('call\tverisenseparse\t'));
      final report = FactoryTestReport.parseVerisense(utf8.decode(bytes(line.split('\t')[2])));
      expect(report.fields.text('board'), 'VERISENSE');
      expect(report.fields.number('failure_mask'), 0x840);
      expect(report.failed, [
        const FactoryTestFailedTest(7, 'BATTERY_VOLTAGE'),
        const FactoryTestFailedTest(12, 'PULSE_OXIMETER'),
      ]);
      expect(FactoryTestReport.parseVerisense('hello').fields.text('unread'), 'hello');
    });
  });

  group('a Verisense session (C ABI 20)', () {
    test('a call out of place fails the session', () {
      final s = VerisenseSession();
      expect(s.state, State.disconnected);
      expect(s.production, isNull);
      expect(s.operational, isNull);
      expect(s.nextDeadline, isNull);
      final out = s.startStreaming(monotonicMs: 1000);
      expect(out.writes, isEmpty);
      final error = out.events.firstWhere((e) => e.type == EventType.error);
      expect(error.verisenseCause, VerisenseCause.refused);
      expect(error.message, 'start_streaming() called in state Disconnected');
      expect(s.state, State.failed);
      s.dispose();
    });

    test('the bootstrap asks for the production configuration first', () {
      final s = VerisenseSession();
      final out = s.connect(monotonicMs: 1000);
      expect(out.writes.map((w) => (hex(w.bytes), w.withResponse)), [('130000', false)]);
      expect(out.events.map((e) => e.state), [State.connecting]);
      expect(s.nextDeadline, 4000);
      s.dispose();
    });

    test('a timeout is retried and a refusal is not', () {
      final r = VerisenseConnectRetry();
      r.begin();
      final again = r.failed(VerisenseCause.timeout);
      expect(again, isA<VerisenseRetryAgain>());
      expect((again as VerisenseRetryAgain).retry, 1);
      expect(again.reason, 'request-timeout');
      expect(r.failed(VerisenseCause.refused), isA<VerisenseRetryGiveUp>());
      expect(r.failed(null), isA<VerisenseRetryGiveUp>());
      r.cancel();
      expect(r.failed(VerisenseCause.linkLost), isA<VerisenseRetryCancelled>());
      r.dispose();
    });
  });

  group("a Verisense's firmware update (C ABI 20)", () {
    test('the buttonless entry writes once and is done on Success', () {
      final d = VerisenseDfu.buttonless();
      expect(d.writeSize, 0);
      final steps = d.start(0);
      expect(steps, hasLength(1));
      final write = steps.single as VerisenseDfuWrite;
      expect((write.id, write.channel, hex(write.bytes)), (1, VerisenseDfuChannel.buttonless, '01'));
      expect(d.nextDeadline, 30000);
      expect(d.cancel(1), isEmpty, reason: 'a buttonless entry has no cancel');
      final done = d.received([0x20, 0x01, 0x01], 10).single as VerisenseDfuFinished;
      final o = done.outcome;
      expect(
        (o.complete, o.cancelled, o.transient, o.result, o.extendedError, o.firmwareBytes),
        (true, false, false, null, null, 0),
      );
      expect(o.message, 'rebooting into its bootloader');
      d.dispose();
    });

    test('a package without an application is refused at the start', () {
      final d = VerisenseDfu(const VerisenseDfuBle(244), initPacket: [0x01], image: [0x02]);
      final last = d.start(0).last;
      expect(last, isA<VerisenseDfuFinished>());
      final o = (last as VerisenseDfuFinished).outcome;
      expect(o.complete, isFalse);
      expect(o.transient, isFalse);
      d.dispose();
    });

    test('attempts are made only after a failure worth one', () {
      final a = VerisenseDfuAttempts(VerisenseDfuStage.transfer);
      expect(a.total, 3);
      expect(a.attempt, 1);
      final retry = a.failed(const VerisenseDfuOutcome(complete: false, cancelled: false, transient: true))!;
      expect(retry.attempt, 2);
      expect(retry.delayMs, 2000);
      expect(retry.status, 'Reconnecting to bootloader (attempt 2 of 3)...');
      expect(a.failed(const VerisenseDfuOutcome(complete: false, cancelled: false, transient: false)), isNull);
      a.dispose();
    });

    test('a NACK of DFU mode over USB sends the update over BLE', () {
      expect(VerisenseDfu.usbDfuRefused(0x76), isTrue);
      expect(VerisenseDfu.usbDfuRefused(0x46), isFalse);
      final m = VerisenseMessages();
      expect(m.request(VerisenseRequest.writeDfuMode), [0x26, 0, 0]);
      m.dispose();
    });
  });

  group("a Verisense's calibration blob (C ABI 20)", () {
    const board = VerisenseBoard(
      hardwareMajor: 68,
      hardwareMinor: 9,
      firmwareMajor: 2,
      firmwareMinor: 0,
      firmwareInternal: 4,
    );

    test('a seed reads back as the bytes it writes', () {
      final seed = VerisenseCalibration.seed(board);
      expect(seed.blocks, hasLength(14));
      expect(seed.bytes, hasLength(1020));
      final h = seed.header.board;
      expect(
        [h.hardwareMajor, h.hardwareMinor, h.firmwareMajor, h.firmwareMinor, h.firmwareInternal],
        [68, 9, 2, 0, 4],
      );
      final again = VerisenseCalibration(seed.bytes);
      expect(again.bytes, seed.bytes);
      expect(
        again.blocks.map((b) => (b.sensorId, b.range, b.quality, b.timeS, hex(b.data))),
        seed.blocks.map((b) => (b.sensorId, b.range, b.quality, b.timeS, hex(b.data))),
      );
      expect(seed.imu(VerisenseCalibration.lsm6dsvAccel, 0)?.bias, [0, 0, 0]);
      expect(seed.imu(VerisenseCalibration.lis2mdlMag, 1), isNull);
      again.dispose();
      seed.dispose();
    });

    test("a blob whose lengths don't add up is refused", () {
      expect(
        () => VerisenseCalibration([0, 0, 0, 0]),
        throwsA(isA<Refused>().having((e) => e.reason, 'reason', 'a calibration blob is at least 12 bytes; this is 4')),
      );
    });

    test("the board's sensors, and the firmware with the blob", () {
      expect(VerisenseCalibration.sensors(68, 9), [37, 38, 39, 42]);
      expect(VerisenseCalibration.sensors(61, 4), [39, 40, 41]);
      expect(VerisenseCalibration.firmwareHasBlob(2, 0, 4), isTrue);
      expect(VerisenseCalibration.firmwareHasBlob(2, 0, 3), isFalse);
      expect(VerisenseCalibration.crc(utf8.encode('123456789')), 0x29B1);
    });
  });
}
