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
- **npm for the web binding, PyPI for Python; GitHub Releases for the rest, for now.**
  - The web binding is published to npm as `@shimmerresearch/host-core`, by
    `.github/workflows/release-web.yml`, so that a web page can load it from npm or a CDN that
    mirrors npm instead of carrying a copy. The package holds the core as
    `dist/shimmer_host_core.wasm`.

    A version published to npm can never be published again, even after it is unpublished (npm
    allows that only in the first 72 hours). So the workflow is started by hand, never by a passing
    HIL, and publishes only from a commit with a successful `hostcore-hil (web)` status.
    `web-v0.1.0` came before the workflow and is a GitHub Release only.
  - Python's wheels go to PyPI as `shimmer-host-core`, from its first release after wave 1 has been
    through the gate below (DEV-1753). Publishing its GitHub Release uploads the wheels on it
    ("Python on PyPI" below).
  - Nothing else goes to Maven, NuGet, pub.dev or CocoaPods during Pre-Alpha; each is decided on its
    own.
- **One version line.** The core, the C ABI and every binding share the version in `Cargo.toml`,
  and a binding's package file repeats it where its format needs one (Python's `pyproject.toml`,
  kept the same by its `tests/test_package.py`).
  A binding released later takes whatever version `main` is at then, so two bindings may be a
  release, and a C ABI version, apart. Each binding refuses a library at another C ABI, which is
  why every package carries its own copy of the library.
- **0.x, and changes expected.** The C ABI still gains calls with each phase. A release does not
  promise that the next one keeps its calls unchanged.

## The gate

A binding is ready to release when all of these hold for it. They are never all run at one commit:
the runs come from different benches on different days, and `main` moves between them. "Which
commits count", below, says which results stand together.

1. **The core:** `cargo test --release` passes, and clippy with `-D warnings` is clean.
2. **The binding:** its own tests pass, trace replays included ([BUILDING.md](BUILDING.md)).
3. **Its HIL runner:** the runner's quick group passes against real units, over each link the
   binding claims, as `hil/SPEC.md` defines the items and their pass and fail rules. Each link is
   run on at least one Shimmer3 and one Shimmer3R, each on the latest LogAndStream release, with
   the firmware recorded. It is per link, not per operating system: a link passes once on any
   platform the binding runs on, and the matrix says which.
   An item passes once it has passed over each link, on each unit it covers: the whole group
   need not pass in one run. An item that failed is run again, and the failure and the rerun are
   recorded as two runs.
   A binding that claims Bluetooth Classic on Android runs it on a phone against a Shimmer3 with an
   RN4678 module, where the streaming keep-alive matters (`bindings/HOST.md`).
4. **The record:** each run is a file in `bindings/test-runs/` and its cells in
   `bindings/TESTED.md`, failures included. The run file names the commit it was made at.
5. **What the tag says it was tested on.** The gate asks for each link once, on any operating
   system, so a release says where it was tested rather than waiting on every one. Each tag gets
   a row in TESTED.md's [released table](../bindings/TESTED.md#released): the operating systems and
   links its runs covered, the firmware, and each claimed operating system where it has not run.
   The release notes say the same.
6. **No known failure on a claimed operating system.** A link that failed on an operating system
   the binding claims is fixed before the tag. Otherwise the binding stops claiming that link
   there, in its README and the release notes.

**Which commits count.** Results made at different commits stand together when nothing the
binding is built from changed between them. That is the core (`src/`, `include/`, `Cargo.toml`,
`Cargo.lock`), the binding's own sources and build files, and its HIL runner.
`git diff --stat <one commit> <the other> -- <those paths>` shows it. Documents, run records,
tests and example apps are not a change. Nor is an edit that cannot alter what the binding does,
such as a licence field or a lock file's checksum; the release notes name any that were judged so.

**A change to what a binding is built from sets its earlier results aside.** The links and units
they covered are run again on the new code. A change elsewhere, another binding's included, sets
nothing aside. A failure is fixed in its own PR, and what the fix reaches is run again.

**The tag marks the commit where the gate was completed.** When the last missing run passes, that
run's commit is tagged `<binding>-v<version>`. The tag is how a completed gate is kept track of:

- it says which commit the binding passed at, whatever `main` has done since;
- `git diff --stat <binding>-v<version> main -- <the paths above>` says whether the binding has
  changed since it passed, and so whether the next release needs its hardware runs again.

**Each binding has its own tag and its own commit.** Nothing asks for two bindings to be released
from the same commit.

