#!/bin/sh
# Builds the core as a static library for iOS, the iOS Simulator and macOS (each Simulator and macOS
# library for both arm64 and x86_64), and packages them with the C header as
# build/CShimmerLogAndStream.xcframework, the binary target Package.swift names. Run it from
# anywhere, and again whenever the core changes. Needs Xcode (xcodebuild, lipo) and rustup.
set -eu
cd "$(dirname "$0")/../.."

# As old as the package declares (Package.swift), so that nothing links against a newer OS than it.
export IPHONEOS_DEPLOYMENT_TARGET=13.0
export MACOSX_DEPLOYMENT_TARGET=11.0

targets="aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-darwin x86_64-apple-darwin"
rustup target add $targets
for t in $targets; do
    cargo rustc --lib --release --target "$t" --crate-type staticlib
done

lib=libshimmer_logandstream.a
out=bindings/swift/build
rm -rf "$out"
mkdir -p "$out/ios-simulator" "$out/macos" "$out/include/CShimmerLogAndStream"
lipo -create target/aarch64-apple-ios-sim/release/$lib target/x86_64-apple-ios/release/$lib \
    -output "$out/ios-simulator/$lib"
lipo -create target/aarch64-apple-darwin/release/$lib target/x86_64-apple-darwin/release/$lib \
    -output "$out/macos/$lib"

# The header and its module map in a folder named for the module, so that an app linking other
# XCFrameworks does not get two module.modulemap files in one include folder.
cp include/shimmer_logandstream.h "$out/include/CShimmerLogAndStream/"
cat > "$out/include/CShimmerLogAndStream/module.modulemap" <<'EOF'
module CShimmerLogAndStream {
    header "shimmer_logandstream.h"
    export *
}
EOF

xcodebuild -create-xcframework \
    -library target/aarch64-apple-ios/release/$lib -headers "$out/include" \
    -library "$out/ios-simulator/$lib" -headers "$out/include" \
    -library "$out/macos/$lib" -headers "$out/include" \
    -output "$out/CShimmerLogAndStream.xcframework"
