using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>What to send to a Shimmer3 or Shimmer3R once reconnected (<see cref="Reconnector.PlanStreamResume(bool, bool, bool?, bool?)"/>).</summary>
    public enum StreamResumeAction
    {
        /// <summary>Nothing: it was not streaming, or it still is.</summary>
        None = Abi.StreamResumeNone,
        /// <summary>Start streaming.</summary>
        StartStreaming = Abi.StreamResumeStartStreaming,
        /// <summary>Start streaming and logging: the log ended with the link.</summary>
        StartStreamingAndLogging = Abi.StreamResumeStartStreamingAndLogging,
    }
}
