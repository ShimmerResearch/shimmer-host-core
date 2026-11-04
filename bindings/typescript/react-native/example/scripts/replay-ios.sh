#!/bin/sh
# Builds the example app for release for the iOS Simulator, runs it on the booted Simulator (or the
# one named by SIMULATOR), and exits 0 only if every conformance trace and Verisense vector file
# replayed identically through the native core. Needs the core built for iOS (npm run build:core in
# the package), npm ci here, pod install in ios/, and an iOS Simulator runtime.
set -eu
cd "$(dirname "$0")/.."
app_id=org.reactjs.native.example.LogandstreamReactNativeExample
device=${SIMULATOR:-booted}

node scripts/bundle-conformance.mjs
(cd ios && xcodebuild -quiet -workspace LogandstreamReactNativeExample.xcworkspace -scheme LogandstreamReactNativeExample \
    -configuration Release -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' -derivedDataPath build)
app=ios/build/Build/Products/Release-iphonesimulator/LogandstreamReactNativeExample.app
bundle=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Info.plist" 2>/dev/null || echo "$app_id")
xcrun simctl install "$device" "$app"
xcrun simctl terminate "$device" "$bundle" 2>/dev/null || true
started=$(date '+%Y-%m-%d %H:%M:%S')
# iOS asks once whether to open the link in the app: answer Open on the Simulator the first time.
xcrun simctl openurl "$device" "logandstream://test"

# The replay ends with a PASS or a FAILED line; it is given 10 minutes. React Native writes the
# app's console to the unified log at the info level.
out=""
i=0
while [ "$i" -lt 600 ]; do
    out=$(xcrun simctl spawn "$device" log show --info --style compact --start "$started" \
        --predicate 'eventMessage CONTAINS "SHIMMER-REPLAY" AND process != "log"' 2>/dev/null | grep 'SHIMMER-REPLAY' || true)
    case "$out" in *"SHIMMER-REPLAY PASS"* | *"SHIMMER-REPLAY FAILED"*) break ;; esac
    sleep 2
    i=$((i + 2))
done
echo "$out" | sed 's/.*SHIMMER-REPLAY /  /'
case "$out" in *"SHIMMER-REPLAY PASS"*) exit 0 ;; *) exit 1 ;; esac
