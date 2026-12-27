# samo

Voice dictation for the Mac that runs on the Mac. Hold a key, speak, let go, and the text appears where your cursor is. Audio stays on the machine and is never written to disk. The text of past dictations is kept for 30 days in a file only you can read, which Settings can change or switch off.

Speech recognition is [tinyasr](https://github.com/dkaraush/tinyasr): about 32 MB per language pack, 75 languages.

## Use it

```bash
scripts/build-app.sh --run
```

This needs macOS 14 or later, Rust 1.88 or later (`rustup`) and Xcode's Swift tools. On first start, one page takes you through the permissions, the language and a first dictation. The model is downloaded once. After that samo works offline.

| Do this | To |
| --- | --- |
| Hold Right Option (⌥), speak, let go | Write what you say |
| Tap it twice | Keep listening hands-free, one more tap ends it |
| Escape | Cancel, with an Undo for four seconds |
| ⌃⌘V | Paste the last dictation again |
| Select text, hold Shift and the key, say how to change it | Edit by voice (needs Apple Intelligence) |
| Say "new line", "new paragraph", "scratch that" | Break the line, take back the last sentence (English) |

## Make an installer

```bash
scripts/make-dmg.sh
```

This writes `dist/samo-<version>.dmg` for Apple silicon Macs. Without a certificate it is only for your own Mac: macOS blocks it when somebody downloads it, until they allow it in System Settings, Privacy & Security. For an installer that opens everywhere, you need the Apple Developer Program, a "Developer ID Application" certificate and a stored login for Apple's notary service:

```bash
xcrun notarytool store-credentials samo     # once
SAMO_SIGN_IDENTITY="Developer ID Application: ..." SAMO_NOTARY_PROFILE=samo scripts/make-dmg.sh
```

The icon is drawn by `mac/icon/draw.mjs`. After changing it, run `node mac/icon/render.cjs`.

## How it fits together

```
key held ─► microphone ─► speech core (Rust, own thread) ─► cleanup ─► paste into the active app
 Swift        Swift        live pass ─► preview panel       Rust        Swift
                           full pass ─► final text
```

Two recognizers hear the same audio. The live one is quick and feeds the preview. The full one decodes every finished sentence with its whole context while you are still talking, and its text is what gets pasted. When you let go, only the last sentence is left to do, so a five-minute dictation ends as fast as a short one.

| Where | What |
| --- | --- |
| `core/` | Speech core: engine thread, language choice, text cleanup, model catalog, C API |
| `cli/` | `samo transcribe file.wav`, the same core on a file |
| `mac/` | The menu bar app: key, microphone, panel, pasting, history, settings |
| `vendor/tinyasr/` | The recognizer, unmodified |

## Work on it

The core and the command line tool build and test on macOS and Linux:

```bash
scripts/fetch-models.sh en ru uz-Latn   # models for the tests, into models/
cargo test --release
cargo run --release -p samo-cli -- transcribe testdata/jfk.wav --lang en
```

`scripts/build-app.sh --test` also runs the Swift tests, which need the full Xcode.

`mac/.build/release/Samo --snapshots FOLDER` draws every screen into PNG files, with made-up content, to look at the design without clicking through it. The current ones are in `docs/screens/`. `--polish TEXT` tries the grammar repair on a text.

## License

GPL-3.0-or-later, because tinyasr and its models are. If you give samo to someone, they are entitled to its source.

`testdata/jfk.wav` is from John F. Kennedy's 1961 inaugural address, in the public domain.
