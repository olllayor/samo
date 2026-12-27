# samo

Voice dictation for the Mac that runs on the Mac. Hold a key, speak, let go, and the text appears where your cursor is. Audio stays on the machine and is never written to disk.

Speech recognition is [tinyasr](https://github.com/dkaraush/tinyasr): about 32 MB per language pack, 75 languages.

## Use it

```bash
scripts/build-app.sh --run
```

This needs macOS 14 or later, Rust 1.88 or later (`rustup`) and Xcode's Swift tools. On first start, samo asks for the microphone and Accessibility permissions and downloads the model for your language. After that it works offline.

- Hold Right Option (⌥), speak, let go.
- Tap it twice to record hands-free, once more to stop.
- Escape cancels.

Settings has the key, the languages, names to listen for, and replacements ("my address" to your address).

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
| `mac/` | The menu bar app: key, microphone, panel, pasting, settings |
| `vendor/tinyasr/` | The recognizer, unmodified |

## Work on it

The core and the command line tool build and test on macOS and Linux:

```bash
scripts/fetch-models.sh en ru uz-Latn   # models for the tests, into models/
cargo test --release
cargo run --release -p samo-cli -- transcribe testdata/jfk.wav --lang en
```

`scripts/build-app.sh --test` also runs the Swift tests, which need the full Xcode.

## License

GPL-3.0-or-later, because tinyasr and its models are. If you give samo to someone, they are entitled to its source.

`testdata/jfk.wav` is from John F. Kennedy's 1961 inaugural address, in the public domain.
