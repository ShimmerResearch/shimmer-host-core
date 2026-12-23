# shimmer-host-core

The `shimmer-host-core` library: one implementation of the Shimmer device protocols and device
models, written in Rust. It covers Shimmer3 and Shimmer3R (LogAndStream), Verisense and
NeuroLynQ. It sits behind one C ABI and has a binding for each language. It is meant
to replace the hand-written host APIs over time. Until an API has moved onto it, that API is still
its own implementation.

**Start with the README, then `docs/README.md`.** The README says what the library covers, in
which languages. `docs/` has the architecture, a page per device family with the status of every
feature, the firmware releases supported, and the build commands for each binding. These files go
deeper, and this one does not repeat them:

- `conformance/README.md`: the trace format, and which test replays the traces in each binding.
- `tests/data/README.md`: where every reference file came from, and the driver commit behind it.
- `bindings/HOST.md` and `bindings/CAPTURE.md`, and each binding's own README.
- `hil/README.md`, and `docs/RELEASING.md` for how a binding is tested and released.

## The Java driver is the reference, to the last bit

The core's tests require it to reproduce the Java driver's results
([Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API)) exactly.

- **`tests/data/` is that reference.** Every file there was recorded from a real unit or produced
  by the driver, and `tests/data/README.md` says which, against which driver commit.
  - Never edit a `java_*` file by hand, and never change one so that a test passes.
  - A failing comparison means the core is wrong, unless the driver itself has changed.
- **A deliberate change in the Java driver makes the reference stale.** This covers decoding,
  calibration, timestamps and configuration bytes, and the change has to be carried here:
  - Rerun the matching exporter in `tools/java-reference/` against the new driver commit.
    `tests/data/README.md` says how to build and run each one.
  - Commit the new output, and update the commit recorded for that file in `tests/data/README.md`.
  - Change the core to match.

  Until then the library keeps the old rule, and nothing reports it.
- **Where the driver has no such feature, or is wrong, the firmware is the reference.** For
  Shimmer3 and Shimmer3R that is `log-and-stream-common`'s `docs/` and source; for Verisense it is
  `verisense-firmware`; for the NeuroLynQ Span and its nodes it is `shimmerGQ-firmware`'s
  `SR9_SPAN` and `SR56_GQ_802154`, and their nRF52840 ports in `verisense-firmware`. Say so in
  the doc comment, and keep the test asserting the departure next to the Java value, as the
  Verisense tests do.
- **State the rule itself, and cite the firmware or the Java driver where they agree.** Never cite
  another host API's port as the reference: the library is meant to replace those ports.

## Conformance traces: every binding replays them exactly

The core's Rust tests write `conformance/traces/` and the Verisense vectors. Every binding replays
them through its own API and must reproduce every line, on every OS.

