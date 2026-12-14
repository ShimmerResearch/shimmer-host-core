# The NeuroLynQ review's fixes: a format ends READY, a listing is checked, a send to one node waits for a refusal, and the plan's limits

- **When:** 2026-12-14
- **Commit:** this change, on `c8bda66c` (the review's must-fix items), which is on the merge of `main` at `338478b1`;
  C ABI 42
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, with no Visual Studio, no Windows SDK and no Swift
  toolchain
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target, with rustfmt from Rust 1.99.0's
  MSVC host; Node 24.16.0, TypeScript 7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle); .NET SDK 10.0.405; Dart 3.13.7

What changed. Each change has a test that failed on the code before it, named here:

- **A format ends NOT_STORED unless the store is READY once it is over** (the storage spec's §5.6). Before, a store
  left UNFORMATTED, NAND_ERROR or STOCK_DATA ended COMPLETE (`a_format_that_does_not_end_ready_is_not_stored`).
- **A format's INFO poll that the node misses is made again**, 250 ms on, until the format's 120 s are up. Before,
  one miss ended the format UNANSWERED (`a_format_poll_the_node_misses_is_made_again`;
  `a_format_whose_polls_all_go_unanswered_fails_at_its_deadline` holds the deadline).
- **A listing is checked before any file is read.** FILES entries must be numbered from the page's first file on,
  no more than its total, and a closed session's files as many, and as many bytes, as SESSION gave. Before, a FILES
  total of 0 gave a COMPLETE download of nothing
  (`a_listing_that_disagrees_with_itself_or_its_session_fails_the_download`, four cases).
- **A send to one node ends 100 ms after it is written (`SEND_REFUSAL_MS`), or sooner with the Span's refusal.**
  The Span answers SEND_RAW_CMD only to refuse it, so before, a BAD_CRC failed whichever request came next
  (`a_refused_send_fails_the_send_and_not_the_request_after_it`,
  `a_send_not_refused_ends_complete_at_the_end_of_its_window`). `span_node_commands.trace` now holds a refused send.
- **The backup plan refuses** two files that would be written to one path, compared without case; an import stamp
  that is not one folder's name; and a folder name of more than 24 bytes
  (`a_plan_refuses_two_files_with_one_path`,
  `a_plan_refuses_a_stamp_that_is_not_one_folder_and_a_name_too_long`).
- **A pairing plan's sweep runs to the highest reply slot in use**, not the count of addresses
  (`a_sweep_runs_to_the_highest_address_in_use_not_the_count_of_them`).
- **A percentile outside 0 to 100, or NaN, gives NaN** rather than a panic (a trap in WebAssembly);
  `spectrum_survey_new` returns NULL for one, and the TypeScript `SpectrumAccumulator` throws a RangeError
  (`a_percentile_outside_0_to_100_gives_nan`, `a_survey_of_a_percentile_outside_0_to_100_is_not_made`; the
  TypeScript test is new with the check).
- **The minor items:** `sweep_ms` waits for all 255 slots for an address past 255, where it waited 0 ms
  (`a_sweep_to_an_address_past_255_waits_for_every_slot`); `check_gq_file` names the first ten bad records and counts
  the rest (`a_file_of_bad_records_names_the_first_ten_and_counts_the_rest`); `neurolynq_channel_assigned` returns -1
  for a Span past the sixteen channels, where `u32::MAX` aborted on a 378 GB allocation, and `trial_plan_pair` and
  `trial_plan_plan` refuse more than 65,535 nodes or Spans (`a_span_past_the_sixteen_channels_is_assigned_none`,
  `a_plan_of_more_than_65535_nodes_or_spans_is_refused`). A Span past the rated channels still gets an unrated one,
  as the Java application's does, now documented and tested (`past_the_rated_channels_a_span_gets_an_unrated_one`).
- **Docs:** the header, `docs/NEUROLYNQ.md`, `bindings/HOST.md`, and the Span's `send` text in the C#, Java, Python and
  TypeScript bindings. The header changes only comments, so no binding's generated code changed.

The run is also the first full run of what lies below this change: the review's must-fix items (`c8bda66c`), the
merge of `main`, and the renumbering to C ABI 41 (the Span) and 42 (the rest) once `main` had taken 40. None has a
run of its own.

## Tests

| Run | Result |
|---|---|
| Each test named above, on the code before its fix | failed (the percentile one with a panic; the channel one aborting the test binary) |
| `cargo clippy --profile test-release --all-targets -- -D warnings` | clean, after three findings in the new tests were fixed: a tuple type named, an `assert!` for an `assert_eq!` against `true`, a slice `fill` for an index loop |
| `rustfmt --edition 2021 --check` on the 16 Rust files changed | clean; the five test files were formatted, and their versions before the change were already clean |
| `cargo test --profile test-release --all-targets --no-fail-fast` | 2,288 passed in 128 binaries, 0 failed. After the five test files were formatted, their targets again: 179 passed |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 409 of 409 traces, 16 of 16 staged traces, 9 of 9 Verisense vector files (ABI 42) |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 741 of 741 |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 71 of 71 |
| Java, `gradlew --no-daemon cleanTest cleanCaptureTest test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 554 passed; checkJar passed (the jar's library loads, at ABI 42); Capture's tests 101 passed |
| Python 3.10.11, `python -m pytest -q` | 702 passed, 7 skipped (the Capture window tests, which need PySide6) |
| The same, later, at `126dfcf0`, with PySide6 6.12.1 and pyqtgraph 0.14.0 installed (the binding's `capture` extra) and `QT_QPA_PLATFORM=offscreen` | 709 passed, the 7 window tests among them. `126dfcf0` changes nothing the Python binding reaches: it merges `main`'s `hil/` changes and fixes the Swift Capture example |
| `examples/capture --self-test`, the same | the window's controls drove the recorded sensor |
| C#, `dotnet test` | library 532, Capture 55, Capture UI 7: all passed |
| Dart 3.13.7, `dart test` against a GNU build of the core (the build hook and `rust-toolchain.toml` pointed at the GNU host for the run, then restored) | 547 of 547 |
| Dart, `dart analyze --fatal-infos` | no issues |

`lib/src/native.dart` is unchanged: ffigen writes no comments into it, and no declaration changed.

## On a unit

None. The fixes are to how the library reads what a node or a Span sends, and each is tested on the frames the
firmware sends (`gq_dock_storage.c`, `nlq_store.c`, the Spans' `span_protocol.c` and `main.c`).

## Not run

- Swift: there is no Swift toolchain here. CI's macOS job ran it instead. Its first run, at `ad1b1bb3` (this change with
  `main`'s `hil/` changes merged), built the binding and passed its tests, but the Swift Capture example did not
  compile: its event switch did not name the Span's seven events. `126dfcf0` names them, and there CI's Swift job
  passed: the binding's 93 tests (409 of 409 traces), its iOS and iOS Simulator builds, the CoreBluetooth HIL runner's
  build, and Shimmer Capture's 31 tests, iOS build and Xcode project.
- The Android AAR on a device or emulator, and React Native on a device.
- A node or a Span over a link, in any binding.
