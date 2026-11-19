# Each binding loading the library by its full path, CI's token read-only: the bindings' tests, no hardware

- **When:** 2026-11-19
- **Commit:** the branch that makes the Java, C# and Python bindings load the library by its full path
  only, on `99f964d` (main), release build
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC), from `rust-toolchain.toml`
  - Java 11 (Amazon Corretto 11.0.23) and, for Android, 17 (Corretto 17.0.21), Gradle 8.14.3, JNA 5.15.0
  - .NET SDK 10.0.301, the tests targeting net8.0
  - Python 3.14.5 and 3.10.5
- **Units:** none.

What changed: the Java, C# and Python bindings load the shared library by its full path and never by
name, which let the system's search (the working folder, PATH) supply another file of that name
(the root README's "Where a binding finds the library"). Python's fallback to a checkout's
`target/release` applies only when it runs from a checkout. CI's workflow has a read-only token and
its four outside actions pinned to commits; CI stays disabled. The library is unchanged.

## The defect, on `99f964d` as it stood

A decoy library named `shimmer_logandstream.dll`, whose `shimmer_logandstream_abi_version` returns
999, built for the check and kept outside the repository:

| Binding | How it was run | Result |
|---|---|---|
| Java | the jar alone (`NativeLibraryCheck`), no `SHIMMER_LOGANDSTREAM_LIBRARY`, from the decoy's folder | the decoy loaded: "ABI version 999, this binding needs 23" |
| Java | the same, from another folder, with the decoy's folder on PATH | the decoy loaded |
| C# | an app referencing the binding, no variable, from the decoy's folder | `ABI 999` |
| C# | the same, with the decoy's folder on PATH | `ABI 999` |
| Python | the package copied into a venv's site-packages (as installed, without `lib/`), the decoy in `<the venv's parent>/target/release` | the decoy loaded, by the checkout fallback, from outside the package |

## The same checks after the change

| Binding | Result |
|---|---|
| Java | from the decoy's folder, and with it on PATH: its jar's copy, ABI 23. The copy JNA unpacks is marked for JNA's clean-up: after a third run only that run's two files (the library and JNA's own) were in JNA's folder |
| C# | from the decoy's folder, and with it on PATH: not found (`DllNotFoundException`), the decoy refused; with the library beside the application and the decoy on PATH: ABI 23; the variable as a folder, and as a file named relative to the working folder: ABI 23 |
| Python | installed, the decoy at `<the venv's parent>/target/release`: not found; with the package's `lib/` copy and the decoy on PATH: ABI 23 |

## The tests

| Suite | Command | Result |
|---|---|---|
| Java | `./gradlew test checkJar captureTest hilTest --rerun-tasks -PnativeDir=<the release build>` | 431 passed; the HIL runners' 28; Java Shimmer Capture's 60; the jar alone loads its own copy, ABI 23 |
| Android, LogAndStream Capture | `./gradlew :capture:testDebugUnitTest --rerun-tasks -PnativeDir=<the release build> -x :cargoNdk` | 98 passed, the check against the recorded sensor among them |
| C# | `dotnet test` of the binding's tests, Shimmer Capture's tests and its UI tests (headless), with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 409, 27 and 4 passed |
| C# | the same without the variable: the library found as the checkout's `target/release` | 409, 27 and 4 passed |
| Python | `python -m pytest -q`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 525 passed on 3.14.5, and 525 on 3.10.5 |
| Python | the same without the variable: the checkout's `target/release` | 525 passed on 3.14.5, and 525 on 3.10.5 |
| `tools/ble-device-test` | `cargo check`, its `shimmerble` dependency fetched from a local copy of the public Java driver's repository at the branch's head | compiles; `Cargo.lock` records the repository's address and commit `58f97654` |
| CI's workflow | parsed as YAML | 8 jobs, `permissions: contents: read`, 4 of its 26 `uses` pinned to a commit |

For the runs without the variable, the checkout's `target` was a link to the folder the release build
was in.

## Not run here, and why

| What | Why |
|---|---|
| The core's tests, and the traces replayed | nothing under `src/`, `tests/` or `conformance/` changed |
| C# on .NET Framework | not on this machine; there `DefaultDllImportSearchPaths` keeps the working folder and PATH out of the system's search |
| Java and Python on macOS and Linux, and Android on a device | Windows only in this sitting; on Android the binding still loads by name, which Android's linker resolves in the app's own folder |
| CI | disabled in the repository's settings, and left so |
| Swift, Dart, TypeScript and React Native | not changed: Swift links the core statically, Dart's build hook bundles it by its path, and the TypeScript hosts are given the WebAssembly module |
