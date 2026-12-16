// The calls of C ABI 26 through the Dart binding, beyond what the traces replay: the bytes the
// protocol last read are none before the handshake, and the calibration dump's write is from READY
// only. The same checks as the library's own tests of its C ABI.

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

void main() {
  test('nothing read is held before the handshake', () {
    final p = LogAndStreamProtocol();
    expect(p.calibrationDump, isNull);
    expect(p.inquiryResponse, isNull);
    expect(p.inquiryChannelIds, isNull);
    expect(p.statusBytes, isNull);
    expect(p.statusPushed, isNull);
    p.dispose();
  });

  test('the calibration dump is written from READY only', () {
    final p = LogAndStreamProtocol();
    p.connect(monotonicMs: 1000, wallMs: 2000);
    final out = p.writeCalibrationDump([0x02, 0x00, 0x01, 0x02], monotonicMs: 1010, wallMs: 2010);
    expect(out.writes, isEmpty);
    expect(out.events.first.message, 'write_calibration_dump() not sent; called in state Connecting');
    expect(p.state, State.connecting);
    expect(p.calibrationDump, isNull);
    p.dispose();
  });
}
