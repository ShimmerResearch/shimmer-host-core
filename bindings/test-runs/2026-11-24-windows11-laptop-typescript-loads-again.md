# The TypeScript binding loads again: `boardValues` declared once, no hardware

- **When:** 2026-11-24.
- **Commit:** `b895f1d`, on branch `DEV-1134_typescript_duplicate_board_values`, one commit on main
  at `1bd574d`. The WebAssembly was built from it in a fresh target directory.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200.
- **Toolchains:**
  - Rust 1.99.0 from `rust-toolchain.toml`, on the GNU host (`+1.99.0-x86_64-pc-windows-gnu`), and
    the `wasm32-unknown-unknown` target;
  - Node 24.16.0 and TypeScript 5.9.3.
- **Units:** none.

## What changed

Main's TypeScript binding did not load. #119 (the SR number, C ABI 24) added `boardValues` to
`bindings/typescript/src/core.ts`, and #124 (the recorded sensor in the core, C ABI 25), which
carried #119 underneath, added it again when it was merged after it. The two copies were identical.
`b895f1d` removes the second. The same merge had also left the Dart README's SR number paragraph
twice, and the second copy is removed too.

No library or C ABI change: the Rust, the header and every other binding's code are as on main.

## The tests

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm ci`, `npm run typecheck`, `npm test` in `bindings/typescript` | Typecheck clean, and 470 of 470 passed |
| React Native | `npm test` in `bindings/typescript/react-native`, and `node scripts/generate-core.mjs --check` | 40 of 40 passed; `NativeCoreFunctions.cpp` is what the header makes |

**Main without the fix (`1bd574d`'s `core.ts` put back for the check, then removed):**

| Suite | Result |
|---|---|
| TypeScript, `npm run typecheck` | **Failed**: TS2323 and TS2393 at `core.ts` lines 734 and 745 |
| TypeScript, `npm test` | **Failed**: 12 of its 13 test files stop at `SyntaxError: Identifier 'boardValues' has already been declared`. Only the 9 tests of the one file that does not import `core.ts` ran, and passed |
| React Native, `npm test` | **Failed**: 3 of its 4 test files stop at the same `SyntaxError` |

**Other duplicates left by the merge:** none in code.
- **What #124 added:** each file it changed was checked for text that it added a second time. The
  only hits were the two above, and repeated lines that belong to different functions or classes.
- **React Native:** the generator's check says the native core is what the header makes.
- **Python:** no scope in `bindings/python`, `hil` or `conformance` defines a name twice.

## Not run here, and why

| What | Why |
|---|---|
| Core (Rust), the trace replays through the WebAssembly, Java, Android, C#, Python | Nothing they build or run changed. The WebAssembly was built only for the TypeScript tests |
| Dart, and Flutter Capture | No Dart or Flutter on this laptop. The Dart change is to its README only |
| Swift, and SwiftUI Capture | No Mac. Nothing in it changed |
| The web Capture page in Chrome | Its own check (`examples/capture/verify.mjs`) was not run. `test/capture.test.ts`, the app's check in Node, passed among the 470 |
| A unit | None is needed: nothing here talks to hardware |

## Findings

- **The matrix in `TESTED.md` was repeated in part.** Before #119, main already repeated some rows:
  the merges of #138 to #141 each kept both sides' rows. #119's merge then put its rows above all
  of them, so the TypeScript and React Native rows on Windows were there twice, with different runs.
  This run folds each of those two pairs into one row, newest first, and keeps every run. The
  other repeated rows are left for a change of their own: the core, Java, Java Capture, C#, Python,
  Swift, Dart, Flutter and Android.
