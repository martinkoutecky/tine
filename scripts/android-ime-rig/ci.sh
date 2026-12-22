#!/usr/bin/env bash
# Runs on a booted emulator (android-ime-rig.yml): ci.sh APK_DIR OUT_DIR
# First the keyboard against a bare page, so that a rig fault is not read as a Tine fault, then Tine.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
apks="$1"
out="$2"
mkdir -p "$out"
trap 'adb logcat -d -v threadtime > "$out/last-logcat.txt" 2>&1 || true' EXIT
selftest=0
node "$here/run.mjs" --self-test --keyboard "$apks/keyboard.apk" --out "$out/self-test" || selftest=$?
args=(--apk "$apks/tine.apk" --keyboard "$apks/keyboard.apk" --out "$out" --editor "${RIG_EDITOR:-cm6}"
  --sequences "$here/${RIG_SEQUENCES:-sequences}.json")
if [ -n "${RIG_ONLY:-}" ]; then args+=(--only "$RIG_ONLY"); fi
if [ -n "${RIG_EXITS:-}" ]; then args+=(--exits "$RIG_EXITS"); fi
code=0
node "$here/run.mjs" "${args[@]}" || code=$?
[ "$selftest" = 0 ] || echo "the keyboard's own check on a bare page did not pass (exit $selftest)" >&2
[ "$code" != 0 ] || code="$selftest"
exit "$code"
