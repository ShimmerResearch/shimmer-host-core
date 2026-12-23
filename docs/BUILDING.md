# Building and testing

How to build the core and each binding, and run their tests. [TESTING.md](TESTING.md) says what the
tests check, and [RELEASING.md](RELEASING.md) what has to pass before a release.

## Build and test

- **Rust:** the toolchain is pinned in `rust-toolchain.toml`, and rustup installs it on first use.
- **Windows:** if linking fails with LNK1104, build from a Visual Studio developer environment.
  Without Visual Studio's C++ tools, the GNU host builds it too:
  `cargo +<that channel>-x86_64-pc-windows-gnu`, with a MinGW-w64 gcc on PATH.
- **Java and Android:** the builds run on Gradle 9.9, which needs JDK 17 or later to run. The Java
  binding still compiles to Java 8 bytecode.

```
cargo test --release                         # the core, the traces, the C ABI
cargo test --profile test-release            # the same, built without LTO: far less to compile (CI's)
cargo test --release --test verisense        # one family's tests (tests/verisense/)
cargo test --release --test verisense dfu::  # one file's (tests/verisense/dfu.rs)
cargo build --release                        # the shared library, in target/release

cd bindings/java && ./gradlew test checkJar  # the Java binding, against that library
./gradlew captureTest                        # Java Shimmer Capture's tests; ./gradlew runCapture starts it

cd bindings/csharp && dotnet test -c Release  # the C# binding and its Capture app, against that library
cd bindings/python && python -m pytest       # the Python binding and its Capture app, against that library

rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
node conformance/run_traces.mjs
cd bindings/typescript && npm ci && npm test   # the TypeScript binding, against that module
cd bindings/typescript/react-native && npm run build:core android && npm test   # see its README

cd bindings/android && ./gradlew assembleRelease   # the AAR; see bindings/android/README.md
./gradlew connectedDebugAndroidTest                 # the traces, on an emulator or device

bindings/swift/build-xcframework.sh          # the core for iOS, the Simulator and macOS (Xcode)
cd bindings/swift && swift test               # the Swift binding, against that XCFramework
```

When the core's behaviour changes on purpose, regenerate the traces with
`SHIMMER_UPDATE_TRACES=1 cargo test --release` and review the difference.

### The LSL outlet

A plain build has no LSL outlet. A build with one links liblsl, which CMake builds from the
`lsl-outlet/liblsl` submodule ([LSL.md](LSL.md#the-outlet)). It needs CMake 3.23 or later and a C++
compiler. `CMAKE` names the cmake executable where it is not on PATH, and `LIBLSL_SRC` points at
other liblsl sources.

```
git submodule update --init lsl-outlet/liblsl
cargo build --release --features lsl-outlet                # the shared library, with the outlet
cargo test --release --workspace --features lsl-outlet     # the core and the outlet crate's tests
```

## Where a binding finds the library

The Java, C# and Python bindings load the shared library by its full path, never by name. The
system looks for a library loaded by name in the working folder and along PATH, where another file
of that name could be put. Each binding looks in these places, in order:

- **Java:** `SHIMMER_HOST_CORE_LIBRARY` (the file, or its folder); then each folder in
  `jna.library.path`; then the copy in its jar, in JNA's folder for the platform (e.g.
  `win32-x86-64/`), unpacked by JNA. Last, and only when its classes are a checkout's build output
  (an IDE), that checkout's `target/release`. On Android it uses the AAR's own copy, which
  Android's linker finds in the app's library folder.
- **C#:** `SHIMMER_HOST_CORE_LIBRARY`; then the application's native folders (beside it, and a
  package's `runtimes/<rid>/native/`); and, in a checkout, `target/release`
  (`bindings/csharp/README.md`).
- **Python:** `SHIMMER_HOST_CORE_LIBRARY`; then the package's `lib/`; and, only when it runs from a
  checkout's `bindings/python/src`, that checkout's `target/release` (`bindings/python/README.md`).

The other bindings find it another way. The Swift package links the core statically. Dart's build
hook bundles the library it built, by its path. TypeScript and React Native are given the
WebAssembly module, or carry the core in the app.
