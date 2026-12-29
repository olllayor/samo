# Contributing

Thank you for helping. Reports, ideas and code are all welcome.

For a bug or an idea, [open an issue](https://github.com/olllayor/samo/issues/new/choose). For a security problem, see [Security](SECURITY.md). For a larger change, open an issue before you write the code, so that we can agree on it first.

[How samo works](docs/how-it-works.md) shows how the parts fit together. Reading it first will save you time.

## Start with the speech core

It builds on macOS and Linux and needs only [Rust](https://rustup.rs) 1.92 or later. No microphone, no permissions, no window:

```bash
scripts/fetch-models.sh en ru uz-Latn     # models for the tests, about 75 MB, into models/
cargo test --release
cargo run --release -p samo-cli -- transcribe testdata/jfk.wav --lang en
```

The last command prints what it hears in a recording. To use one of your own, convert it first:

```bash
ffmpeg -i mine.m4a -ar 16000 -ac 1 -c:a pcm_s16le mine.wav
```

`--vocab Nilufar,Samarkand` adds names to listen for, and `--realtime` plays the recording at normal speed and shows the live words too.

## Building the Mac app

You need macOS 14 or later and Apple's tools (`xcode-select --install`).

```bash
scripts/build-app.sh --run      # builds dist/samo.app and opens it
scripts/build-app.sh --test     # also runs the Swift tests, which need the full Xcode
```

macOS forgets the Accessibility permission each time you build, because the app is not signed with a certificate. You then have to remove samo from the list in System Settings and allow it again. If you have a certificate, even a free "Apple Development" one from Xcode, use it and the permission stays:

```bash
security find-identity -v -p codesigning      # shows your certificates
SAMO_SIGN_IDENTITY="Apple Development: ..." scripts/build-app.sh --run
```

Two commands help without clicking through the app:

```bash
dist/samo.app/Contents/MacOS/Samo --snapshots screens         # draws every screen into PNG files
dist/samo.app/Contents/MacOS/Samo --polish "me and him goes"  # tries the grammar repair
```

The Mac pictures in `docs/screens/` are made with the first one. If you change how the app looks, update them. Every pull request also gets fresh ones, under "Artifacts" on the page of its CI run.

## Building the Linux app

On Ubuntu 24.04 or later:

```bash
sudo apt install build-essential dpkg-dev libgtk-4-dev libadwaita-1-dev libpulse-dev
cargo test --release -p samo-linux -p samo-keys
scripts/build-deb.sh
sudo apt install --reinstall ./dist/samo_*.deb
```

The app has to be installed to work, because the package gives the helper the right to see the key. Quit a running samo before you start the new one.

## Common changes

**A rule about text**, such as a new filler word: `core/src/text.rs`. Add a test next to the others in that file.

**A new language or model**: when tinyasr has one, add it to `core/src/catalog.rs`. [The notes on our copy of tinyasr](vendor/tinyasr/VENDORED.md) say how to update it.

**A new setting on the Mac**: `Settings.swift` holds it and `SettingsView.swift` shows it. Give it a default, so that settings saved by older versions still load.

**The icon**: `mac/icon/draw.mjs` draws it. Then run `node mac/icon/render.cjs`, which needs Playwright.

## What we look for

- **Simple solutions.** Solve the problem at hand, and leave out options nobody asked for yet.
- **Privacy.** Audio never leaves the computer and is never saved. If your change reads, stores or sends anything new, say so in the pull request and update [Privacy](docs/privacy.md).
- **Plain words.** This goes for the app, the docs and the comments. Comments say why, not what.
- **The style around you.** The code is laid out by hand, so `cargo fmt` is switched off here. Lines have up to 120 characters.

In the pull request, say what you tried by hand and on which system. The tests can't press a real key or hear a real microphone.

## License of your work

samo is under the [GNU GPL, version 3 or later](LICENSE). When you contribute, you agree that your work is under the same license. You keep your copyright.
