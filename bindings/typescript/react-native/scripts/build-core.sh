#!/bin/sh
# Builds the core for this package into core/ (not committed, but packed): the C header; for
# Android, the static library for each ABI the app builds for (cargo-ndk); for iOS, the XCFramework
# (bindings/swift/build-xcframework.sh). Run it before building an app on the package, and again
# whenever the core changes.
#
#   sh scripts/build-core.sh [android|ios|all]       (all if not given)
#
# Android needs cargo-ndk and the Android Rust targets (bindings/android/README.md), and the NDK
# React Native builds the app with (ANDROID_NDK_HOME, or $ANDROID_HOME/ndk/27.1.12297006), so that
# the core and the app are compiled by one toolchain. iOS needs Xcode.
set -eu
cd "$(dirname "$0")/.."
package=$(pwd)
root=$(cd ../../.. && pwd)
what=${1:-all}

mkdir -p core/include
cp "$root/include/shimmer_logandstream.h" core/include/

if [ "$what" = android ] || [ "$what" = all ]; then
    ndk=${ANDROID_NDK_HOME:-${ANDROID_HOME:-$HOME/Library/Android/sdk}/ndk/27.1.12297006}
    [ -d "$ndk" ] || { echo "no NDK at $ndk: set ANDROID_NDK_HOME" >&2; exit 1; }
    # The ABIs as cargo-ndk and jniLibs name them, and their Rust targets; 24 is the minimum API.
    (cd "$root" && ANDROID_NDK_HOME="$ndk" cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 --platform 24 \
        rustc --lib --release --crate-type staticlib)
    rm -rf core/android
    for pair in arm64-v8a:aarch64-linux-android armeabi-v7a:armv7-linux-androideabi x86_64:x86_64-linux-android; do
        abi=${pair%%:*}
        target=${pair#*:}
        mkdir -p "core/android/$abi"
        cp "$root/target/$target/release/libshimmer_logandstream.a" "core/android/$abi/"
    done
fi

if [ "$what" = ios ] || [ "$what" = all ]; then
    sh "$root/bindings/swift/build-xcframework.sh"
    rm -rf core/ios
    mkdir -p core/ios
    cp -R "$root/bindings/swift/build/CShimmerLogAndStream.xcframework" core/ios/
fi

echo "built the core into $package/core ($what)"