**What each binding has passed and still owes** is the table at the top of
[bindings/TESTED.md](../bindings/TESTED.md), updated with every run's record.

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
| 3 | C# | `hil/csharp`, `hil/csharp-usb` | Windows (BLE, Classic), any (USB); it claims no Classic on macOS | Nothing beyond the gate |
| 3 | Android (the AAR) | `HilTest` in `bindings/android/capture` | an Android phone | Nothing beyond the gate |
| 3 | Swift | `hil/swift-ble`, `hil/swift-classic`, `hil/swift-usb` | a Mac with Xcode | Its Classic runner runs on a unit, and its USB runner on a Shimmer3: its `usb.reads` passed on a Shimmer3R at C ABI 40 on 2026-12-14 (`bindings/test-runs/2026-12-14-macmini-m4-hil-swift.md`). Its BLE runner passes on a Shimmer3R with the first stream's wait (C ABI 40, a way round the unit's fault DEV-1622): 18 of 18 over three runs on 2026-12-10 (`bindings/test-runs/2026-12-10-macmini-m4-first-stream-quiet.md`); a Shimmer3 passed earlier that day, and is to be run again at the release commit |

Wave 2 holds the bindings the library is mainly for, but their runners have the least behind them,
so they are brought up on phones while wave 1 goes through the gate. Wave 3's bindings are complete
and tested offline; no host API has moved onto them yet.

**Not in any wave:** Verisense. Only TypeScript has a Verisense link, and no HIL runner covers a
Verisense, so its support stays in the library and the bindings, unreleased, until the runner exists
and a binding's link has passed it.

## Releasing a binding

1. Merge what the release needs in the binding and the core. After that, only a merge that changes
   what the binding is built from sets its results aside ("Which commits count").
2. Go through the gate against the readiness table in `bindings/TESTED.md`, and run what is still
   owed: steps 1 and 2 at `main`'s head (`gh workflow run CI --ref main`, and clippy by hand),
   and the missing links and units on the bench.
3. Record each run (`python hil/record.py --machine <model-and-os> <report.json>`), and update the
   matrix cells and the readiness table in `bindings/TESTED.md`.

   A record lands through a PR, which moves `main`. That sets nothing aside: a record is not a
   change to the binding.
4. When the table shows nothing owed, post the status `hostcore-hil (<binding>)` on the commit the
   last of those runs was made at. Then release that commit:

   - **The web binding:** run `release-web.yml` from `main` (Actions > "Release (web)" > Run
     workflow, or `gh workflow run release-web.yml --ref main -f commit=<full SHA> -f
     version=<version>`). Running it is the decision to release. It refuses the commit unless it is
     on `main`, carries that version, has no tag yet and has the status; then it builds and checks
     the package, tags the commit `web-v<version>`, drafts the GitHub Release with the package, and
     publishes the package to npm. The tag is made only after every check has passed. If only the
     publish fails, re-run that job.
   - **The Python binding:** tag the commit `python-v<version>` and push the tag. That starts
     `release-python.yml`, which checks the status, builds the wheels and drafts the GitHub Release;
     publishing the release uploads the wheels to PyPI ("Python on PyPI" below).
   - **The other bindings:** tag the commit `<binding>-v<version>`, push the tag, and draft the
     GitHub Release with the binding's package, by hand until each has its own workflow.
5. Write the release notes: the version and C ABI, and what changed for this binding since its
   last release. Then the operating systems, links and firmware it was tested on, with a link to
   each run, where it was not tested, and any waiver. Add the tag's row to TESTED.md's released
   table in the same change as its last run's record. Then publish the release. For Python,
   publishing it uploads its wheels to PyPI, and that can't be undone.
6. Bump the version on `main` when the last binding of a wave has released from it.

## Python on PyPI

`.github/workflows/release-python.yml` releases the Python binding. Its header says what each step
checks.

- **A tag `python-v<version>`** starts it. The tag must be on `main`, and its version must be both
  `Cargo.toml`'s and `bindings/python/pyproject.toml`'s.
  - **The HIL:** the commit must have a successful `hostcore-hil (python)` status. For a waiver, run
    the workflow by hand on the tag with the Jira key in `hil_waiver`. The draft's notes then say
    "waived under" that key, and must keep saying it, since the upload checks for it. A waiver
    stands in for a status that was never posted. The workflow refuses one, when it drafts and
    again when it uploads, while the commit's latest status is a failure or an error.
  - **The wheels:** it builds one for each platform, with `bindings/python/build_wheel.py`:
    - Windows x86-64;
    - Linux x86-64 and ARM64 (manylinux 2.17);
    - macOS ARM64 and x86-64.

    The traces are replayed through each library the runner can load. The Linux ARM64 and macOS
    x86-64 wheels are cross builds: they are checked, not run.

    Wheels only: no source distribution is built or uploaded, because one could not build the
    library, which cargo builds. On a platform with no wheel, pip finds nothing to install, rather
    than installing a package that cannot load its library.
  - **The draft:** it drafts the GitHub Release with the wheels on it. A draft that already exists
    gets the new wheels and keeps its notes.
