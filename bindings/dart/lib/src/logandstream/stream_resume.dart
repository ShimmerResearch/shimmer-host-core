// What to send to a Shimmer3 or Shimmer3R once a lost link is back (C ABI 33).

import '../core.dart';
import '../errors.dart';
import '../native.dart';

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
