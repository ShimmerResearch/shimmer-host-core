# GitHub CI on main, the last before it was turned off

- **When:** 2026-11-03, 08:02 UTC (the push of #53)
- **Commit:** `d4974d8`
- **Where:** GitHub Actions, `.github/workflows/ci.yml`
- **Who:** CI

Every job passed:

| Job | Runner | Result |
|---|---|---|
| core, Java, Python | windows-latest, macos-latest, ubuntu-22.04 | passed |
| Java jar, every platform | ubuntu | passed |
| WebAssembly (Node) | ubuntu | passed |
| Android (AAR, traces on an emulator) | ubuntu, x86_64 emulator | passed |
| Swift (traces on macOS; iOS and the iOS Simulator compiled) | macos-latest | passed |
| Shimmer Capture (Rust) example, against the recorded sensor | ubuntu, Chrome | passed |

**What it did not cover:**
- **C#, Dart and Flutter:** their jobs were added after this run.
- **The rest of the workflow:** after this, CI was disabled by hand (`gh workflow list`: `disabled_manually`). No run since has covered any of `ci.yml`: the next 26 commits on main, #54 to #80, had no CI.