- **Publishing the release uploads exactly the wheels on it** to PyPI, through Trusted Publishing:
  no token is kept anywhere. So before publishing:
  - write the notes, and delete their "Not written yet" line, without which nothing is uploaded;
  - delete any wheel for a platform the release does not claim.
- **A version on PyPI is final.** PyPI never takes the same version twice, even after it is deleted.
  A fix is a new version, and a broken one is yanked on PyPI, not replaced.
- **A dry run:** run the workflow by hand on a branch (`gh workflow run "Release Python" --ref main`).
  It builds and tests the wheels and releases nothing.
- **A rehearsal:** run it by hand on the tag with `test_pypi`. It also uploads the wheels to TestPyPI.
  - It runs on the release's own tag, so it needs what the release needs: the tag on `main` with
    the commit's version, and the HIL status or a waiver. A branch, or a tag already released,
    cannot be rehearsed.
  - It drafts the GitHub Release as well, or replaces the wheels on its draft.
  - TestPyPI keeps the first files it was given for a version. A second rehearsal of the same
    version passes, and uploads nothing new.
- **The workflow that runs is the tagged commit's own copy,** for the tag, a run by hand on it, and
  the upload alike. So the tag goes on a commit that already has `release-python.yml` and the
  version being released, and a fix to the workflow reaches a release only when its tag is on a
  commit that has the fix.
- **Attestations are on.** Each wheel is uploaded with a signed statement that
  `release-python.yml`, in this repository, published it (PEP 740). PyPI shows it on the file's
  page, with a link to the repository. It says who published the wheel, not how it was built.
  Sigstore's public log keeps each one for good, a TestPyPI rehearsal's included.
- **`python-v0.1.0` predates the workflow,** so it stays a GitHub Release only. The first version on
  PyPI is the next one.

**Set up once, before the first upload:**

1. **The project's owner on PyPI:** the company's PyPI organisation, not a person's account
   (decided 2026-12-22, DEV-1753). PyPI has to approve the organisation, and nothing is uploaded
   until it has. PyPI refuses uploads from a company organisation that has no paid seat. Give the
   organisation a second owner, so that it does not rest on one sign-in.
2. **A pending trusted publisher,** registered by an owner of that organisation on the
   organisation's own page (Your organizations → Manage → Publishing):
   - PyPI project name `shimmer-host-core`;
   - owner `ShimmerResearch`: the GitHub organisation, not the PyPI one;
   - repository `shimmer-host-core`;
   - workflow `release-python.yml`;
   - environment `pypi`.

   The first upload creates the project, owned by the organisation. Registered on a person's
   account instead, the project would be that person's. PyPI takes these settings only once, so
   remove any registration of them on a person's account first. Whoever registers it must still be
   an owner of the organisation at the first upload, or PyPI drops the registration.

   A pending publisher does not reserve the name: until that upload, anyone can still register
   `shimmer-host-core`. PyPI deletes one that has not been used within 30 days, so register it
   shortly before the first upload.

   To rehearse, register the same on TestPyPI, with environment `testpypi`. TestPyPI is a separate
   site with its own accounts, so this needs a TestPyPI account too.
3. **The environments,** in this repository's settings: `pypi` and `testpypi`, each limited to tags
   `python-v*` (Deployment branches and tags). That way no other branch's copy of the workflow can
   upload.

Renaming the workflow file or an environment breaks the trust until the publisher on PyPI is
changed to match.

## Still to build

The gate above is the rule now; these make it enforced rather than remembered (wave 1):

- **The release workflows:** refuse the commit if it has no successful `hostcore-hil (<binding>)`
  status, build that binding's package, tag the commit (or start from its tag), and draft the
  GitHub Release. Done for the web binding (`release-web.yml`, started by hand, which also publishes
  to npm) and for Python (`release-python.yml`, started by the tag, which uploads to PyPI when the
  release is published); still to do for the others.
- **Posting the status:** a step that posts `hostcore-hil (<binding>)` on the commit being tagged,
  once the readiness table shows the binding owes nothing.
- **CI back on**, so that steps 1 and 2 run on every PR rather than by hand. A PR runs what its
  change reaches, and main the whole matrix on weekday nights; for a release, run it by hand at
  `main`'s head (`gh workflow run CI --ref main`). Its clippy (step 1) stays by hand: CI does not
  run clippy.
