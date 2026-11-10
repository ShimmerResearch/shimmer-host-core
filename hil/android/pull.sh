#!/bin/sh
# Brings the Android HIL's report from the phone to hil/out/<time>-android/: report.json, in the
# Python HIL's format, and the run's log in logs/. HilTest wrote them to the Capture app's files;
# run-as reads them there, as the debug build allows. Reads only: it installs and starts nothing.
#
#     hil/android/pull.sh                     # the one phone adb sees
#     ANDROID_SERIAL=<serial> hil/android/pull.sh
set -eu
app=com.shimmerresearch.logandstream.capture
out="$(cd "$(dirname "$0")/.." && pwd)/out/$(date +%Y%m%d-%H%M%S)-android"
mkdir -p "$out/logs"
adb exec-out run-as "$app" cat files/hil/report.json > "$out/report.json"
adb exec-out run-as "$app" cat files/hil/log.txt > "$out/logs/android.log" || true
if ! grep -q '"schema": "shimmer-logandstream-hil-report/1"' "$out/report.json"; then
    echo "no report on the phone (has HilTest run with -e hilUnit?):" >&2
    cat "$out/report.json" >&2
    rm -rf "$out"
    exit 1
fi
grep -E '"(id|status)":' "$out/report.json" | paste - - | sed -E 's/^[[:space:]]*"id": "([^"]*)",[[:space:]]*"status": "([^"]*)",?/\2 \1/'
echo "report: $out/report.json"
