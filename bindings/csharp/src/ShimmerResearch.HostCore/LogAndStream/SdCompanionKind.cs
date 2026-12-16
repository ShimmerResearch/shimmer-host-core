using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// A kind of file the firmware writes beside a data file (C ABI 22). Each kind has a root of its
    /// own on the card, with the data file's path under it: events/ for the event file, which has the
    /// data file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to
    /// it. <see cref="LogAndStreamProtocol.SdCompanionPath"/> gives a data path's companion, and
    /// <see cref="LogAndStreamProtocol.SdDataPathForCompanion"/> the data path a companion belongs with.
    /// </summary>
    /// <param name="Index">Its number, as <see cref="LogAndStreamProtocol.SdCompanionPath"/> takes it.</param>
    /// <param name="Name">The root of its tree on the card: "events", "audio".</param>
    /// <param name="Extensions">Its files' extensions, each with its dot and one file each (".WAV", ".AFP"); none for the event file.</param>
    public sealed record SdCompanionKind(int Index, string Name, IReadOnlyList<string> Extensions)
    {
        /// <summary>Every kind, as the library lists them: the event file's, then the audio files'.</summary>
        public static IReadOnlyList<SdCompanionKind> All
        {
            get
            {
                Library.EnsureLoaded();
                var count = Native.shimmer_host_core_logandstream_sd_companion_kind_count();
                var kinds = new SdCompanionKind[count];
                for (uint kind = 0; kind < count; kind++)
                {
                    var extensions = new string[Native.shimmer_host_core_logandstream_sd_companion_extension_count(kind)];
                    for (uint i = 0; i < extensions.Length; i++)
                        extensions[i] = Utf8.Read(Native.shimmer_host_core_logandstream_sd_companion_extension(kind, i)) ?? "";
                    kinds[kind] = new SdCompanionKind((int)kind, Utf8.Read(Native.shimmer_host_core_logandstream_sd_companion_kind_name(kind)) ?? "", extensions);
                }
                return kinds;
            }
        }
    }
}
