#!/bin/sh
# Builds Shimmer Capture for macOS as ShimmerCapture.app, with the Info.plist that lets macOS give it
# Bluetooth, and opens it. With --check and devices' names, runs the check of bindings/CAPTURE.md on
# each instead, its output here; exits 1 if anything failed.
#
#     examples/Capture/build-app.sh
#     examples/Capture/build-app.sh --check recorded Shimmer3R-86F8-BLE Shimmer3-3E36
#
# The binding's XCFramework must be built first (bindings/swift/build-xcframework.sh). The app is
# started with open, so that it answers for its own use of Bluetooth: run from a terminal or a tool,
# a program is judged by the app that started it.
set -eu
cd "$(dirname "$0")"
swift build -c release --product shimmer-capture

app=.build/ShimmerCapture.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp .build/release/shimmer-capture "$app/Contents/MacOS/"
cp -R .build/release/ShimmerCapture_CaptureKit.bundle "$app/Contents/Resources/"
cp Info.plist "$app/Contents/"
# Known to macOS by its identifier alone, so that its answer about Bluetooth holds across rebuilds.
codesign --force --sign - -r='designated => identifier "com.shimmerresearch.capture"' "$app"

if [ "${1:-}" != "--check" ]; then
    open "$app"
    exit 0
fi
log=$(mktemp -t shimmer-capture)
tail -n +1 -f "$log" &
follow=$!
open -W -n --stdout "$log" --stderr "$log" "$app" --args "$@"
sleep 1
kill "$follow"
wait "$follow" 2>/dev/null || true
! grep -q '^FAIL' "$log"
