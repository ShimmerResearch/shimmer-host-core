# LSL at C ABI 51, merged with `main` at C ABI 50 (DEV-1685)

When: 2026-12-23. Commit: the branch `DEV-1685_lsl_core_rules` rebased on `main` at `4a54e4dc` (DEV-1753's Python package merged); earlier rounds ran on `259db671`; the LSL calls
take C ABI 51 because `main` had moved from C ABI 45 to 50. Machine: a Windows 11 laptop, Windows 11 Pro
10.0.26200, and its WSL2 Ubuntu 24.04 for Linux. No hardware was reachable (below).

Toolchains: Rust 1.99.0 (pinned), CMake from Visual Studio 18 for liblsl v1.17.7, JDK 21 with Gradle 9.9, .NET 8,
Python 3.11 (pytest from a separate environment), Dart 3.14 (3.13.7 in WSL), Node, libclang 18 in WSL.

## Results

| What | Command | Result |
|---|---|---|
| Core | `cargo test --release --workspace --features lsl-outlet --no-fail-fast` | 2,440 passed, 0 failed |
| Core lints | `cargo clippy --release --all-targets --features lsl-outlet -- -D warnings` | clean |
| Core, Linux (WSL2) | the same two commands | 2,440 passed, 0 failed; clippy clean |
| Python | `python -m pytest tests` in `bindings/python` | 845 passed, 8 skipped, with pyserial and the speaker script's packages (bleak, numpy, scipy) on the path. Without it one test fails, `test_a_serial_port_that_opens_after_its_link_was_closed_is_closed`, which needs pyserial and which that environment does not have |
| Java | `./gradlew test --offline` | 599 tests, 0 failures, 0 errors |
| C# | `dotnet test` on the binding's tests | 582 passed, 0 failed |
| Dart | `dart test`; `dart analyze --fatal-infos` | 584 passed; no issues |
| TypeScript | `npm run typecheck`; `npm test` against the WebAssembly build | no errors; 778 of 778 passed |
| WebAssembly traces | `node conformance/run_traces.mjs` | 413 of 413 traces, 16 of 16 staged, 9 of 9 Verisense vector files, replayed identically at C ABI 51 |
| Dart `native.dart` | `dart run tool/ffigen.dart` on Linux (libclang 18, Dart 3.13.7), diffed against the committed file | no difference, line endings aside. CI does this on macOS (Xcode's libclang), which was not run |
| Docs | `python tools/check_docs.py` | 0 errors; no warning in a page this branch wrote |

## What the merge changed

`main` had added C ABIs 46 to 50 since the branch was made (the last two: a docked unit's calibrations given by
the host, DEV-1801, C ABI 49; the clock-drift monitor, DEV-1833, C ABI 50). So the LSL calls moved from 45 to 51 in
the header, the library and every binding's pin. `main`'s own per-ABI tests that assert the library's version (Dart,
Python, Java, C#, Swift, TypeScript) now expect 51. Swift, and TypeScript's React Native tests, were edited and not
run (no Mac, and the React Native tests need a device build).

## Review before this record

Two independent review passes read the change in two slices (the core and the C ABI; the bindings and the pages)
and ran focused tests and probes. No blocker. What they found, and what was done:

- A stamp whose two times are finite but whose difference overflows a float put the clock out of reach until it was
  reset. `StreamClock::stamp` now returns NaN for it and learns nothing (`times_whose_difference_overflows_are_not_learned_from`).
- A `name` or `stream_type` that is not UTF-8 was taken for "not given". `describe` now refuses it (a case in `tests/ffi/abi.rs`).
- The outlet's build script watched only liblsl's `CMakeLists.txt`, so a changed submodule did not rebuild liblsl. It
  now watches `CMakeLists.txt`, `cmake`, `src` and `include`.
- The speaker-test script imported two names from the wrong module and could not start; fixed, and its three other
  modes are in its usage text.
- Stale text: "C ABI 40" in the LSL types' comments, a line in `conformance/README.md` that said no binding replays the
  library traces, and the evidence line in `docs/LSL.md` that read as if every binding had run on a device.
- A third review (by another model) found the stream example's sample callback, on the session's thread, and its
  progress line, on the main thread, calling the same clock and outlet handles at once, and closing the outlet
  while the session could still deliver. The handles take one thread at a time. The example's sample handling is
  now `examples/lsl_publisher.py`: one lock around every use of the clock, the outlet and what they share, and the
  stream is stopped before the outlet is detached, on any way out. `tests/test_lsl_publisher.py` drives it from
  three threads with handles that fail when two calls overlap; with the lock taken out it fails. The example
  itself was not run on a unit again (none was reachable).
- A fourth round (Codex, a standard and an adversarial review of the whole branch) found five things, all fixed:
  - The stream example held samples across a device clock restart and released both groups at the new offset,
    which could stamp the earlier ones far in the future. Held samples now go out at their own epoch's offset
    when the clock restarts.
  - A push that failed while the held samples were released left them queued, so they were pushed again, and
    `finish` did not detach the outlet. Samples now leave the queue as they are pushed, a failure is counted
    in `dropped`, and `finish` always detaches. The queue holds at most 10,000 samples.
  - Python's wrappers could be copied (`copy.copy`), leaving two owners of one native handle. They now refuse
    `copy`, `deepcopy` and `pickle`.
  - Java's `LslOutlet`, `StreamClock` and `StreamDescription` could be closed under a call on another thread.
    Their methods and `close` now take one monitor. The Python and C# wrappers take a lock per object too
    (C#'s `SafeHandle` already kept the handle alive through a call, but two calls could overlap).
  - `StreamClock::stamp` accepted two finite times whose delay rounding eats (1e20 and -1) and could return a
    stamp after the arrival. It now returns NaN unless the delay gives the arrival back from the device time
    (`times_whose_difference_overflows_are_not_learned_from`). Two cases a first draft of that test refused,
    (-1, 1e20) and (5, -1e17), do give the arrival back, so they are still stamped.
  New tests: `test_lsl_publisher.py` (restart during warm-up, repeated restarts, a push that fails during a
  release and while streaming, the cap, three threads); `test_lsl.py` (Python's copy refusal, and a close during
  calls on other threads: with a stand-in library that counts overlapping native calls, none overlap); and a
  close during calls on other threads in `LslTest` and `LslTests`. Each Python and publisher rule was checked by
  taking it out: without the publisher's lock, restart flush, queue removal or `finally` its tests fail, and
  without the wrappers' locks the Python process crashes with a use after free. The Java and C# race tests are
  stress tests and are weaker: Java's passes with its `synchronized` taken out, so it shows only that the
  wrappers survive the pattern, not that the monitor is what makes it safe. C#'s was not checked that way.
- A fifth round (Codex again, on the C ABI 51 branch) checked those fixes and found three more, all fixed:
  - The stream example described the stream from the main thread with `session._p`, while the session's loop was
    handling the link. The protocol is not thread-safe. `Session.describe_stream` now does it on the loop, and the
    example uses it (`test_a_session_describes_its_lsl_stream_on_its_own_loop`).
  - liblsl reads a timestamp of -1 (`LSL_DEDUCED_TIMESTAMP`) as "deduced from the last sample" and replaces it
    (`data_receiver.cpp`), so the outlet accepted a -1 and recorded another time. The C ABI, the outlet crate
    (`a_timestamp_liblsl_would_replace_is_refused`, against a real liblsl) and the three bindings now refuse it.
  - `StreamClockParams::check` accepted a fit span equal to the window, which can never fit: the window drops what
    is older than it before a fit looks, so a clock measured 0 ppm for ever on an 80 ppm device (shown before the
    change). A window had to hold the fit span and one block more (round six makes it two) (`a_window_that_cannot_hold_the_span_before_a_fit_is_refused`).
- A sixth round (Codex, standard and adversarial, on the pushed branch) found six more:
  - One block more was not enough: a block closes on the first sample after its end, so at 51.2 Hz (640 ticks of
    32768 Hz) a window of the span and one block never fitted (modelled before the change: 51.2 Hz fails with one
    block of margin and fits with two, and 1, 2, 10, 128 and 512 Hz fit with one). The rule is now the span and
    two blocks, and the test runs the minimum accepted window at 640, 32768, 256 and 64 ticks a sample.
  - A NUL in a stream's name or type was cut by the C string before the core saw it, so two names that differed
    only after it became one stream. Python, Java and C# now refuse it in `describe` (tests in each).
  - The outlet crate accepted any finite rate; liblsl turns the rate times its 360 s buffer into a 32-bit integer.
    A rate above 100 kHz (`MAX_RATE_HZ`), or more channels than a C int, is now `Error::Invalid`
    (`a_rate_that_is_not_a_finite_number_from_0_is_refused`, with 6 MHz among the rates).
  - The speaker calibration script said "configuration written back" after three failed writes, and one unit's
    failure stopped the others being restored. It now fails loudly, and `close_all` gives every unit its turn
    (`tests/test_sync_speaker_unit.py`, 10 tests; the old behaviour fails the first, shown by mutation). A seventh
    Codex pass found that a reconnect that failed to find the unit left no session, so `close` returned without
    writing anything back: it now makes one more link first, and reports the unit as not restored if it cannot.
    An eighth pass found two more in the same script, both fixed: `reopen` kept a closed session when the stop
    failed (it now detaches first), and a failed restoration threw the finished recording away (the recording is
    now saved, then the command prints the failure and exits 1).
    A ninth pass found two more: the BLE finder calls `sys.exit` when it finds nothing, which skipped every later
    unit's cleanup (now an exception), and a reconnect by name prefix could find another unit and write the first
    one's configuration to it (the first link's MAC is now pinned, and a different unit is refused untouched).
    A tenth pass found that two units given the same name silently lost one's samples (now refused before any
    device is opened), and a security review that the MAC check failed open when the first link had no MAC (now a
    later link to a unit that cannot be told apart is refused, and nothing is kept or written to it).
    The file is skipped where `bleak`, `numpy` or `scipy` is missing.
  - `lsl-outlet/build.rs` left `FETCHCONTENT_SOURCE_DIR_PUGIXML` in CMake's cache after `PUGIXML_SRC` was
    unset; it now clears it. Not tested: it needs a second CMake configure.
  - C#'s `LslOutlet` constructor took no lock on the description, which Python and Java do, so two threads
    opening from one description overlapped native calls on one handle (a later pass). `StreamDescription` now
    has a gate that opening and `Dispose` take; `OpeningAnOutletWaitsForAnotherCallOnTheSameDescription` holds the
    gate and checks that the open waits, and fails with the lock taken out.
  - Python's `close` of a description, clock and outlet cleared its handle only after the native free returned, so a
    Ctrl+C landing as it returned left a freed handle for the next close or the finalizer to free again; the handle
    is now detached first (`test_a_close_interrupted_after_the_native_free_never_frees_twice`, three classes).
  - Python's `describe_stream` took the protocol's handle before encoding `name`, so a `str` subclass whose
    `encode` closed the protocol could pass a freed pointer; it now encodes with `str.encode` first
    (`test_describing_encodes_its_arguments_before_it_takes_the_protocols_handle`).
  - The Rust `Outlet` was `Sync`, so safe code could share it and push from two threads, but liblsl's push takes a
    sample from the outlet's factory before it takes the send buffer's lock, and that factory is for one thread
    (`sample.h`, read in the pinned source). The `Sync` impl is removed (`an_outlet_is_send_but_not_sync` stops
    compiling if it returns); a host that shares an outlet serializes, as the three wrappers do.
  - Python converted a caller's numbers to float while holding its non-reentrant lock, so an object whose `__float__`
    closed the clock or outlet deadlocked; `stamp`, `clock_offset_ms` and `push` convert before the lock
    (two tests with a bounded wait).
  - Two-blocks margin was still not enough for a sparse device: at 15,600 ticks of 32,768 Hz a sample (three to a
    1 s block) a 32 s window with a 30 s span passes the check and measures 0 ppm for ever (shown, and modelled:
    the window needed is the span, two blocks and two sample intervals; 33 s fits, 32.5 s does not). The check cannot
    see the cadence and the stamps must stay bit for bit with the reference, so the rule is documented
    (`docs/LSL.md`, the core's doc comment) and `a_window_must_also_cover_two_sample_intervals_of_a_sparse_device`
    holds both sides of it. The defaults leave 30 s over.
  - The documented conversion to liblsl's clock, `local_clock - (arrival - stamp)`, delays a sample by however long it
    waited to be pushed, and the Python module example used `StreamDescription.of`, which does not exist. The
    guidance is now: read `local_clock` as the sample arrives, give that as the arrival time to `stamp`, and push
    the stamp as it is (docs, the C ABI's doc comment, the Python module docstring). The publisher already did.
  - The Rust `describe` took `000000000000` and `FFFFFFFFFFFF` as a MAC (only the C ABI's `mac_address()` filtered
    them), so a direct Rust caller got two blank-MAC devices with one `source_id`; it now treats a MAC of only zeros
    or only ones, with or without separators, as none (`a_blank_mac_is_no_mac_for_a_named_device`, and the no-stream
    cases).
  - The clock's docs in Python, Java, C# and the core called the `Timestamp` channel seconds; it is milliseconds, so
    a host passing it straight in runs the device clock 1,000 times fast. They now say to divide by 1000, and so does
    the Python module example and `docs/LSL.md`. `rustfmt` was not run over the files: `main` is not rustfmt-clean.
  - The warm-up release was documented as never later than arrival, but after a gap longer than the window (or with a
    long warm-up) the offset can have risen since a held sample arrived (shown by Codex's worked case: samples at
    device 0 s arriving 100 s, then 61 s arriving 161.05 s). The contract is now the lesser of device time plus offset
    and the arrival, in the core, the three wrappers and `docs/LSL.md`, and the publisher example holds each sample's
    arrival and clamps (`test_a_held_sample_is_never_released_after_it_arrived`). The module example in `lsl.py`
    was also corrected to push only the stream's channels.
  - `lsl-outlet/build.rs` configured one CMake directory whatever `LIBLSL_SRC` said, and CMake refuses a second source
    tree in a cache; the directory is now named for a hash of the source path. Run: the submodule, a copy through
    `LIBLSL_SRC`, then the submodule again, without cleaning, all built. The old behaviour was not reproduced.
  - The C ABI header and doc comment still gave the warm-up release as device time plus offset, without the arrival
    clamp; both now say the lesser of that and the arrival.
  - liblsl puts a stream's name, type and `source_id` in single quotes, unescaped, in both its recovery query and
    `resolve_byprop` (read in the pinned source at both), so a name with an apostrophe could not be found by that
    property. `describe` now refuses a name or type with one (core, Python, Java, C#, with tests); not run against
    an inlet.
  - The speaker script did not check that the library's LSL clock was there (a build without the outlet gives NaN)
    and `verify` took a unit missing from the offsets file as 0 ms. It now exits before touching a unit in both
    cases (`test_sync_speaker_unit.py`, 18 tests). `analyse` reads the offsets file once; `reconnect` refuses a unit with no readable MAC before writing to it, and a duration too short for every unit's drop (120 s apart, 90 s after the last). `--offsets` is now refused outside `verify` and `analyse` (the other tables use the stamps as they came, so a report would mix corrected and uncorrected numbers), and `analyse` checks the file against the recording's units as `verify` does. Dart (584, analyze clean) and TypeScript (778 of 778) were re-run after the rebase onto #294; the first TypeScript run failed one test on a stale WebAssembly build, and passed after `cargo build --release --target wasm32-unknown-unknown`. Both session constructors in it now pass `auto_clock=False`: the handshake set a unit's real-time clock before the MAC check, so a name prefix that found another unit changed its clock before the script refused it. `verify` also refuses an offset outside the clock's 0 to 10000 ms before a
    unit is touched, and uses the file as it read it in `main` rather than reading it again after the recording.
  - liblsl's `ForceDefaultTimestamps` setting (in its config file, read in the pinned source) makes it replace every
    timestamp with the push time and still report success; the outlet cannot read it back. Documented in
    `docs/LSL.md`, not detected, not run.
  - A line break in a name or type would end liblsl's one-line recovery query early (read at `udp_server.cpp`'s
    `getline`), so `describe` refuses it with the apostrophe in the core, Python, Java and C#, with tests. Not run
    against an inlet.
  - The speaker script saved the speaker's own start times as `mic.json` without saying so; it now saves the
    reference and the report names it (a recording without one reads "not recorded").
  - A name or type of only spaces was accepted, and liblsl's discovery drops whitespace-only text (read in the pinned
    source), so recorders could not use the stream; `describe` now takes one as not given, as an empty one is. The
    outlet crate's `Outlet::open` takes a `Description` directly, so it now refuses an apostrophe or a line break in
    the name, type or source id itself (`a_name_type_or_source_id_that_breaks_liblsls_query_is_refused`), and a blank name or a type or source id of only whitespace (`a_blank_name_or_a_type_or_source_id_of_only_whitespace_is_refused`). Neither
    was run against an inlet.
  - `Outlet::open` also takes the acquisition keys of a direct `Description` as XML element names, which liblsl
    appends unchecked, so a key with a space or a delimiter is refused
    (`an_acquisition_key_that_is_not_an_xml_element_name_is_refused`); the core's own keys are fixed and valid.
  - Every string the outlet hands liblsl is now checked for what XML 1.0 cannot hold (control characters other than
    tab, line feed and carriage return, U+FFFE, U+FFFF), in names, channel labels and units, and acquisition keys and
    values (`a_string_xml_cannot_hold_is_refused_wherever_it_is`); `Description` is `Copy`. Not checked with a strict
    XML parser.
  - The Rust `describe` took any text with a hex digit in it as a MAC (`N/A` left an `A`, shared by every such
    device); it now needs twelve contiguous hex digits, or six pairs joined by one `:` or `-`, else the host's name stands in (`SN-123456789012` and `N/A` are no MAC). Python's
    `LslOutlet.push` copies its values once, so a sequence that shrinks while read cannot be padded with zeros
    (`test_a_sequence_that_shrinks_while_it_is_read_publishes_nothing_made_up`).
  - The restart rule was documented from "the last" device time but the core measures it from the highest stamped
    since the reset, so small steps back add up (100, 99.4, 98.8 s restart at the third). The header, the core, Java,
    C#, Python and `docs/LSL.md` now say so, and that a host holding warm-up samples releases or drops them before a
    restart's (`small_steps_back_add_up_to_a_restart`).
  - `LslStream.cs` used `string.Contains(char)`, which netstandard2.0 lacks, in its NUL checks: the C# tests run on
    net8.0 only and did not show it. It builds for both targets now (`dotnet build src/ShimmerResearch.HostCore`).
  - liblsl's first-use initialization is an unguarded flag, so `Outlet::open` now creates under one process-wide lock
    (not shown with a thread sanitizer). Closing an outlet with inlets connected can, in the pinned source, leave a
    transfer thread waiting; that is liblsl's, documented in `docs/LSL.md`, not reproduced or patched.
  - A `/code-review` pass (with Codex) found four small things in the examples and docs, now fixed: `lsl_stream.py
    --check` exited 0 when the inlet received nothing; a failed reconnect in the speaker script lost the whole
    recording (it now stops, saves and exits 1); a unit that sent no samples crashed the analysis (it is an empty
    table); and `conformance/README.md` named `tests/abi.rs` for `tests/ffi/abi.rs`. It also noted that CI never builds
    `--features lsl-outlet` and the describe call has no conformance trace; both are left for decisions.
  - The clock offset (`set_latency`) was not in the conformance trace. The trace has a `latency` op now (an offset
    of 250 ms kept through a reset, then taken off: 1,619 stamps), replayed by the C ABI test, Python, Java and C#.
- A merge pin that was missed: main's per-ABI tests (Java `Abi49Test` and `Abi50Test`, C# `Abi47Tests`,
  `Abi49Tests` and `Abi50Tests`, Python `test_abi_49.py` and `test_clock_drift.py`, TypeScript's `clockDrift`
  tests) merged without a conflict and still asserted 50. Each run found them; the next run was clean.
- The rebase onto `4a54e4dc` conflicted in Python's `__init__.py` only (both sides added an export; both kept). The
  first Python run after it failed one of main's traces, `sd_a_file_logged_with_sd_sync_is_refused`, because the
  library on disk was built before the rebase; after rebuilding, core 2,431, Python 823, Java 599 and C# 581 passed.
- Recovery after an early packet is at the slew, 1 ms a second: that is the clock's rule, and `docs/LSL.md` now says so.

Left as they are: a stamp can step back a few milliseconds at a drift fit when the link's delay falls fast (reproduced with a scratch test at 512 Hz: 5.37 ms at the first fit; documented in `docs/LSL.md`; making stamps monotonic changes the clock rule and every binding's trace, so it is JC's decision); a stream reopened after a configuration change with the same name and channel count is taken by a connected inlet for the old one (read in the pinned source, liblsl's rule, in `docs/LSL.md`; not run against an inlet); liblsl 1.17.7 starts two threads in its outlet constructor and ends the process if the second cannot start (a Codex pass read the source; not tried, and not patched in the pinned library; `docs/LSL.md` says so); the wrappers' warm-up text said the release was never late and now says it holds for the default warm-up only; a host that keeps a description across a
configuration write is told to describe again but nothing enforces it; Java's handles have no finalizer, as the
class says "Close it when done"; the three bindings raise their own language's exception for the same refusal.

## Not run

- A device. No unit was reachable (Shimmer3R 5A9A was not found over BLE), so the outlet has not been run on a unit
  at C ABI 51. The last run on a unit was at C ABI 45 (`2026-12-17-windows11-laptop-lsl-linux-android-unit.md`).
- An Android phone at C ABI 51 (not connected), and Android with the `lsl-outlet` feature.
- The Mac: Swift, the iOS Simulator, and ffigen against Xcode's libclang (Linux's gave the same file).
- TypeScript's React Native tests.
- The full CI matrix (`gh workflow run CI`): a draft PR runs none of it.
