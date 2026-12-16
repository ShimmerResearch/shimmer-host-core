namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// A run of configuration bytes the firmware rewrites itself on a write (C ABI 34): from byte
    /// <paramref name="Start"/>, <paramref name="Length"/> bytes, and in each the bits in
    /// <paramref name="Mask"/> (0xFF the whole byte).
    /// </summary>
    public sealed record RewrittenRange(int Start, int Length, int Mask);
}
