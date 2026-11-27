namespace ShimmerResearch.LogAndStream
{
    /// <summary>What places a stream on the time axis (C ABI 28, SHIMMER_TIMELINE_).</summary>
    public enum TimelineSource
    {
        /// <summary>The device is not known yet.</summary>
        None = 0,
        /// <summary>The host's clock at the first packet, with the device's time added to it.</summary>
        Host = 1,
        /// <summary>The device's real-time clock as a read of it gave it, taken forward by the host's time since.</summary>
        ClockEstimated = 2,
        /// <summary>As <see cref="ClockEstimated"/>, aligned to the packet's own 24-bit counter (a Shimmer3R's).</summary>
        ClockAligned = 3,
    }

    /// <summary>
    /// <see cref="LogAndStreamProtocol.StreamTimeline"/>: the source, the device's clock minus the host's at
    /// the middle of the read's round trip, and the most the placement can be out by, in milliseconds; the
    /// last two NaN where there is no read (<see cref="TimelineSource.None"/>, <see cref="TimelineSource.Host"/>).
    /// </summary>
    public sealed record StreamTimeline(TimelineSource Source, double SkewMs, double UncertaintyMs);

    /// <summary>One ExG mode a device has (C ABI 28): the picker's label and the sensor key that turns it on.</summary>
    public sealed record ExgMode(string Label, string Sensor);

    /// <summary>
    /// One enabled sensor's own rate against the sampling rate (C ABI 28): the sensor's key, its rate in
    /// hertz, and whether it takes a sample at least as often as the stream's.
    /// </summary>
    public sealed record RateRow(string Sensor, double Hz, bool Covers);
}
