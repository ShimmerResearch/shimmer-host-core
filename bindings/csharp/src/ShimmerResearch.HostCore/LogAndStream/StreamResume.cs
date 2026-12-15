using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>What to send to a Shimmer3 or Shimmer3R once reconnected (<see cref="StreamResume.Plan(bool, bool, bool?, bool?)"/>).</summary>
    public enum StreamResumeAction
    {
        /// <summary>Nothing: it was not streaming, or it still is.</summary>
        None = Abi.StreamResumeNone,
        /// <summary>Start streaming.</summary>
        StartStreaming = Abi.StreamResumeStartStreaming,
        /// <summary>Start streaming and logging: the log ended with the link.</summary>
        StartStreamingAndLogging = Abi.StreamResumeStartStreamingAndLogging,
    }

    /// <summary>The stream-resume planner, for a Shimmer3 or Shimmer3R a <see cref="Reconnector"/> has back.</summary>
    public static class StreamResume
    {
        /// <summary>
        /// What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when
        /// the link was lost.
        /// </summary>
        /// <param name="streamingBefore">It was streaming to this host when the link was lost.</param>
        /// <param name="sdLoggingBefore">It was logging to its SD card then. A Verisense has no SD log in this sense: false.</param>
        /// <param name="streamingAfter">Whether it is streaming, as the status read once the link is back says; null if unknown.</param>
        /// <param name="sdLoggingAfter">Whether it is logging, as that status says; null if unknown. Both null: no status.</param>
        /// <remarks>
        /// The firmware stops the stream on a lost link and leaves an SD log running
        /// (log-and-stream-common <c>Comms/shimmer_bt_uart.c</c>, <c>Sensing/shimmer_sensing.c</c>), so a
        /// stream comes back as a stream, and as stream and log only when the status says the log ended
        /// too. A log running on its own goes on without the link, and one that ended is not restarted;
        /// without a status a second log is never started on a guess.
        /// </remarks>
        public static StreamResumeAction Plan(bool streamingBefore, bool sdLoggingBefore, bool? streamingAfter, bool? sdLoggingAfter)
        {
            Library.EnsureLoaded();
            var action = Native.shimmer_host_core_logandstream_plan_stream_resume(streamingBefore ? 1 : 0, sdLoggingBefore ? 1 : 0,
                Known(streamingAfter), Known(sdLoggingAfter));
            return action switch
            {
                Abi.StreamResumeNone => StreamResumeAction.None,
                Abi.StreamResumeStartStreaming => StreamResumeAction.StartStreaming,
                Abi.StreamResumeStartStreamingAndLogging => StreamResumeAction.StartStreamingAndLogging,
                _ => throw new ShimmerLibraryException($"unknown stream resume {action} from the shimmer-host-core library"),
            };
        }

        /// <summary>As <see cref="Plan(bool, bool, bool?, bool?)"/>, with the status read once the link is back (<see cref="DeviceStatus.Of(Event)"/>); null for none.</summary>
        public static StreamResumeAction Plan(bool streamingBefore, bool sdLoggingBefore, DeviceStatus? statusAfter) =>
            Plan(streamingBefore, sdLoggingBefore, statusAfter?.Streaming, statusAfter?.SdLogging);

        private static int Known(bool? value) => value == null ? -1 : value.Value ? 1 : 0;
    }
}
