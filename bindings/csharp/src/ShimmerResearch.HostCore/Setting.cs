using System.Collections.Generic;

namespace ShimmerResearch.HostCore
{
    /// <summary>One value a setting takes, with the Java driver's label for it.</summary>
    public sealed record SettingOption(long Value, string Label);

    /// <summary>A setting a configuration has (<see cref="LogAndStream.Configuration.Settings"/>).</summary>
    /// <param name="Key">Its name, e.g. "gyro_range": the same in every release and binding.</param>
    /// <param name="Label">What the Java driver calls it, for display.</param>
    /// <param name="IsText">Text (a name: GetText, SetText) rather than a number.</param>
    /// <param name="ReadOnly">Why it can be read but not set; null if it can be set.</param>
    /// <param name="Options">The values it takes where it is a choice; empty for a number or text.</param>
    public sealed record Setting(string Key, string Label, bool IsText, string? ReadOnly, IReadOnlyList<SettingOption> Options);
}
