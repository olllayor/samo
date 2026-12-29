# Making a release

For maintainers.

## The version number

It is in two places: `version` in `Cargo.toml` and `CFBundleShortVersionString` in `mac/Info.plist`. Both should be the same.

## The Mac installer

```bash
scripts/make-dmg.sh       # writes dist/samo-VERSION.dmg
```

It works on the kind of Mac you build it on. Build on an Apple silicon Mac for Apple silicon.

Without a certificate, macOS blocks the app on every other Mac until its user allows it in System Settings, Privacy & Security. To avoid that, join the Apple Developer Program, make a "Developer ID Application" certificate, and store a login for Apple's check once:

```bash
xcrun notarytool store-credentials samo
```

Then build with both:

```bash
SAMO_SIGN_IDENTITY="Developer ID Application: ..." SAMO_NOTARY_PROFILE=samo scripts/make-dmg.sh
```

We have not been able to try this path yet.

## The Linux package

```bash
scripts/build-deb.sh      # writes dist/samo_VERSION_ARCH.deb
```

It works on the Ubuntu release you build it on and on later ones, so build it on 24.04.

## Before you publish

- CI is green on `main`. Its run has both files under "Artifacts", built from exactly that commit, so you can publish those.
- Install both packages on a real computer and dictate into two or three apps.
- The source of exactly this version is public, under a tag such as `v0.1.0`. The license asks for that.
