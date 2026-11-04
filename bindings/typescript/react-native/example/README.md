# The React Native package's example app

For now, its test mode: at start it runs on the native core what the TypeScript binding's Node tests
run on the WebAssembly one (`bindings/typescript/test/conformance`), then the native module's own
rules (`src/checks.ts`), and shows the result, which it also logs a line at a time, each starting
`SHIMMER-REPLAY`. `scripts/replay-android.sh` and `replay-ios.sh` build it for release, run it and
read those lines. Shimmer Capture (`bindings/CAPTURE.md`) is to come here.

How to build and run it: `../README.md`.
