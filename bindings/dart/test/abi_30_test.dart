// The calls of C ABI 30 through the Dart binding, beyond what the traces replay: the defaults, the
// policy the library repairs, and what to send once reconnected. The same checks as the library's
// own tests of its C ABI.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:test/test.dart';

void main() {
  test('the default policy tries at 1 s, then 2, 4, 8 and every 15 s', () {
    final r = Reconnector(1000);
    expect(r.nextDeadline, 2000);
    expect(r.attempts, 0);
    expect(r.outcome, isNull);
    var now = 2000;
    final waits = <int?>[];
    for (var i = 1; i <= 6; i++) {
      expect(r.tick(now).single, isA<ReconnectStart>());
      final failed = r.attemptFailed(i, now).single as ReconnectAttemptFailed;
      waits.add(failed.nextDelayMs);
      now += failed.nextDelayMs!;
    }
    expect(waits, [2000, 4000, 8000, 15000, 15000, 15000]);
    r.dispose();
  });

  test('a try that connects ends the reconnect, and Cancel ends it at once', () {
    final r = Reconnector(0);
    r.tick(1000);
    final steps = r.attemptSucceeded(1, 1200);
    expect((steps.single as ReconnectFinished).outcome, ReconnectOutcome.connected);
    expect(r.outcome, ReconnectOutcome.connected);
    expect(r.nextDeadline, isNull);
    r.dispose();
    expect(() => r.tick(0), throwsStateError);

    final c = Reconnector(0, policy: const ReconnectPolicy(maxAttempts: 2));
    expect((c.cancel().single as ReconnectFinished).outcome, ReconnectOutcome.cancelled);
    c.dispose();
  });

  test('what to send once reconnected', () {
    const streaming = ActivityAtDrop(streaming: true, sdLogging: false);
    const both = ActivityAtDrop(streaming: true, sdLogging: true);
    expect(planStreamResume(streaming, streaming: true, sdLogging: false), StreamResume.none);
    expect(planStreamResume(streaming, streaming: false, sdLogging: false), StreamResume.startStreaming);
    expect(planStreamResume(both, streaming: false, sdLogging: true), StreamResume.startStreaming);
    expect(planStreamResume(both, streaming: false, sdLogging: false), StreamResume.startStreamingAndLogging);
    expect(planStreamResume(both), StreamResume.startStreaming);
    expect(
      planStreamResume(const ActivityAtDrop(streaming: false, sdLogging: true), streaming: false, sdLogging: false),
      StreamResume.none,
    );
  });
}
