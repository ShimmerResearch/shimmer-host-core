# Shimmer Capture's Avalonia UI tests, for the CI step that runs them (#121): Windows, no hardware

- **When:** 2026-11-20
- **Commit:** `c424b05`, the Dependabot branch (#121). Its code is main's `99f964d`. The CI step that runs these tests, added after this run in `7bde192`, changes only `.github/workflows/ci.yml`.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 with the GNU host (`x86_64-pc-windows-gnu`). The MSVC build stopped at `link.exe not found`, because this machine has no C++ build tools.
  - .NET SDK 10.0.404, the tests targeting net8.0 (net8.0-windows10.0.22621.0 on Windows)
- **Units:** none. The window ran against the recorded sensor.

## The tests

| Suite | Command | Result |
|---|---|---|
| Shimmer Capture's window (Avalonia, headless, drawn with Skia) | `cargo +1.99.0-x86_64-pc-windows-gnu build --release`, then `dotnet test examples/Capture/ShimmerCapture.UiTests --configuration Release` in `bindings/csharp` | 4 passed, 0 failed, 0 skipped, in 40 s. The app built for net8.0-windows10.0.22621.0 |

## Not run here, and why

| What | Why |
|---|---|
| The core's tests, the C# binding's, and Capture's own tests | This run covers only the step CI gains. The code is main's, unchanged |
| The UI tests on macOS and Linux | CI would run them, but CI is off |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting |
