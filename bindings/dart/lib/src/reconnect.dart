import 'dart:ffi';

import 'core.dart';
import 'native.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerReconnect>)>>(shimmer_logandstream_reconnect_free).cast(),
);

/// When to try reconnecting, and when to stop. Times in milliseconds; what is left out is the
/// library's default.
final class ReconnectPolicy {
  const ReconnectPolicy({
    this.initialDelayMs = SHIMMER_RECONNECT_DEFAULT_INITIAL_DELAY_MS,
    this.retryDelayMs = SHIMMER_RECONNECT_DEFAULT_RETRY_DELAY_MS,
    this.backoffFactor = SHIMMER_RECONNECT_DEFAULT_BACKOFF_FACTOR,
    this.maxDelayMs = SHIMMER_RECONNECT_DEFAULT_MAX_DELAY_MS,
    this.attemptTimeoutMs = SHIMMER_RECONNECT_DEFAULT_ATTEMPT_TIMEOUT_MS,
    this.settleMs = SHIMMER_RECONNECT_DEFAULT_SETTLE_MS,
    this.maxAttempts = 0,
    this.maxDurationMs = 0,
  });

  /// The wait before the first try.
  final int initialDelayMs;

  /// The wait before the second try.
  final int retryDelayMs;

  /// How much longer each later wait is than the one before; 1 keeps them equal.
  final double backoffFactor;

  /// The longest wait between tries.
  final int maxDelayMs;

  /// How long one try may take before it is abandoned.
  final int attemptTimeoutMs;

  /// After abandoning a try, how long to wait for it to be reported over before the next is due.
  final int settleMs;

  /// Stop after this many tries; 0 until cancelled.
  final int maxAttempts;

  /// Stop once the next try would start later than this after the link was lost; 0 for no limit.
  final int maxDurationMs;
}

/// Why a try was abandoned.
enum AbandonReason { timeout, cancelled }

/// How a reconnect ended.
enum ReconnectOutcome { connected, cancelled, gaveUp }

/// What the host does next.
sealed class ReconnectStep {
  const ReconnectStep();
}

/// Open a new link to the same device and run the handshake, then [Reconnector.attemptSucceeded]
/// or [Reconnector.attemptFailed].
final class ReconnectStart extends ReconnectStep {
  const ReconnectStart(this.attempt);
  final int attempt;
}

/// Stop this try and release what it holds, then report it over with [Reconnector.attemptFailed].
final class ReconnectAbandon extends ReconnectStep {
  const ReconnectAbandon(this.attempt, this.reason);
  final int attempt;
  final AbandonReason reason;
}

/// This try failed. [nextDelayMs] is the wait until the next; null when giving up.
final class ReconnectAttemptFailed extends ReconnectStep {
  const ReconnectAttemptFailed(this.attempt, {required this.timedOut, required this.nextDelayMs});
  final int attempt;
  final bool timedOut;
  final int? nextDelayMs;
}

/// This try, already abandoned, connected anyway: close that link.
final class ReconnectCloseLateLink extends ReconnectStep {
  const ReconnectCloseLateLink(this.attempt);
  final int attempt;
}

/// The reconnect is over.
final class ReconnectFinished extends ReconnectStep {
  const ReconnectFinished(this.outcome);
  final ReconnectOutcome outcome;
}

/// What to send once reconnected.
enum StreamResume { none, startStreaming, startStreamingAndLogging }

/// What the device was doing for the host when the link was lost. A Verisense has no SD log in this
/// sense: [sdLogging] false.
final class ActivityAtDrop {
  const ActivityAtDrop({required this.streaming, required this.sdLogging});
  final bool streaming;
  final bool sdLogging;
}

int _flag(bool? v) => v == null ? -1 : (v ? 1 : 0);

/// What to send to a Shimmer3 or Shimmer3R, once reconnected, to put back what was running when the
/// link was lost: the firmware stops the stream on a lost link and leaves an SD log running. [streaming]
/// and [sdLogging] are what the status read after the handshake says, null for what it does not say.
StreamResume planStreamResume(ActivityAtDrop before, {bool? streaming, bool? sdLogging}) {
  final code = afterAbiCheck(
    () => shimmer_logandstream_reconnect_plan_resume(
      _flag(before.streaming),
      _flag(before.sdLogging),
      _flag(streaming),
      _flag(sdLogging),
    ),
  );
  check(code);
  return switch (code) {
    SHIMMER_RECONNECT_RESUME_NONE => StreamResume.none,
    SHIMMER_RECONNECT_RESUME_START_STREAMING => StreamResume.startStreaming,
    _ => StreamResume.startStreamingAndLogging,
  };
}

