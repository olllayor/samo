# How samo works

This page is for people who want to read or change the code. It starts with the idea and ends with where to find each part.

## The idea

samo is two programs in one. The **app** knows about your computer: keys, microphone, windows, the clipboard. The **speech core** knows about speech: sound goes in, clean text comes out. The core knows nothing about windows, and the app knows nothing about models.

That is why there are two apps, one for the Mac in Swift and one for Linux in Rust, but only one core.

```
                app                       speech core                     app

 key held ─► microphone ─► sound ─► live recognizer ──────► words for the bar
                                └─► full recognizer ─┐
 key up   ──────────────────────────► last sentence ─┴─► cleanup ─► text ─► paste
```

## One dictation, step by step

1. **The key goes down.** The app starts the microphone and tells the core that a dictation begins. On a Mac it also reads the window in front and passes its text to the core, which listens for the names in it.
2. **You speak.** The app sends the sound to the core in small pieces. If several languages are switched on, the core first waits until it has heard enough to tell which one it is, about 2.5 seconds of speech.
3. **Two recognizers hear the same sound.** The live one is quick, sometimes wrong, and feeds the bar. The full one waits for the end of each sentence and decodes it with everything before and after in view. Its text is what you get.
4. **The key goes up.** The full recognizer has already done every sentence but the last, so only that one is left. This is why the wait does not grow with the length of the dictation.
5. **Cleanup.** Plain rules remove "um", follow spoken commands and apply your replacements.
6. **The text goes in.** It is fitted to what is around the cursor and pasted, and the old clipboard comes back.

## How app and core talk

The core runs on a thread of its own. The app sends it commands (`configure`, `start`, `push`, `screen`, `finish`, `cancel`) and never waits. The core answers with events, such as `Partial` with words for the bar, and `Final` with the finished text. Each dictation has a number, so that a late answer to an old one is ignored.

The Linux app uses the core as a Rust library. The Mac app uses it through C functions, with settings and events as JSON. Those are described in [`samo.h`](../mac/Sources/CSamo/include/samo.h).

If a model is missing, the core does not download it. It says which one (`Missing`), the app downloads the file, and the core checks it and unpacks it. So the core never uses the network. It is the same with usage statistics: the core counts and writes the messages, and the app sends them unless the user turned that off.

## Where things are

| Folder | What is in it |
| --- | --- |
| `core/` | The speech core |
| `cli/` | A command line tool that runs the core on a recording |
| `mac/` | The Mac app |
| `linux/app/` | The Linux app |
| `linux/keys/` | The Linux helper that watches the key |
| `linux/package/` | What the `.deb` package installs besides the programs |
| `vendor/tinyasr/` | A copy of the recognizer, with [small changes](../vendor/tinyasr/VENDORED.md) |
| `scripts/` | Building the apps, downloading models for the tests |
| `testdata/` | Two short recordings |
| `docs/screens/` | Pictures of every screen |

### The speech core

| File in `core/src/` | What it does |
| --- | --- |
| `engine.rs` | The thread, the two recognizers, choosing the language. Start here |
| `text.rs` | All rules about text: fillers, commands, replacements, fitting, corrections |
| `usage.rs` | Counting use and trouble, and the messages about it |
| `catalog.rs` | Every model with its languages, address and checksum |
| `ffi.rs` | The C functions for the Mac app |

### The apps

Both apps have the same parts. `DictationController` and `controller.rs` tie them together, so read those first.

| Part | Mac, in `mac/Sources/Samo/` | Linux, in `linux/app/src/` |
| --- | --- | --- |
| The dictation from key to text | `DictationController.swift` | `controller.rs` |
| The key, holding and double tap | `HotKey.swift` | `keys.rs`, and the helper in `linux/keys/` |
| Microphone | `Recorder.swift` | `recorder.rs` |
| The bar (called panel in the Mac code) | `Panel.swift` | `bar.rs` |
| Pasting | `Field.swift` | `clipboard.rs`, and the helper |
| Downloads | `ModelStore.swift` | `models.rs` |
| Sending the counts, noticing freezes | `Usage.swift` | `usage.rs` |
| Settings and past dictations | `Settings.swift`, `History.swift` | `store.rs` |
| The window | `MainView.swift`, `SettingsView.swift` | `window.rs` |
| Connection to the core | `SpeechEngine.swift` | direct |
| Names from the window | `Screen.swift` | not yet |
| Learning corrections | `Corrections.swift` | not yet |
| Apple's language model | `Polisher.swift` | not yet |

## Decisions that may surprise you

**samo pastes instead of typing.** Pasting works in nearly every app and is instant for long text. The price is that samo has to borrow the clipboard.

**The Linux bar is an X11 window, on Wayland too.** GNOME gives Wayland apps no way to place a window at the edge of the screen without taking the focus from the app you write in. X11 windows can still do it.

**The Linux helper is a separate program.** Reading the keyboard is a dangerous right. A small program that has it is easier to check than a whole app. [Privacy](privacy.md#on-linux) has the details.

**The Mac app makes a new bar for every dictation.** When a full screen app closes, macOS removes an existing bar from the other full screen apps and doesn't bring it back.

**The recognizer is copied into this repository.** Its own repository holds more than 1 GB of models, and the published package lacks a feature samo needs.
