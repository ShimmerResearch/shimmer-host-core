#!/bin/sh
# Builds shimmer-hil and runs it as an app of its own (ShimmerHIL.app), so that macOS asks once
# whether it may use Bluetooth. Run straight from a terminal or another tool, a program is judged
# by the app that started it, and macOS ends it if that app does not say it uses Bluetooth.
# Its output comes here as it runs; exits 1 if an item failed.
#
#     hil/swift-ble/run.sh Shimmer3R-86F8 Shimmer3-3E36:2
#     hil/swift-ble/run.sh --items stream.rest,link.data_rate Shimmer3R-86F8
#
# The binding's XCFramework must be built first (bindings/swift/build-xcframework.sh).
set -eu
cd "$(dirname "$0")"
swift build -c release

app=.build/ShimmerHIL.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp .build/release/shimmer-hil "$app/Contents/MacOS/"
cp Info.plist "$app/Contents/"
# Signed ad hoc, and known to macOS by its identifier alone, so that its answer about Bluetooth
# holds across rebuilds rather than being asked again for each new signature.
codesign --force --sign - -r='designated => identifier "com.shimmerresearch.logandstream.hil"' "$app"

log=$(mktemp -t shimmer-hil)
tail -n +1 -f "$log" &
follow=$!
open -W -n --stdout "$log" --stderr "$log" "$app" --args "$@"
sleep 1
kill "$follow"
wait "$follow" 2>/dev/null || true
! grep -q '^FAIL' "$log"
