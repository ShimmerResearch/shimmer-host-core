# Building and testing

How to build the core and each binding, and run their tests. [TESTING.md](TESTING.md) says what the
tests check, and [RELEASING.md](RELEASING.md) what has to pass before a release.

## Build and test

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use. On Windows,
build from a Visual Studio developer environment if linking fails with LNK1104; without Visual
Studio's C++ tools, the GNU host builds it too (`cargo +<that channel>-x86_64-pc-windows-gnu`, with a
MinGW-w64 gcc on PATH). The Java and Android builds run on Gradle 9.9, which needs JDK 17 or later
to run; the Java binding still compiles to Java 8 bytecode.

```
cargo test --release                         # the core, the traces, the C ABI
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

## Where a binding finds the library

The Java, C# and Python bindings load the shared library by its full path, never by name: a
library loaded by name is looked for by the system, in the working folder and along PATH, where
another file of that name could be put. Each looks, in order:

| Binding | Where it looks |
|---|---|
| Java | `SHIMMER_HOST_CORE_LIBRARY` (the file, or its folder); each folder in `jna.library.path`; the copy in its jar, in JNA's folder for the platform (e.g. `win32-x86-64/`), unpacked by JNA; and, only when its classes are a checkout's build output (an IDE), that checkout's `target/release`. On Android, the AAR's own copy, which Android's linker finds in the app's library folder |
| C# | `SHIMMER_HOST_CORE_LIBRARY`; the application's native folders (beside it, and a package's `runtimes/<rid>/native/`); and, in a checkout, `target/release` (`bindings/csharp/README.md`) |
| Python | `SHIMMER_HOST_CORE_LIBRARY`; the package's `lib/`; and, only when it runs from a checkout's `bindings/python/src`, that checkout's `target/release` (`bindings/python/README.md`) |

The Swift package links the core statically; Dart's build hook bundles the library it built by its
path; TypeScript and React Native are given the WebAssembly module, or carry the core in the app.
