#!/usr/bin/env bash
# Builds the app and packs it into dist/samo-VERSION.dmg.   usage: scripts/make-dmg.sh
#
# With SAMO_SIGN_IDENTITY (a "Developer ID Application" certificate) and SAMO_NOTARY_PROFILE (made with
# `xcrun notarytool store-credentials`), Apple checks the installer, and it opens on any Mac without a warning.
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/build-app.sh
version=$(plutil -extract CFBundleShortVersionString raw dist/samo.app/Contents/Info.plist)
dmg=dist/samo-$version.dmg

# dmgbuild places the icons without opening a Finder window
tools=target/dmg-tools
[ -x "$tools/bin/dmgbuild" ] || { python3 -m venv "$tools" && "$tools/bin/pip" install -q "dmgbuild==1.6.5"; }
rm -f "$dmg"
"$tools/bin/dmgbuild" -s mac/dmg-settings.py samo "$dmg"

if [ -n "${SAMO_SIGN_IDENTITY:-}" ]; then codesign --timestamp --sign "$SAMO_SIGN_IDENTITY" "$dmg"; fi
if [ -n "${SAMO_NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$dmg" --keychain-profile "$SAMO_NOTARY_PROFILE" --wait
  xcrun stapler staple "$dmg"
fi
echo "built $dmg"
