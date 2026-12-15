// Reconnecting after a lost link (C ABI 33): the core's reconnect, driven like the protocol, and
// what to send once the link is back.

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'errors.dart';
import 'native.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerReconnector>)>>(
    shimmer_host_core_reconnector_free,
  ).cast(),
);

/// When to try reconnecting, and when to stop ([Reconnector.withPolicy]). All times in
/// milliseconds. The core replaces what it cannot use: a [backoffFactor] that is not finite or is
/// below 1, and an [attemptTimeoutMs] of 0, take the default policy's ([Reconnector.new]).
final class ReconnectPolicy {
  const ReconnectPolicy({
    required this.initialDelayMs,
    required this.retryDelayMs,
    required this.backoffFactor,
    required this.maxDelayMs,
    required this.attemptTimeoutMs,
    required this.settleMs,
    this.maxAttempts,
    this.maxDurationMs,
  });

  /// Wait before the first try: a device that has just dropped the link takes a moment to
  /// advertise again (BLE) or to accept a new RFCOMM link.
  final int initialDelayMs;

  /// Wait before the second try. Each later wait is this times [backoffFactor].
  final int retryDelayMs;

  /// How much longer each wait is than the one before. 1 keeps them equal.
  final double backoffFactor;

  /// The longest wait between tries.
  final int maxDelayMs;

  /// How long one try may take before it is abandoned.
  final int attemptTimeoutMs;

  /// After abandoning a try, how long to wait for the host to report it over before the next one is
  /// due. A try that still holds the link would make the next fail.
  final int settleMs;

  /// Stop after this many tries; null (or 0) until cancelled.
  final int? maxAttempts;

  /// Stop once the next try would start later than this after the link was lost; null (or 0) for
  /// no limit.
  final int? maxDurationMs;
}

/// Why a try was abandoned.
enum ReconnectAbandonReason {
  /// It overran [ReconnectPolicy.attemptTimeoutMs].
  timeout(SHIMMER_RECONNECT_ABANDONED_TIMEOUT),

  /// The host cancelled the reconnect.
  cancelled(SHIMMER_RECONNECT_ABANDONED_CANCELLED);

  const ReconnectAbandonReason(this.code);
  final int code;
}

/// How a reconnect ended.
enum ReconnectOutcome {
  connected(SHIMMER_RECONNECT_OUTCOME_CONNECTED),
  cancelled(SHIMMER_RECONNECT_OUTCOME_CANCELLED),
  gaveUp(SHIMMER_RECONNECT_OUTCOME_GAVE_UP);

  const ReconnectOutcome(this.code);
  final int code;
}

/// What the host does next for a reconnect, in order.
sealed class ReconnectAction {
  const ReconnectAction();
}

/// Start try [attempt]: open a new link to the same device and run the handshake, each try a new
/// link and a new protocol; then [Reconnector.attemptSucceeded] or [Reconnector.attemptFailed].
final class ReconnectStartAttempt extends ReconnectAction {
  const ReconnectStartAttempt(this.attempt);
  final int attempt;
}

/// Stop try [attempt] and release what it holds (for BLE, disconnect the device, which ends a
/// connect still pending); then [Reconnector.attemptFailed] once it has unwound.
final class ReconnectAbandonAttempt extends ReconnectAction {
  const ReconnectAbandonAttempt(this.attempt, this.reason);
  final int attempt;
  final ReconnectAbandonReason reason;
}

/// Try [attempt] failed: [timedOut] if it was abandoned for overrunning; [nextDelayMs] how long
/// until the next try, null when giving up.
final class ReconnectAttemptFailed extends ReconnectAction {
  const ReconnectAttemptFailed(this.attempt, this.timedOut, this.nextDelayMs);
  final int attempt;
  final bool timedOut;
  final int? nextDelayMs;
}

/// Try [attempt], already abandoned, connected anyway: close that link.
final class ReconnectCloseLateLink extends ReconnectAction {
  const ReconnectCloseLateLink(this.attempt);
  final int attempt;
}

/// The reconnect is over.
final class ReconnectFinished extends ReconnectAction {
  const ReconnectFinished(this.outcome);
  final ReconnectOutcome outcome;
}

/// One reconnect after a lost link, from the loss to its outcome, with no I/O and no clock (see the
/// C header, "Reconnecting after a lost link"). Made when the link is lost; the host passes its
/// monotonic time to every call, calls [tick] at [nextDeadline], reports how each try it started
/// ended, and does each action the calls return, in order. A report about a try that is not the
/// current one is ignored, but an abandoned try that connects anyway is answered with
/// [ReconnectCloseLateLink].
final class Reconnector implements Finalizable {
  /// A reconnect with the core's default policy, the link lost at [monotonicMs]: tries at 1 s, then
  /// 2, 4, 8 and every 15 s after that, each allowed 30 s, a 5 s settle after an abandoned try, until
  /// cancelled.
  Reconnector(int monotonicMs) : this._(afterAbiCheck(() => shimmer_host_core_reconnector_new(monotonicMs)));

  /// A reconnect with [policy], the link lost at [monotonicMs].
  Reconnector.withPolicy(ReconnectPolicy policy, int monotonicMs)
    : this._(
        afterAbiCheck(
          () => shimmer_host_core_reconnector_new_with_policy(
            policy.initialDelayMs,
            policy.retryDelayMs,
            policy.backoffFactor,
            policy.maxDelayMs,
            policy.attemptTimeoutMs,
            policy.settleMs,
            policy.maxAttempts ?? -1,
            policy.maxDurationMs ?? -1,
            monotonicMs,
          ),
        ),
      );

