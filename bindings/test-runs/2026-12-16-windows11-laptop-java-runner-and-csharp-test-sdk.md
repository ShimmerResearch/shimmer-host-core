# Java with the USB runner on SerialLink, and C# on the newer test SDK, with no hardware

- **When:** 2026-12-16
- **Commit:**
  - Java: `3dbda342`, the head of the change that moved the Java USB runner onto `SerialLink`
    (#283). Its tree is `main`'s at `00739fb7`.
  - C#: `main` at `c35069c7`, with `Microsoft.NET.Test.Sdk` 18.13.0 in place of 18.12.0 in the
    three test projects, as #237 has it; that was merged afterwards, as `b5fc7346`.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44), built with Rust 1.99.0 (MSVC) at `e9eb4f6c`'s tree, which
  no later commit on `main` changes; Corretto JDK 17.0.21 with the Gradle wrapper; .NET SDK 10.0.301
- **Hardware:** none

| What | Result |
|---|---|
| Java: `./gradlew test` in `bindings/java` | passed: 558 |
| Java: `./gradlew hilTest` (the HIL runners' offline tests) | passed: 28 |
| C#: `dotnet test tests/ShimmerResearch.HostCore.Tests --configuration Release` | passed: 536 |
| C#: `dotnet test examples/Capture/ShimmerCapture.Tests --configuration Release` | passed: 55 |
| C#: `dotnet test examples/Capture/ShimmerCapture.UiTests --configuration Release` | passed: 7 |

**Not run:**

- **`hilUsb` on a unit:** the runner compiled and its offline tests passed here, but it opened no
  port. It has run on units only from a Mac
  ([2026-12-16-macmini-m4-hil-java-usb-serial-link.md](2026-12-16-macmini-m4-hil-java-usb-serial-link.md)).
- **`checkJar` and `captureTest`:** the change reaches neither.

## Findings

Nothing failed.

## Notes

- **Why the Java run:** the runner no longer refuses Windows, so its source set has to compile and
  its offline tests pass there.
- **Why the C# run:** the test SDK's update was 38 commits behind `main` and had no checks, so it
  was tried on `main` here before being brought up to date.
