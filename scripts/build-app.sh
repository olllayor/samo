#!/usr/bin/env bash
# Builds dist/samo.app for this Mac.   usage: scripts/build-app.sh [--test] [--run]
#
# macOS ties the Accessibility permission to the app's signature. An ad-hoc signature changes with every build, so
# after a rebuild the permission has to be given again. With an Apple Development or other certificate it stays:
#   SAMO_SIGN_IDENTITY="Apple Development: ..." scripts/build-app.sh     (list them: security find-identity -v -p codesigning)
set -euo pipefail
cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --release -p samo-core
# SwiftPM does not notice a changed Rust library, so make it link again
rm -f mac/.build/release/Samo
for arg in "$@"; do
  if [ "$arg" = --test ]; then swift test --package-path mac -Xlinker "-L$PWD/target/release"; fi
done
swift build --package-path mac -c release -Xlinker "-L$PWD/target/release"

app=dist/samo.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp mac/Info.plist "$app/Contents/Info.plist"
cp mac/.build/release/Samo "$app/Contents/MacOS/Samo"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
scripts/licenses.py "$(rustc -vV | sed -n 's/^host: //p')" samo-core > "$app/Contents/Resources/Libraries.txt"
iconutil --convert icns --output "$app/Contents/Resources/samo.icns" mac/icon/samo.iconset
plutil -replace CFBundleVersion -string "$(git rev-list --count HEAD)" "$app/Contents/Info.plist"
sign=(--sign -)
# Apple only notarizes signatures with a timestamp
if [ -n "${SAMO_SIGN_IDENTITY:-}" ]; then sign=(--timestamp --sign "$SAMO_SIGN_IDENTITY"); fi
codesign --force --options runtime --entitlements mac/samo.entitlements "${sign[@]}" "$app"
echo "built $app"
for arg in "$@"; do
  if [ "$arg" = --run ]; then open "$app"; fi
done
