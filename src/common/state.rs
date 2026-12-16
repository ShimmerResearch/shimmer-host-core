//! A link's state, the same for every family's protocol: each family's protocol moves through
//! these, and the C ABI gives them one set of codes (`SHIMMER_STATE_*`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Disconnected,
    Connecting,
    Ready,
    Starting,
    Streaming,
    Stopping,
    Failed,
    /// The data-rate test is running, from its start command until the link is handed back.
    Testing,
    /// A configuration is being written, read back and taken in, from READY until READY again;
    /// or read again on its own (`inquire`, `read_calibration_dump`, C ABI 27).
    Configuring,
    /// The factory self-test is running, from its command until the link is handed back.
    FactoryTesting,
    /// A file on the SD card is being downloaded, from its first window to its end (C ABI 14).
    Transferring,
}