/// One reconnect, from the lost link to its outcome, as the library plans it, with no I/O and no
/// timers: made when the link is lost, its first try is due [ReconnectPolicy.initialDelayMs] later.
/// The host passes its monotonic time (milliseconds) to every call, calls [tick] when
/// [nextDeadline] is due, and does the steps each call returns, in order.
final class Reconnector implements Finalizable {
  /// The link was lost at [nowMs], on the monotonic clock.
  Reconnector(int nowMs, {ReconnectPolicy policy = const ReconnectPolicy()})
    : _r = afterAbiCheck(
        () => shimmer_logandstream_reconnect_new(
          nowMs,
          policy.initialDelayMs,
          policy.retryDelayMs,
          policy.backoffFactor,
          policy.maxDelayMs,
          policy.attemptTimeoutMs,
          policy.settleMs,
          policy.maxAttempts,
          policy.maxDurationMs,
        ),
      ) {
    if (_r == nullptr) throw StateError('the shimmer-logandstream library could not make a reconnect');
    _finalizer.attach(this, _r.cast(), detach: this);
  }

  Pointer<ShimmerReconnect> _r;

  Pointer<ShimmerReconnect> get _handle => _r == nullptr ? throw StateError('this reconnect has been disposed of') : _r;

  /// Frees the core's reconnect now. The object cannot be used afterwards.
  void dispose() {
    if (_r == nullptr) return;
    _finalizer.detach(this);
    shimmer_logandstream_reconnect_free(_r);
    _r = nullptr;
  }

  /// The deadline has come.
  List<ReconnectStep> tick(int monotonicMs) => _steps(shimmer_logandstream_reconnect_tick(_handle, monotonicMs));

  /// Try [attempt] connected and its handshake is done.
  List<ReconnectStep> attemptSucceeded(int attempt, int monotonicMs) =>
      _steps(shimmer_logandstream_reconnect_attempt_succeeded(_handle, attempt, monotonicMs));

  /// Try [attempt] failed, or an abandoned try has unwound.
  List<ReconnectStep> attemptFailed(int attempt, int monotonicMs) =>
      _steps(shimmer_logandstream_reconnect_attempt_failed(_handle, attempt, monotonicMs));

  /// Stops now: a try in progress is abandoned, and the host releases it.
  List<ReconnectStep> cancel() => _steps(shimmer_logandstream_reconnect_cancel(_handle));

  /// When to call [tick] next; null once it has ended.
  int? get nextDeadline {
    final d = shimmer_logandstream_reconnect_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// Tries started so far.
  int get attempts => shimmer_logandstream_reconnect_attempts(_handle);

  /// How it ended; null while it is active.
  ReconnectOutcome? get outcome => _outcome(shimmer_logandstream_reconnect_outcome(_handle));

  static ReconnectOutcome? _outcome(int code) => switch (code) {
    SHIMMER_RECONNECT_OUTCOME_CONNECTED => ReconnectOutcome.connected,
    SHIMMER_RECONNECT_OUTCOME_CANCELLED => ReconnectOutcome.cancelled,
    SHIMMER_RECONNECT_OUTCOME_GAVE_UP => ReconnectOutcome.gaveUp,
    _ => null,
  };

  List<ReconnectStep> _steps(int code) {
    check(code);
    final r = _handle;
    final out = <ReconnectStep>[];
    for (
      var kind = shimmer_logandstream_reconnect_next_step(r);
      kind != SHIMMER_RECONNECT_STEP_NONE;
      kind = shimmer_logandstream_reconnect_next_step(r)
    ) {
      final attempt = shimmer_logandstream_reconnect_step_attempt(r);
      final stepCode = shimmer_logandstream_reconnect_step_code(r);
      switch (kind) {
        case SHIMMER_RECONNECT_STEP_START:
          out.add(ReconnectStart(attempt));
        case SHIMMER_RECONNECT_STEP_ABANDON:
          out.add(
            ReconnectAbandon(
              attempt,
              stepCode == SHIMMER_RECONNECT_ABANDON_TIMEOUT ? AbandonReason.timeout : AbandonReason.cancelled,
            ),
          );
        case SHIMMER_RECONNECT_STEP_FAILED:
          final delay = shimmer_logandstream_reconnect_step_delay_ms(r);
          out.add(ReconnectAttemptFailed(attempt, timedOut: stepCode == 1, nextDelayMs: delay < 0 ? null : delay));
        case SHIMMER_RECONNECT_STEP_CLOSE_LATE_LINK:
          out.add(ReconnectCloseLateLink(attempt));
        case SHIMMER_RECONNECT_STEP_FINISHED:
          out.add(ReconnectFinished(_outcome(stepCode) ?? ReconnectOutcome.gaveUp));
      }
    }
    return out;
  }
}
