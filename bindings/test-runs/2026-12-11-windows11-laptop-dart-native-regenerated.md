# The Dart binding's `native.dart` regenerated at C ABI 41, and its tests run

- **When:** 2026-12-11
- **Commit:** this change, on `baea6f4e`; `main` at `f398e413` (C ABI 39) for the comparison below
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, with no Visual Studio and no Windows SDK
- **Toolchains:** Dart 3.13.7 (CI's pin); ffigen 23.0.0 (the binding's lock); LLVM 18.1.8's libclang;
  Rust 1.99.0 (the GNU host)

What changed:

- **`bindings/dart/lib/src/native.dart` is ffigen's output again**, for the header at C ABI 41: 674 functions
  (140 more: the Span, a node over its own link and its files, a trial's plan, a port's probe), 430 constants (157
  more) and 8 more opaque types. None was taken away. It replaces a file whose ABI 40 and 41 functions were missing
  and whose version constant had been set by hand.
- **The Dart README** says how the file was made, and that the binding has no classes over the Span or the node
  yet.

How it was generated:

- `dart run tool/ffigen.dart` in the package runs the package's build hook first, and the hook builds the core
  for `x86_64-pc-windows-msvc`, which needs MSVC's linker. So the script ran from a package of its own, with
  ffigen 23.0.0 and the binding's lock, and its package root set to `bindings/dart`.
- LLVM's libclang, loaded as a library, did not find `stdint.h`. The script's `Input` was given two more clang
  options, `-ffreestanding` and `-resource-dir` set to LLVM's `lib/clang/18`, so that `stdint.h` is clang's
  own. `tool/ffigen.dart` itself is unchanged.
- ffigen formats its output with `dart format`, which takes the page width (120) from `analysis_options.yaml`.
  That file includes `package:lints`, so the package's `.dart_tool/package_config.json` has to be there.

Is it what macOS would write? The header has no `long` or `wchar_t`, so no type in it differs in size between
Windows and macOS. To check the rest, `main`'s header (C ABI 39) was regenerated the same way and compared with
`main`'s `native.dart`, which was generated on a Mac:

| Check | Result |
|---|---|
| Declarations, `main`'s header regenerated here against `main`'s file | the same 828: no function, constant or type in one and not the other |
| The two files, once `main`'s is formatted by Dart 3.13.7 | identical but for order: ffigen writes the functions sorted, and 17 of `main`'s 534 are out of place |

**`main`'s own `native.dart` is not what ffigen writes.** Functions added since it was last generated were
written into it by hand, as its README says, and 17 of them are out of ffigen's order (`config_exg_mode*`,
`config_rate_row*`, `config_rewritten_range*`, `config_sensor_unavailable`, `config_set_exg_mode`,
`config_setting_gate`, `read_configuration`, `set_stream_keep_alive`, `stream_keep_alive`,
`write_running_settings`). Parts of it are wrapped to a narrower width than Dart 3.13.7's formatter uses.
CI's step `dart run tool/ffigen.dart && git diff --exit-code lib/src/native.dart` would fail on `main` as it
stands. This change brings the file back to ffigen's output, which is why its diff also moves and rewraps lines
that were already there.

Results, in `bindings/dart`:

| Run | Result |
|---|---|
| `dart format --output=none --set-exit-if-changed lib/src/native.dart` | 0 changed; the longest line 120 |
| `dart analyze --fatal-infos` | no issues |
| `dart test` | **524 passed**, 0 failed: every trace, the Verisense vectors, `RecordedSensor` and `TraceSensor` among them |

For `dart test`, the build hook was changed for this run only, to build the core for `x86_64-pc-windows-gnu`
with the GNU toolchain, since there is no MSVC linker here, and put back afterwards (`git diff` empty). The
binding loads the GNU build of the core as it would the MSVC one: same C ABI, same DLL name.

Not run:

- **CI's own ffigen step on macOS.** CI is off for this repository. The comparison above stands in for it.
- **The staged NeuroLynQ traces.** The Dart binding does not replay `conformance/staged-traces/`, and has no
  classes over the Span or the node. Those come with the binding's own Span and node support.
- **Flutter** (`bindings/dart/capture`), which does not use the new functions.
