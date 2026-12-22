#!/usr/bin/env bash
# Builds the test keyboard APK with the SDK command-line tools alone (no Gradle): build.sh OUT.apk
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="$(realpath -m "$1")"
sdk="${ANDROID_SDK_ROOT:?}"
tools="${RIG_BUILD_TOOLS:-$sdk/build-tools/35.0.0}"
jar="${RIG_ANDROID_JAR:-$sdk/platforms/android-35/android.jar}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/classes" "$work/dex" "$(dirname "$out")"
"$tools/aapt2" compile --dir "$here/res" -o "$work/res.zip"
"$tools/aapt2" link -I "$jar" --manifest "$here/AndroidManifest.xml" -o "$work/base.apk" "$work/res.zip"
javac -Xlint:-options -source 11 -target 11 -classpath "$jar" -d "$work/classes" "$here"/src/page/tine/imerig/*.java
find "$work/classes" -name '*.class' -print0 | xargs -0 "$tools/d8" --min-api 29 --lib "$jar" --output "$work/dex"
(cd "$work/dex" && jar uf ../base.apk classes.dex)
"$tools/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
keytool -genkeypair -keystore "$work/key.jks" -storepass android -keypass android -alias rig \
  -dname CN=tine-ime-rig -keyalg RSA -validity 3650 2>/dev/null
"$tools/apksigner" sign --ks "$work/key.jks" --ks-pass pass:android --out "$out" "$work/aligned.apk"
echo "built $out"
