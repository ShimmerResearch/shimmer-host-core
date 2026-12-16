namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>One ExG mode a device has (C ABI 34): the picker's label and the sensor key that turns it on.</summary>
    public sealed record ExgMode(string Label, string Sensor);

    /// <summary>
    /// One enabled sensor's own rate against the sampling rate (C ABI 34): the sensor's key, its rate in
    /// hertz, and whether it takes a sample at least as often as the stream's.
    /// </summary>
    public sealed record RateRow(string Sensor, double Hz, bool Covers);
}
