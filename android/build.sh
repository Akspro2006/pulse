#!/bin/sh
# Builds pulse.apk with the Android SDK's own tools (no Gradle). Run from this folder.
set -e
SDK="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
BT="$SDK/build-tools/36.0.0"
JAR="$SDK/platforms/android-34/android.jar"
rm -rf out && mkdir -p out/gen out/classes out/dex
"$BT/aapt2" compile --dir res -o out/res.zip
"$BT/aapt2" link -I "$JAR" --manifest AndroidManifest.xml -o out/base.apk --java out/gen out/res.zip --min-sdk-version 26 --target-sdk-version 34
javac -encoding UTF-8 -source 11 -target 11 -Xlint:-options -classpath "$JAR" -d out/classes src/app/pulse/remote/*.java out/gen/app/pulse/remote/R.java
cmd //c "$BT/d8.bat" --release --min-api 26 --lib "$JAR" --output out/dex $(find out/classes -name '*.class')
cp out/base.apk out/unsigned.apk
(cd out/dex && jar uf ../unsigned.apk classes.dex)
"$BT/zipalign" -f -p 4 out/unsigned.apk out/aligned.apk
cmd //c "$BT/apksigner.bat" sign --ks "$USERPROFILE/.android/debug.keystore" --ks-pass pass:android --key-pass pass:android --out pulse.apk out/aligned.apk
echo built pulse.apk
