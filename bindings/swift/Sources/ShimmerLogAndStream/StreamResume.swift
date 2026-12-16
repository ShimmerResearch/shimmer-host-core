import CShimmerHostCore

// What to send to a Shimmer3 or Shimmer3R once a lost link is back (C ABI 33).

/// What to send once the link is back (`planStreamResume`).
public enum StreamResumeAction: Hashable, Sendable {
    /// Nothing: no stream to put back, or it never stopped.
    case none
    /// Start streaming: the log, if there was one, went on.
    case startStreaming
    /// Start streaming and logging: the log ended too.
    case startStreamingAndLogging
}

/// What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
/// link was lost (C ABI 33). The firmware stops the stream on a lost link and leaves an SD log
/// running, so a stream comes back as a stream, and as stream and log only when the status read
/// after the reconnect says the log ended too; with no status it never starts a second log.
/// Before: whether the device was streaming to this host and logging to its SD card. After, as the
/// status read once the link is back says: nil for unknown, and both nil for no status. A Verisense
/// has no SD log in this sense: pass false. Any answer this binding does not know is taken as
/// `.none`, which sends nothing.
public func planStreamResume(
    streamingBefore: Bool, sdLoggingBefore: Bool, streamingAfter: Bool? = nil, sdLoggingAfter: Bool? = nil
) -> StreamResumeAction {
    let after = { (known: Bool?) -> Int32 in known.map { $0 ? 1 : 0 } ?? -1 }
    switch shimmer_host_core_logandstream_plan_stream_resume(
        streamingBefore ? 1 : 0, sdLoggingBefore ? 1 : 0, after(streamingAfter), after(sdLoggingAfter))
    {
    case SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING: return .startStreaming
    case SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING_AND_LOGGING: return .startStreamingAndLogging
    default: return .none
    }
}
