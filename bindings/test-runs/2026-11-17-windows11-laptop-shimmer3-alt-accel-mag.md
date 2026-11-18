# A Shimmer3's alternative accel and mag: the core's tests, no hardware

- **When:** 2026-11-17
- **Commit:** `e982df9`, the branch that gives a Shimmer3's alternative accel and mag their packet
  bytes (#106), with main merged in
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), from `rust-toolchain.toml`
- **Units:** none.

What changed: on a Shimmer3, channel IDs 0x14-0x16 (the MPU9x50's or ICM-20948's accel, int16
big-endian) and 0x17-0x19 (its magnetometer, int16 little-endian) now take two bytes each and are
decoded raw only, streamed and from SD data files. Before, they took no bytes there, so a stream
with either sensor on was sized wrongly from the first packet. A Shimmer3R is unchanged.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release` | 102 suites, 1,672 passed, 0 failed. `java_driver_sensor_decode` among them: the 4 new cases (3 streamed, 1 SD data file) and the 38 before them, every column and value as the Java driver's |
| The same, again at `8501458`, with main's #117 merged in | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 102 suites, 1,673 passed, 0 failed. On Rust 1.99.0's GNU toolchain, not the MSVC one above |

## Not run here, and why

| What | Why |
|---|---|
| The bindings, and the traces replayed by WebAssembly | the C ABI is unchanged at 23, and no trace or vector file changed |
| A unit | none in this sitting. The pull request describes a capture from two Shimmer3s on LogAndStream v1.01.009 decoded by this branch. That run is not recorded here: this sitting did not see it, and its machine and commands are not known. It needs a run file of its own from whoever ran it |
