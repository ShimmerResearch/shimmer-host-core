# A packet's arrival with the link's checksums off: its own read, not the next packet's

**When:** 2026-12-02. **Commit:** the `DEV-1646_crc_off_arrival` branch on `main` at `1bf6e8f`
(C ABI 36, unchanged). **Machine:** a Windows 11 laptop. **Hardware:** none; the recorded sensor
only.

## What changed

With the link's checksums off, a data packet is framed only once the next frame's first byte has
arrived, and it was stamped with the read that framed it. So each packet's `System_Timestamp`, and
a stream placed on the host's clock (no clock read, or a clock never set), came one read late: up
to a sample period. The framer now keeps each read's arrival, and a packet arrives with the read
that carried its last byte, as with checksums on. With checksums on nothing changes: the Java
driver's replay of the recorded sessions (`tests/data/java_*_session.csv`) stamps a packet split
across reads with the read that completes it, and the core still matches it to the bit.

First tried: the read that carried the packet's first byte. The Java comparisons
(`tests/replay.rs`) refused it at the first sample of each recorded session, so it was dropped.

## The tests

Two new tests in `tests/crc_mode.rs`, both failing on `main` before the change:

- `without_checksums_each_packet_is_stamped_with_its_own_arrival`: three packets 20 ms apart, each
  a read; before, each was stamped with the next read, 20 ms late, and the host-placed stream
  started there.
- `a_packet_split_across_reads_is_stamped_with_its_last_byte_s`: with one checksum byte and with
  none, packets split across reads and two in one read.

## Traces regenerated

Two, both recorded with the checksums off; read line by line. Only `System_Timestamp` and
`System_Timestamp_Plot` moved, every other value as before:

- `older_shimmer3_v0_5_3_handshake_and_stream` (LogAndStream before checksums): six packets, each
  20 ms earlier (the last 25 ms, confirmed by the read that carried STOP_STREAMING's ACK).
- `audio_sound_level_stream`: two packets, each 3 ms earlier; they ended exactly at the end of a
  read.

## Toolchains

Rust as `rust-toolchain.toml` pins it, through the Visual Studio 18 Build Tools; Node 24; Python
3.10; JDK 17; .NET 8.

## Results

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release` | 1,966 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 378 of 378 traces and 9 of 9 Verisense vector files replayed |
| TypeScript | `npm ci`, `npm run build`, `npm test` | 598 of 598 |
| React Native | `npm test` in `bindings/typescript/react-native` | 47 of 47 |
| Python | `python -m pytest -q` in `bindings/python` | 627 passed, 1 skipped (the Capture window test: PySide6 not installed in this environment) |
| Java | `gradlew test` in `bindings/java` | 517 passed |
| C# | `dotnet test` of `ShimmerResearch.HostCore.Tests` | 493 passed |

## Not run

- Swift, Dart and Flutter: no Xcode or Dart toolchain on this machine.
- Android, and the Capture apps: the change is the core's and every binding replays it through the
  C ABI.
- `cargo fmt --check` and `cargo clippy -D warnings`: both fail on `main` as it is (formatting across
  the tree, four clippy lints in untouched code). The new code was formatted on its own.
- Any unit over a link, with the checksums off or on.
