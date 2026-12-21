# A failed SD listing keeps its status in C#, Python and Dart; the Capture Web layout names a derived ADC line by its ID

- **When:** 2026-12-21
- **Commit:** this change, at `db575680`, from `main` at `c49e6966` (C ABI 46)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.5; .NET SDK 10.0.301 (the tests on net8.0)
- **Hardware:** none

Two changes, neither in the core:

- The session's list-all in C# (`SdListAllAsync`), Python (`sd_list_all`) and Dart (`sdListAll`)
  fails with an error that keeps the path, the `SdResult` and how many entries were listed
  (`SdListingException`, `SdListingError`), as TypeScript's does. Each binding's new test replays
  the recorded card's listing of a session's `audio/` folder that the card does not have
  (`sd_card_companions`): the error's status is FatFs FR_NO_PATH, 5.
- `recordingLayoutCaptureWeb` (TypeScript) names an internal ADC line with a PPG or the resistance
  amplifier on it by the line's channel ID, in its place in the packet.

| What | Result |
|---|---|
| `cargo build --release`, and for `wasm32-unknown-unknown` | built; the core is unchanged |
| TypeScript: `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | clean; built; 762 passed, the new layout test among them |
| Python: `pytest` | 717 passed, 7 skipped (PySide6 is not installed), `test_a_listing_the_card_refuses_raises_with_its_result_and_the_firmwares_status` among them |
| C#: `dotnet test` | the binding's 547 passed, `AListingTheCardRefusesThrowsWithItsResultAndTheFirmwaresStatus` among them; Capture's 55 and its headless window's 7 |
| Dart | not run: no Dart here. CI runs its new test, "a listing the card refuses fails with its result and the firmware's status" |

**Not run:** `cargo test` and clippy (no Rust changed); Java, Swift and Android (no list-all of
their own, and nothing of theirs changed); the example page's browser check (CI runs it).

No hardware: nothing here reads a device.