  Reconnector._(this._r) {
    if (_r == nullptr) throw StateError('the shimmer-host-core library could not make a reconnect');
    _finalizer.attach(this, _r.cast(), detach: this);
  }

  Pointer<ShimmerReconnector> _r;

  /// Frees the core's reconnect now. The object cannot be used afterwards.
  void dispose() {
    if (_r == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_reconnector_free(_r);
    _r = nullptr;
  }

  Pointer<ShimmerReconnector> get _handle {
    if (_r == nullptr) throw StateError('this reconnect has been disposed of');
    return _r;
  }

  /// The monotonic time has reached [nextDeadline]: a try that is due starts, one that overran is
  /// abandoned.
  List<ReconnectAction> tick(int monotonicMs) => _actions(shimmer_host_core_reconnector_tick(_handle, monotonicMs));

  /// Try [attempt] connected and finished its handshake.
  List<ReconnectAction> attemptSucceeded(int attempt, int monotonicMs) =>
      _actions(shimmer_host_core_reconnector_attempt_succeeded(_handle, attempt, monotonicMs));

  /// Try [attempt] failed, or, once abandoned, has unwound.
  List<ReconnectAction> attemptFailed(int attempt, int monotonicMs) =>
      _actions(shimmer_host_core_reconnector_attempt_failed(_handle, attempt, monotonicMs));

  /// The host stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled.
  List<ReconnectAction> cancel() => _actions(shimmer_host_core_reconnector_cancel(_handle));

  /// When to call [tick] next, on the monotonic clock; null when nothing is due (a try under way
  /// that has not overrun, or the reconnect over).
  int? get nextDeadline {
    final d = shimmer_host_core_reconnector_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  List<ReconnectAction> _actions(int code) {
    check(code);
    return using((a) {
      final r = _handle;
      final count = a<Uint32>();
      final out = <ReconnectAction>[];
      for (
        var kind = shimmer_host_core_reconnector_next_action(r);
        kind != SHIMMER_RECONNECT_ACTION_NONE;
        kind = shimmer_host_core_reconnector_next_action(r)
      ) {
        final v = doublesOf(shimmer_host_core_reconnector_action_values(r, count), count.value);
        double at(int i) => i < v.length ? v[i] : double.nan;
        int n(int i) => at(i).isFinite ? at(i).truncate() : 0;
        out.add(switch (kind) {
          SHIMMER_RECONNECT_ACTION_START_ATTEMPT => ReconnectStartAttempt(n(0)),
          SHIMMER_RECONNECT_ACTION_ABANDON_ATTEMPT => ReconnectAbandonAttempt(
            n(0),
            ReconnectAbandonReason.values.firstWhere((w) => w.code == n(1), orElse: () => throw UnknownEvent(n(1))),
          ),
          SHIMMER_RECONNECT_ACTION_ATTEMPT_FAILED => ReconnectAttemptFailed(n(0), at(1) == 1, at(2) < 0 ? null : n(2)),
          SHIMMER_RECONNECT_ACTION_CLOSE_LATE_LINK => ReconnectCloseLateLink(n(0)),
          SHIMMER_RECONNECT_ACTION_FINISHED => ReconnectFinished(
            ReconnectOutcome.values.firstWhere((o) => o.code == n(1), orElse: () => throw UnknownEvent(n(1))),
          ),
          _ => throw UnknownEvent(kind),
        });
      }
      return out;
    });
  }
}

/// What to send once the link is back ([planStreamResume]).
enum StreamResumeAction {
  /// Nothing: no stream to put back, or it never stopped.
  none(SHIMMER_LOGANDSTREAM_STREAM_RESUME_NONE),

  /// Start streaming: the log, if there was one, went on.
  startStreaming(SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING),

  /// Start streaming and logging: the log ended too.
  startStreamingAndLogging(SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING_AND_LOGGING);

  const StreamResumeAction(this.code);
  final int code;
}

/// What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
/// link was lost (C ABI 33). The firmware stops the stream on a lost link and leaves an SD log
/// running, so a stream comes back as a stream, and as stream and log only when the status read
/// after the reconnect says the log ended too; with no status it never starts a second log. Before:
/// whether the device was streaming to this host ([streamingBefore]) and logging to its SD card
/// ([sdLoggingBefore]). After, as the status read once the link is back says: null for unknown, and
/// both null for no status. A Verisense has no SD log in this sense: pass false.
StreamResumeAction planStreamResume({
  required bool streamingBefore,
  required bool sdLoggingBefore,
  bool? streamingAfter,
  bool? sdLoggingAfter,
}) {
  checkAbi();
  int after(bool? known) => known == null ? -1 : (known ? 1 : 0);
  final code = shimmer_host_core_logandstream_plan_stream_resume(
    streamingBefore ? 1 : 0,
    sdLoggingBefore ? 1 : 0,
    after(streamingAfter),
    after(sdLoggingAfter),
  );
  return StreamResumeAction.values.firstWhere((s) => s.code == code, orElse: () => throw UnknownEvent(code));
}
