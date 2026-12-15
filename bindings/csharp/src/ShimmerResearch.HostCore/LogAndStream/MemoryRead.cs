namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// What a read by address read (C ABI 21): <see cref="LogAndStreamProtocol.ReadConfigurationMemory"/>
    /// or <see cref="LogAndStreamProtocol.ReadExpansionBoardMemory"/>, as
    /// <see cref="LogAndStreamProtocol.MemoryRead"/> gives it.
    /// </summary>
    public sealed class MemoryRead
    {
        /// <summary>GET_INFOMEM, the configuration memory's read.</summary>
        public const int ConfigurationMemory = 0x8E;
        /// <summary>GET_DAUGHTER_CARD_MEM, the expansion board's.</summary>
        public const int ExpansionBoardMemory = 0x69;

        /// <summary><see cref="ConfigurationMemory"/> or <see cref="ExpansionBoardMemory"/>.</summary>
        public int Command { get; }
        /// <summary>The first byte's offset, as the call gave it.</summary>
        public int Offset { get; }
        public byte[] Bytes { get; }

        internal MemoryRead(int command, int offset, byte[] bytes)
        {
            Command = command;
            Offset = offset;
            Bytes = bytes;
        }
    }
}
