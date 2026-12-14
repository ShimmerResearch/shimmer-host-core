# Testing and releasing

How shimmer-host-core and its bindings are tested and released while they are a **Pre-Alpha
release** (the top of the README, and section 4 of Shimmer's Support Policy).

The bindings cannot all be tested on hardware at once: they need different machines (Windows, a
Mac), different links (BLE, Bluetooth Classic, USB, a multi-slot base) and, for some, a phone. So
each binding is released on its own, when its own hardware test has passed, and the bindings go out
in waves.

## What a release is

- **One binding at one commit.** A release is a tag `<binding>-v<version>` (`python-v0.1.0`,
  `web-v0.1.0`) on a commit of `main`, and a GitHub Release from it holding that binding's built
  package with the core library inside it.
- **GitHub Releases only, for now.** Nothing goes to PyPI, npm, Maven, NuGet, pub.dev or CocoaPods
  during Pre-Alpha. That is decided again once the first wave has been through the gate below.
- **One version line.** The core, the C ABI and every binding share the version in `Cargo.toml`.
  A binding released later takes whatever version `main` is at then, so two bindings may be a
  release, and a C ABI version, apart. Each binding refuses a library at another C ABI, which is
  why every package carries its own copy of the library.
- **0.x, and changes expected.** The C ABI still gains calls with each phase. A release does not
  promise that the next one keeps its calls unchanged.

## The gate

A binding is released only from a commit where all of these hold, **at that same commit**:

1. **The core:** `cargo test --release` passes, and clippy with `-D warnings` is clean.
2. **The binding:** its own tests pass, trace replays included ([BUILDING.md](BUILDING.md)).
3. **Its HIL runner:** the runner's quick group passes against real units, over each link the
   binding claims, as `hil/SPEC.md` defines the items and their pass and fail rules. At least one
   Shimmer3 and one Shimmer3R, each on the latest LogAndStream release, with the firmware recorded.
   An item passes once it has passed at the release commit, over each link, on each unit it
   covers: the whole group need not pass in one run. An item that failed is run again, and the
   failure and the rerun are recorded as two runs.
   A binding that claims Bluetooth Classic on Android runs it on a phone against a Shimmer3 with an
   RN4678 module, where the streaming keep-alive matters (`bindings/HOST.md`).
4. **The record:** the run is a file in `bindings/test-runs/` and its cells in `bindings/TESTED.md`,
   failures included.
5. **The status:** the HIL result is posted on the commit as the status `hostcore-hil (<binding>)`,
   success or failure.

**Any merge to `main` moves the release to a commit with no result**, test code and docs included,
so run the HIL after the last merge. A failure is fixed in its own PR and the HIL run again on the
new commit.

**Keep the HIL short.** The quick group is the gate. The opt-in groups (writes, the long rollover
stream, the soak) are run when the change since the last release reaches what they cover, and the
run file says which ran.

**A waiver** skips step 3 for one release. It is the release owner's decision, never a way past a
run that failed, and the release notes say it was waived and why.

## The waves

Ordered by how far each binding's HIL runner has already got (`hil/README.md`, "The runners"), so
the first wave also proves the release process itself.

| Wave | Binding | HIL runner | Where it runs | Before it can release |
|---|---|---|---|---|
| 1 | Python (and the multi-slot base) | `hil/` (pytest), `hil/base_hil.py` | Windows, macOS, Linux; BLE, Classic, a base | Nothing beyond the gate |
| 1 | TypeScript, WebAssembly (`web`) | the browser and Web Serial runners | Chrome on Windows, macOS, Linux | Nothing beyond the gate |
| 2 | React Native | the example app's HIL mode | an Android phone (iOS later) | Its first run on an Android phone |
| 2 | Dart and Flutter | `bindings/dart/capture/lib/hil.dart` | a phone, macOS | Its first run on a phone |
| 3 | Java | `hilClassic`, `hilUsb` | Windows, macOS, Linux | Nothing beyond the gate |
| 3 | C# | `hil/csharp`, `hil/csharp-usb` | Windows (BLE, Classic), any (USB) | Nothing beyond the gate |
| 3 | Android (the AAR) | `HilTest` in `bindings/android/capture` | an Android phone | Nothing beyond the gate |
| 3 | Swift | `hil/swift-ble`, `hil/swift-classic`, `hil/swift-usb` | a Mac with Xcode | Its Classic runner runs on a unit, and its USB runner on a Shimmer3: its `usb.reads` passed on a Shimmer3R at C ABI 40 on 2026-12-14 (`bindings/test-runs/2026-12-14-macmini-m4-hil-swift.md`). Its BLE runner passes on a Shimmer3R with the first stream's wait (C ABI 40, a way round the unit's fault DEV-1622): 18 of 18 over three runs on 2026-12-10 (`bindings/test-runs/2026-12-10-macmini-m4-first-stream-quiet.md`); a Shimmer3 passed earlier that day, and is to be run again at the release commit |

Wave 2 holds the bindings the library is mainly for, but their runners have the least behind them,
so they are brought up on phones while wave 1 goes through the gate. Wave 3's bindings are complete
and tested offline; no host API has moved onto them yet.

**Not in any wave:** Verisense. No binding has a Verisense link, and no HIL runner covers a
Verisense, so its support stays in the library and the bindings, unreleased, until both exist.

## Releasing a binding

1. Merge what the release needs. From the next step until the tag is out, nothing but the run's own
   record merges to `main`.
2. Run the gate's steps 1 and 2 at `main`'s head, then its HIL runner on the bench.
3. Record the run (`python hil/record.py --machine <model-and-os> <report.json>`), update
   `bindings/TESTED.md`, and post the status on the commit.

   The record lands through a PR, which moves `main`. Tag the commit the HIL ran on, not the one
   the record merged as: the record says which commit it covers.
4. Tag that commit `<binding>-v<version>` and push the tag. The release workflow builds the
   package, checks the status, and drafts the GitHub Release.
5. Write the release notes: the version and C ABI, what changed for this binding since its last
   release, the units and firmware it was tested against with a link to the run, and any waiver.
6. Bump the version on `main` when the last binding of a wave has released from it.

## Still to build

The gate above is the rule now; these make it enforced rather than remembered (wave 1):

- **The release workflow:** on a `<binding>-v*` tag, build that binding's package, refuse the tag
  if the commit has no successful `hostcore-hil (<binding>)` status, and draft the GitHub Release.
- **Posting the status:** `hil/record.py` (or a step after it) posts a runner's `report.json` as the
  commit status, as it already turns it into a run file.
- **CI back on**, so that steps 1 and 2 run on every PR rather than by hand. A PR runs what its
  change reaches, and main the whole matrix on weekday nights; for a release, run it by hand at
  `main`'s head (`gh workflow run CI --ref main`). Its clippy (step 1) stays by hand: CI does not
  run clippy.
