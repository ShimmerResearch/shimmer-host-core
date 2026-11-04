#!/bin/sh
# Builds the example app for release (its JavaScript as Hermes bytecode, as an app ships), installs
# it on the one Android device or emulator adb has, and exits 0 only if every conformance trace and
# Verisense vector file replayed identically through the native core. Needs the core built for
# Android (npm run build:core in the package) and npm ci here.
set -eu
cd "$(dirname "$0")/.."
sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk}
adb="$sdk/platform-tools/adb"
app=shimmerresearch.logandstreamreactnative.example

abi=$("$adb" shell getprop ro.product.cpu.abi | tr -d '\r')
node scripts/bundle-conformance.mjs
# Gradle sees only the app's own files as the bundle's inputs, not the shared source it imports from
# outside (the package's, the binding's, its conformance replays): so the bundle is always made anew.
rm -rf android/app/build/generated/assets/react/release android/app/build/intermediates/sourcemaps/react/release
(cd android && ./gradlew --console=plain -q :app:assembleRelease -PreactNativeArchitectures="$abi")
"$adb" install -r android/app/build/outputs/apk/release/app-release.apk >/dev/null
"$adb" shell am force-stop "$app"
"$adb" logcat -c
"$adb" shell am start -a android.intent.action.VIEW -d "logandstream://test" -n "$app/.MainActivity" >/dev/null

# The replay ends with a PASS or a FAILED line; it is given 10 minutes.
out=""
i=0
while [ "$i" -lt 600 ]; do
    out=$("$adb" logcat -d -s 'ReactNativeJS:V' | grep 'SHIMMER-REPLAY' || true)
    case "$out" in *"SHIMMER-REPLAY PASS"* | *"SHIMMER-REPLAY FAILED"*) break ;; esac
    sleep 1
    i=$((i + 1))
done
echo "$out" | sed 's/.*SHIMMER-REPLAY /  /'
case "$out" in *"SHIMMER-REPLAY PASS"*) exit 0 ;; *) exit 1 ;; esac