`conformance/staged-traces/` holds traces of calls the C ABI carries that not every binding has
yet (a NeuroLynQ node's, C ABI 42, in `node/`). `tests/ffi/abi.rs`, `conformance/run_traces.mjs` and
each binding that has those calls replay them; a trace moves to `traces/` once every binding does,
as the NeuroLynQ Span's (C ABI 41) did.

- **Regenerate traces only when the core's behaviour changes on purpose.** Run
  `SHIMMER_UPDATE_TRACES=1 cargo test --release`, then read the diff line by line. Every changed
  line is a change every host will see. Regenerating to make a failure go away hides the bug in
  every language at once.
- **A new call or protocol behaviour needs a trace,** and each binding's replay needs to know its
  `op`. `conformance/README.md` lists the ops and the replay test in each binding.

## The C ABI

`include/shimmer_host_core.h` is the interface every binding loads.

- **The header carries the version.** `SHIMMER_HOST_CORE_ABI_VERSION` is bumped by each phase,
  which only adds calls.
- **Each binding refuses a library with a version other than its own.** The check lives in Java's
  `NativeLibrary.java`, Python's `_native.py`, TypeScript's `src/core.ts` and C#'s `Library.cs`.
- **Dart's `lib/src/native.dart` is generated from the header** by `bindings/dart/tool/ffigen.dart`,
  and CI fails if the two differ.

So a header change touches every binding. Do them in the same PR, or say which are left.
`docs/ARCHITECTURE.md` gives the ABI's rules: no callbacks, no shared structs, no panic across it,
`uint32_t` lengths.

## Toolchain and dependencies

- **Rust is pinned in `rust-toolchain.toml`** to the same toolchain as the Java driver's BLE
  library, `shimmerble`. rustup installs it on first use. Don't bump it on its own.
- **The core has no dependencies, I/O, threads or clock.** That is what lets one source build for
  WebAssembly, Android, iOS and the desktop. Keep it that way. The host supplies the transport and
  both clocks, and writes the files. The one exception is opt-in: `--features lsl-outlet` links
  liblsl through the separate `lsl-outlet` crate, and a build without it is unchanged
  ([docs/LSL.md](docs/LSL.md#the-outlet)).
- **On Windows, `.cargo/config.toml` links the C runtime statically,** so the library needs no
  Visual C++ redistributable. If linking fails with LNK1104, build from a Visual Studio developer
  environment.

## Build and test

`cargo test --release` covers the core, the traces and the C ABI, and is the check most changes
need. `cargo test --profile test-release` runs the same tests, built without the release build's
LTO: about a sixth of the compiling, the same results. CI uses it. Each binding has its own
toolchain: a JDK and Gradle, Node, the Android SDK with the NDK and cargo-ndk, Xcode, .NET, or Dart
and Flutter. `docs/BUILDING.md` has their commands.

The core's integration tests build as one binary per family, `tests/<family>/main.rs`, with a module
per file. A new test file goes in the folder of the family whose code it tests, and into that
folder's `main.rs`. Tests of the library as a whole, and of `common`, are in `tests/library/`,
because `tests/common/` holds the helpers the tests share. `--test <family>` runs one family's
tests, and `--test <family> <file>::` one file's.

CI (`.github/workflows/ci.yml`) runs a PR when it is opened, pushed to or marked ready for review,
never as a draft. It runs only what the change reaches, on Linux and Windows: a change to the core
or the traces reaches every binding, a change to one binding reaches that binding. The change is
what has changed since the PR's last run that passed, since what that run tested still stands; on
the PR's first run, after a rebase, or past 300 files, it is the PR's own files. So a push of
Markdown or run records alone runs nothing past deciding that, and main moving on does not run a PR
again until main is merged into it. macOS runs on a PR only when the change reaches Swift or the C
header (Dart's generated bindings). A newer push cancels the PR's run still going, and a PR of
Markdown or run records alone runs nothing. The whole matrix, every OS, runs on main on weekday
nights (22:00 UTC) when main has moved since the last one passed, on a PR that changes the workflow,
and by hand: `gh workflow run CI --ref <branch>`, which also checks a draft. Swift and the iOS
builds run only on macOS, and Android only on an emulator, so most changes to them are checked only
there. It was off from 2026-11-03 to 2026-12-14 for its cost. Run locally what it does not cover (an
app on a Mac or a phone, the iOS Simulator, a unit), and say in the PR which you ran.

## Recording what was tested

`bindings/TESTED.md` is the record, across sessions and machines, of what has run where: a matrix of
each binding and app by platform and link, and a file per run in `bindings/test-runs/`. When you run
a binding's tests, an app, or anything against units, add a run file (when, the commit, the machine
and OS, the toolchains, the units and their firmware, the commands, the results with counts, and
what was not run and why), and update the matrix's cells in the same change. Record only what ran,
and keep failures as they were.

The repository is public, so a run names the machine by its model and OS, never by its name or a
home-folder path, and holds no person's name or email, no customer, and no signing team or
certificate.

## Hardware (HIL)

`hil/` runs the Python binding against real Shimmer3 and Shimmer3R units.

- **Without a rig file it touches no hardware.** `python -m pytest hil` then runs only the checks
  that need no unit, as CI does.
- **With a rig file it drives the units.** The rig file is `hil/rig.toml` (git-ignored, copied from
  `rig.example.toml`), or wherever `HIL_RIG` points. The suite connects to the units, changes
  their configuration and streams. Don't run it against units unless asked.
- **Run one suite per unit at a time.** Another host on the same unit, such as another HIL,
  looks like a hung unit.
- **The opt-in soak (`-m soak`) can leave a unit needing a power cycle.**

`hil/README.md` covers the rest, including the browser and Swift runners.

## Changes owed elsewhere

The Java driver and the other Shimmer host APIs each implement the same wire format by hand, and
are still in use. A protocol, parsing, calibration or timestamp fix made here usually
applies to them too. Check them, and say in the PR which need it, "none" included.

## Keep the docs in step

The pages in `docs/`, `conformance/README.md`, `tests/data/README.md` and the binding READMEs are
believed over the code. Change behaviour, and update the doc that describes it in the same PR. A
feature's status goes in its device family's page in `docs/` (`docs/README.md` lists them), not in
the README, which stays a summary.

### How the pages are written

The pages are read by people using the library from every language, not by the reviewer of one
PR. They began as one README that each change added a clause to, until it could no longer be read.
These rules keep that from happening again.

- **Rewrite the section; don't splice into it.** Fold a change into the section it belongs to,
  then re-read that section whole. If the change made it harder to read, rewrite the section.
  Never add a section for a change ("What C ABI 40 adds").
- **Say what the library does**, not what changed. What changed goes in the PR description.
- **Open each section with what the feature is and why a host cares**, then how to use it, then
  the edge cases and refusals.
- **Short sentences, one idea each.** Use a list or a table for version-by-version rules, refusals
  and events, not a chain of semicolons and brackets.
- **Headings name the subject** ("The checksum mode"), and one subject has one heading.
- **The evidence goes in one closing line per section**, in italics: the C ABI version, the ticket,
  the tests and traces, and whether it has run on a device. For example:
  ``*Added in C ABI 28 (DEV-1134), in every binding. Tests: `tests/logandstream/crc_mode.rs`. Not yet run on a device.*``
- **Keep every name** (functions, commands, states, files, firmware versions), and explain a term
  the first time a page uses it.

Run `python tools/check_docs.py` before pushing a change to any Markdown file. It fails on a
broken link or heading anchor, and warns on a sentence over 40 words, a heading that names a
change, and change-log phrasing. Leave no new warning behind.

Branches and PR titles start with the Jira key: `DEV-1134` is the umbrella ticket, `DEV-1381`
covers Verisense, and `DEV-1726` the NeuroLynQ Span and its nodes. PRs are squash-merged.
