// The calls of C ABI 24 through the Dart binding, beyond what the traces replay: the boards a host
// offers for the SR number, and the SR number's writes before the handshake and with a value that is
// not a byte. The same checks as the library's own tests of its C ABI.

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

void main() {
  test('the boards to offer are listed for each hardware', () {
    final shimmer3r = srBoards(10);
    expect(shimmer3r.map((b) => b.id), [31, 38, 47, 48, 49]);
    expect(shimmer3r[2], const SrBoard(47, 'ECG/EMG/Resp', 'ECG/EMG/Resp (SR47)'));
    final shimmer3 = srBoards(3);
    expect(shimmer3.map((b) => b.id), [8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55]);
    expect(shimmer3.last.label, 'High-g Accel (SR55)');
    expect(srBoards(0), shimmer3);
  });

  test('the SR number is written from READY only', () {
    final p = LogAndStreamProtocol();
    p.connect(monotonicMs: 1000, wallMs: 2000);
    final out = p.writeExpansionBoard(47, 8, 1, monotonicMs: 1010, wallMs: 2010);
    expect(out.writes, isEmpty);
    expect(out.events.first.message, 'write_expansion_board() not sent; called in state Connecting');
    expect(p.state, State.connecting);
    p.dispose();
  });

  test('a value that is not a byte is refused, on the dock too', () {
    final p = LogAndStreamProtocol();
    expect(() => p.writeExpansionBoard(256, 8, 1, monotonicMs: 1000, wallMs: 2000), throwsA(isA<InvalidArgument>()));
    p.dispose();
    final d = DockProtocol();
    expect(() => d.writeExpansionBoard(47, 8, -1, monotonicMs: 1000, wallMs: 2000), throwsA(isA<InvalidArgument>()));
    d.dispose();
  });
}
