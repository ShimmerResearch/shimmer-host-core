# The React Native package's generator on Windows: every package test, no hardware

- **When:** 2026-11-14
- **Commit:** the branch that fixes the generator, on `92434f8` (C ABI 23)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Node 24.16.0
- **Units:** none.

What changed: `scripts/generate-core.mjs` compared its own URL with `file://` and the script's
path, which never matches a Windows path, so `npm run generate` wrote nothing there and `--check`
passed whatever the file held. It now compares with the path as a URL, and `--check` says so when
the file is right. The generated file is checked out with LF on every platform (`.gitattributes`),
so the test that holds it to the header no longer fails on a Windows checkout's CRLF.

## The tests

| Suite | Command | Result |
|---|---|---|
| React Native, the package | `npm test`, with `SHIMMER_LOGANDSTREAM_WASM` set | 34 of 34, the generated-file check among them, on a fresh checkout |
| The new test, on the old script | the same, with `scripts/generate-core.mjs` as on `92434f8` | 33 of 34: the new test fails, as it should |
| The script from the command line | `node scripts/generate-core.mjs --check`; then the file emptied, `--check`, `npm run generate`, `--check` | exit 0 ("is what the header makes"); exit 1; written; exit 0, the file as committed |

## Not run here, and why

| What | Why |
|---|---|
| The other bindings | nothing they build or read changed |
| The package's example app and its typecheck | not installed in this sitting; the generated file is unchanged |
