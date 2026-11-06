// Builds the core (the Rust crate two directories up) for the platform the Dart or Flutter app is
// built for, with cargo, as the shared library the binding loads (lib/src/native.dart). The Dart
// and Flutter tools run this hook themselves: `dart test`, `dart run`, `flutter run` and
// `flutter build` all build the core for their target and bundle it with the app.
//
// It needs rustup, with the toolchain rust-toolchain.toml pins and the target for each platform
// (rustup target add ...); for Android, Flutter's NDK, whose clang is the linker.

import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:hooks/hooks.dart';

void main(List<String> args) async {
  await build(args, (input, output) async {
    if (!input.config.buildCodeAssets) return;
    final code = input.config.code;
    final crate = input.packageRoot.resolve('../../');
    final triple = rustTarget(code);
    final targetDir = input.outputDirectoryShared.resolve('cargo/');

    final environment = <String, String>{};
    final rustflags = <String>[];
    switch (code.targetOS) {
      case OS.iOS:
        environment['IPHONEOS_DEPLOYMENT_TARGET'] = '${code.iOS.deploymentVersion.major}.0';
      case OS.macOS:
        environment['MACOSX_DEPLOYMENT_TARGET'] = '${code.macOS.deploymentVersion.major}.0';
      case OS.android:
        // The NDK's clang links, for the app's minimum API level.
        final clang = code.cCompiler?.compiler;
        if (clang == null) {
          throw UnsupportedError('building for Android needs the NDK, which Flutter passes in');
        }
        final variable = 'CARGO_TARGET_${triple.toUpperCase().replaceAll('-', '_')}_LINKER';
        environment[variable] = clang.toFilePath();
        rustflags.add('-Clink-arg=--target=${androidClangTarget(code)}${code.android.targetNdkApi}');
      default:
    }
    if (rustflags.isNotEmpty) {
      environment['CARGO_ENCODED_RUSTFLAGS'] = rustflags.join('\x1f');
    }

    final result = await Process.run(
      cargo(),
      [
        'build', '--lib', '--release', //
        '--target', triple,
        '--target-dir', targetDir.toFilePath(),
      ],
      workingDirectory: crate.toFilePath(),
      environment: environment,
    );
    if (result.exitCode != 0) {
      throw ProcessException(
        'cargo',
        ['build', '--target', triple],
        '${result.stdout}\n${result.stderr}',
        result.exitCode,
      );
    }

    final library = targetDir.resolve('$triple/release/${code.targetOS.dylibFileName('shimmer_logandstream')}');
    output.assets.code.add(
      CodeAsset(package: input.packageName, name: 'src/native.dart', linkMode: DynamicLoadingBundled(), file: library),
    );
    // Built again when the core changes.
    output.dependencies.addAll([
      crate.resolve('Cargo.toml'),
      crate.resolve('Cargo.lock'),
      crate.resolve('rust-toolchain.toml'),
      ...Directory.fromUri(crate.resolve('src/')).listSync(recursive: true).whereType<File>().map((f) => f.uri),
    ]);
  });
}

/// rustup's cargo, which honours rust-toolchain.toml, where the hook's PATH may not reach it.
String cargo() {
  final home =
      Platform.environment['CARGO_HOME'] ??
      '${Platform.environment['HOME'] ?? Platform.environment['USERPROFILE']}/.cargo';
  final path = '$home/bin/cargo${Platform.isWindows ? '.exe' : ''}';
  return File(path).existsSync() ? path : 'cargo';
}

String rustTarget(CodeConfig code) {
  final os = code.targetOS;
  final arch = code.targetArchitecture;
  String unsupported() => throw UnsupportedError('shimmer_logandstream is not built for $os $arch');
  final cpu = switch (arch) {
    Architecture.arm64 => 'aarch64',
    Architecture.x64 => 'x86_64',
    Architecture.arm => 'armv7',
    Architecture.ia32 => 'i686',
    Architecture.riscv64 => 'riscv64gc',
    _ => unsupported(),
  };
  return switch (os) {
    OS.macOS => '$cpu-apple-darwin',
    OS.iOS =>
      code.iOS.targetSdk == IOSSdk.iPhoneSimulator
          ? (cpu == 'aarch64' ? 'aarch64-apple-ios-sim' : '$cpu-apple-ios')
          : '$cpu-apple-ios',
    OS.android => cpu == 'armv7' ? 'armv7-linux-androideabi' : '$cpu-linux-android',
    OS.linux => '$cpu-unknown-linux-gnu',
    OS.windows => '$cpu-pc-windows-msvc',
    _ => unsupported(),
  };
}

/// The NDK clang's target for an ABI, without the API level.
String androidClangTarget(CodeConfig code) => switch (code.targetArchitecture) {
  Architecture.arm => 'armv7a-linux-androideabi',
  Architecture.arm64 => 'aarch64-linux-android',
  Architecture.x64 => 'x86_64-linux-android',
  Architecture.ia32 => 'i686-linux-android',
  _ => throw UnsupportedError('no Android target for ${code.targetArchitecture}'),
};
