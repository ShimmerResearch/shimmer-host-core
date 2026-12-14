# React Native on the iOS Simulator: a NaN written as the core's quiet NaN in the trace replay

- **When:** 2026-12-10
- **Commit:** `f398e413` (main), with the change that adds this file
- **Where:** macmini-m4, macOS Version 26.6.2 (Build 25G83)
- **Toolchains:** the library 0.1.0 (ABI 39); Rust 1.99.0, Xcode 26.6, the iOS 26.5 Simulator
  runtime, Node 26.13.0, React Native 0.88.1 (Hermes)
- **Units:** none

## What was wrong

The React Native example app's replay on the iOS Simulator failed one file,
`timeline_host_with_a_missed_wrap.trace`, at the `timeline` call on its line 115: the stream is
not placed yet, so the replay writes source 0 with NaN for the times, and it wrote them as
`fff8000000000000` where the trace has `7ff8000000000000`. The NaN was the replay's own, not the
core's: for a timeline that is not placed yet it builds `[0, NaN, NaN, 0, NaN, NaN]` and writes
each value's bits with `DataView.setFloat64`. ECMAScript leaves a NaN's bits to the engine
(NumericToRawBytes). V8, under Node, writes `7ff8…`; Hermes, React Native's engine, writes `fff8…`,
with the sign bit set.

So the replay now writes every NaN as `7ff8000000000000`, the core's quiet NaN (`f64::NAN`), in
`bindings/typescript/test/conformance/common.ts` (`bits`, which the app bundles) and in
`conformance/run_traces.mjs`. All 49 NaN in the traces are that one; no trace holds another, so
nothing a trace says is lost. No trace was changed.

## Results

| What | Result |
|---|---|
| The example app's replay on the iOS Simulator (iPhone 17 Pro, iOS 26.5), release build: `sh scripts/replay-ios.sh` in `bindings/typescript/react-native/example` | passed, 529 of 529 files, the Capture check's 79 steps among them; 519 of 532 core functions called |
| The same, at C ABI 40 on 2026-12-10 before this change ([run](2026-12-10-macmini-m4-first-stream-quiet.md)) | 535 of 536: this one file failed |
| The WebAssembly replay: `node conformance/run_traces.mjs` | passed, 394 of 394 traces, 9 of 9 Verisense vector files |
| TypeScript: `npm test` and `npm run typecheck` in `bindings/typescript` | passed, 625; the typecheck clean |
| React Native, the package's tests under Node: `npm test` in `bindings/typescript/react-native` | passed, 70 |

## 2026-12-14: again at C ABI 40

Rebased onto main at `5b566c42` (C ABI 40, the first stream's wait), on the same Mac and
toolchains:

| What | Result |
|---|---|
| The example app's replay on the iOS Simulator, release build: `sh scripts/replay-ios.sh` | passed, 536 of 536 files, the Capture check among them; 521 of 534 core functions called |
| `node conformance/run_traces.mjs` | passed, 401 of 401 traces, 9 of 9 Verisense vector files |
| TypeScript: `npm test` and `npm run typecheck` | passed, 635; the typecheck clean |
| React Native, the package's tests under Node | passed, 71 |

## Not run, and why

- **`cargo test --release`**: no Rust changed.
- **React Native on an iPhone, an iPad, a Mac or Android**: the replay's bits are the engine's,
  and Hermes is the engine on each of them, so this fix is expected to hold there; not run.
- **Any other binding**: only the TypeScript replay, which React Native runs, writes a NaN this way.
