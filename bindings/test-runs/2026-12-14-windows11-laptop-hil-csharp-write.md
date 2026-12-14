# HIL, csharp: config.sampling_rate

- **When:** 2026-12-14
- **Commit:** `af97b19dc37862e99fc65d3f024c27c6b0f7c03d`
- **Where:** windows11-laptop, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 40); .NET SDK 10.0.301; Rust 1.99.0 (rust-toolchain.toml), MSVC 14.51 Build Tools
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; E747AA7D2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `config.sampling_rate` (csharp, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; write 256 Hz: sampling rate 256 Hz: 1 configuration chunk(s) written and read back; fresh verify 256 Hz: 256 Hz; write 512 Hz: sampling rate 512 Hz: 1 configuration chunk(s) written and read back; fresh verify 512 Hz: 512 Hz; restore 51.2 Hz: sampling rate 51.2 Hz: 1 configuration chunk(s) written and read back; fresh verify 51.2 Hz |
| `config.sampling_rate` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; write 256 Hz: sampling rate 256 Hz: 1 configuration chunk(s) written and read back; fresh verify 256 Hz: 256 Hz; write 512 Hz: sampling rate 512 Hz: 1 configuration chunk(s) written and read back; fresh verify 512 Hz: 512 Hz; restore 51.2 Hz: sampling rate 51.2 Hz: 1 configuration chunk(s) written and read back; fresh verify 51.2 Hz |

**Not run:** Only config.sampling_rate was asked for (--items); the quick group ran earlier the same day (2026-12-14-windows11-laptop-hil-csharp.md); A trial ahead of wave 3 (DEV-1713), not a release gate: this commit is not tagged

## Findings

Nothing failed.
