#!/bin/sh
# Builds CShimmerLogAndStream.xcframework, the library for the Swift package: a static library for
# macOS (arm64 and x86_64), iOS (arm64) and the iOS simulator (arm64 and x86_64), each with the C
# header and a module map, so that Swift can `import CShimmerLogAndStream`. Run it on a Mac, from
# anywhere; it needs Xcode and the Rust targets:
#
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work="$here/build"
lib=libshimmer_logandstream.a

# The oldest systems the package supports (Package.swift), so the linker does not warn that the
# library was built for newer ones.
export MACOSX_DEPLOYMENT_TARGET=11.0
export IPHONEOS_DEPLOYMENT_TARGET=13.0

for target in aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios; do
    (cd "$root" && cargo rustc --lib --release --target "$target" --crate-type staticlib)
done

rm -rf "$work" "$here/CShimmerLogAndStream.xcframework"
mkdir -p "$work/headers" "$work/macos" "$work/ios-simulator"
cp "$root/include/shimmer_logandstream.h" "$work/headers/"
cat > "$work/headers/module.modulemap" <<'EOF'
module CShimmerLogAndStream {
    header "shimmer_logandstream.h"
    export *
}
EOF

# One library per platform, each for all its architectures.
lipo -create "$root/target/aarch64-apple-darwin/release/$lib" "$root/target/x86_64-apple-darwin/release/$lib" \
    -output "$work/macos/$lib"
lipo -create "$root/target/aarch64-apple-ios-sim/release/$lib" "$root/target/x86_64-apple-ios/release/$lib" \
    -output "$work/ios-simulator/$lib"

xcodebuild -create-xcframework \
    -library "$work/macos/$lib" -headers "$work/headers" \
    -library "$root/target/aarch64-apple-ios/release/$lib" -headers "$work/headers" \
    -library "$work/ios-simulator/$lib" -headers "$work/headers" \
    -output "$here/CShimmerLogAndStream.xcframework"
