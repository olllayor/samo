# samo

Voice dictation for the Mac and for Linux that runs on your computer. Hold a key, speak, let go, and the text appears where your cursor is. Audio stays on the machine and is never written to disk. The text of past dictations is kept for 30 days in a file only you can read, which Settings can change or switch off.

Speech recognition is [tinyasr](https://github.com/dkaraush/tinyasr): about 32 MB per language pack, 75 languages.

## Use it on Linux

It is made for Ubuntu 24.04 and later with GNOME. Build the package and install it:

```bash
sudo apt install build-essential dpkg-dev libgtk-4-dev libadwaita-1-dev libpulse-dev   # and Rust 1.88 or later
scripts/build-deb.sh
sudo apt install ./dist/samo_*.deb
```

Open samo once, let it download the language model, then hold Right Ctrl and speak. It works in Wayland and X11 apps. samo has no icon in the top bar: open it again to see its window, and quit it from the menu there.

Hands-free, cancelling with an Undo, your own words, several languages and the history work as on the Mac. Not there yet: reading names from the screen, learning from corrections, editing by voice, pasting the last dictation again, choosing a microphone in samo (it takes the one from the system settings) and dragging the bar. Escape and the key itself also reach the app in front. The clipboard comes back after a dictation when it holds text, formatted text, a picture or files, but not other formats such as spreadsheet cells, which come back as text or not at all.

**What it may see.** Wayland lets no app see keys pressed in another one, so samo has to read them from the kernel. Only a small helper has the right to do that, `samo-keys`. It tells the app when samo's key, Escape, a mouse button or some other key was pressed, never which other key. The app itself, and your other apps, get no access to the keyboard.

## Use it on the Mac

```bash
scripts/build-app.sh --run
```

This needs macOS 14 or later, Rust 1.88 or later (`rustup`) and Xcode's Swift tools. On first start, one page takes you through the permissions, the language and a first dictation. The model is downloaded once. After that samo works offline.

| Do this | To |
| --- | --- |
| Hold Right Option (⌥), speak, let go | Write what you say |
| Tap it twice | Keep listening hands-free, one more tap ends it |
| Correct a name samo got wrong | samo learns it, with an Undo for four seconds |
| Drag the bar | Move it to any edge of the screen, where it stays |
| Escape | Cancel, with an Undo for four seconds |
| ⌃⌘V | Paste the last dictation again |
| Select text, hold Shift and the key, say how to change it | Edit by voice (needs Apple Intelligence) |
| Say "new line", "new paragraph", "scratch that" | Break the line, take back the last sentence (English) |

### Names

While you begin to speak, samo reads the text in the window in front and listens for the names in it. So a reply to Nilufar spells Nilufar right. The text is used for that one dictation, stays on the Mac and is not saved.

When you correct a word in a dictation, samo compares it with what it had written. It learns the new word if it sounds similar and is not in the dictionaries of macOS, so names are learned and "their" for "there" is not. Learned names are on the Words page, where you can remove them. For two minutes or until your next dictation, samo looks at that one text field to notice this.

Both need an app that tells macOS what is in its window. Most Mac apps do. Some built on web technology do not, and there samo simply writes what it hears. In Settings you can switch off each of them.

In chat apps (Messages, Slack, Telegram, WhatsApp, Discord, Signal, Teams, Messenger) samo leaves out the last full stop.

### Languages

With several languages switched on, samo hears which one you speak, once for each dictation. When two dictations were clearly in a language that is switched off, samo offers to add it: once in the panel, and on the home page until you answer. This works before that language is downloaded, because the small model that tells languages apart comes with samo and knows nearly all of them. It needs about four seconds of speech to be sure. While a new language downloads, you can go on dictating in the others.

## Make an installer for the Mac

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
| `linux/app/` | The Linux app: window, bar, microphone, pasting |
| `linux/keys/` | The helper that watches the key and presses paste |
| `mac/` | The menu bar app: key, microphone, panel, pasting, history, settings |
| `vendor/tinyasr/` | The recognizer, with one method added ([details](vendor/tinyasr/VENDORED.md)) |

## Work on it

The core and the command line tool build and test on macOS and Linux:

```bash
scripts/fetch-models.sh en ru uz-Latn   # models for the tests, into models/
cargo test --release
cargo run --release -p samo-cli -- transcribe testdata/jfk.wav --lang en
```

`cargo test -p samo-linux` runs the tests of the Linux app, which need the libraries above.

`scripts/build-app.sh --test` also runs the Swift tests, which need the full Xcode.

`mac/.build/release/Samo --snapshots FOLDER` draws every screen into PNG files, with made-up content, to look at the design without clicking through it. The current ones are in `docs/screens/`. `--polish TEXT` tries the grammar repair on a text.

## License

GPL-3.0-or-later, because tinyasr and its models are. If you give samo to someone, they are entitled to its source.

`testdata/jfk.wav` is from John F. Kennedy's 1961 inaugural address, in the public domain. `testdata/names.wav` is a synthetic voice (`flite -voice rms`).
