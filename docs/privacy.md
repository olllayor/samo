# Privacy

samo listens to your microphone and watches for a key, so you should know exactly what it does with that. Everything on this page can be checked in the code, and the file is named each time.

## In short

- Your voice is turned into text on your computer. The audio is never saved and never sent.
- samo uses the internet to download language models. If you say yes when it asks, it also sends one small message a day that says it was used.
- There is no account, no crash reports and no check for updates.

## The microphone

It is on only while you dictate. The sound stays in memory and is gone when the dictation is done.
Code: [`Recorder.swift`](../mac/Sources/Samo/Recorder.swift), [`recorder.rs`](../linux/app/src/recorder.rs)

## The internet

When you add a language, samo downloads its model from tinyasr's repository on GitHub, and checks that it is exactly the expected file. GitHub sees your IP address and which file you asked for, as with any download.
Code: [`ModelStore.swift`](../mac/Sources/Samo/ModelStore.swift), [`models.rs`](../linux/app/src/models.rs), addresses and checksums in [`catalog.rs`](../core/src/catalog.rs)

## Counting users

We would like to know how many people use samo. So it asks you once, on its Home page. Until you say yes, and if you say no, it sends nothing. You can change your answer in Settings, under Usage.

If you say yes, samo sends one message then, and later one on each day you dictate. It goes to [TelemetryDeck](https://telemetrydeck.com), a company that counts users for app makers. This is all that is in it:

- a random number, made when you said yes, so that the same copy of samo is not counted twice
- whether it is the first message or a later one
- the time
- samo's version
- the name and version of your system, such as macOS 15.2
- the name of our account at TelemetryDeck, and whether it is a test by a developer

It never has your words, your sound, your languages, or the apps you use. TelemetryDeck sees your IP address, as any server you connect to does. It says that it [scrambles the random number again](https://docs.telemetrydeck.com/articles/anonymization-how-it-works/) before storing it.

If you switch it off, samo sends nothing more and forgets the number. What was counted before stays counted, because nothing in it says that it was you.
Code: the message in [`usage.rs`](../core/src/usage.rs), sending it in [`Usage.swift`](../mac/Sources/Samo/Usage.swift) and [`usage.rs`](../linux/app/src/usage.rs)

## What is stored

| What | Mac | Linux |
| --- | --- | --- |
| Text of past dictations, for 30 days unless you choose otherwise, in a file only your user account can read | `~/Library/Application Support/samo/history.json` | `~/.local/share/samo/history.json` |
| Language models | `~/Library/Application Support/samo/models` | `~/.local/share/samo/models` |
| The random number and the last day that was counted, only if you said yes to counting | macOS preferences, `io.github.olllayor.samo` | `~/.local/share/samo/usage.json` |
| Settings, with your names and replacements | macOS preferences, `io.github.olllayor.samo` | `~/.config/samo/settings.json` |

These files are not encrypted. Other programs that run under your account can read them, as they can most of your files. If you dictate things that should not stay on disk, set "Keep dictations" to "Not at all".
Code: [`History.swift`](../mac/Sources/Samo/History.swift), [`Settings.swift`](../mac/Sources/Samo/Settings.swift), [`store.rs`](../linux/app/src/store.rs)

## The clipboard

samo puts the text in by pasting. It is on the clipboard for a moment, then samo gives back what was there before. On a Mac it marks the text as temporary, which clipboard managers can respect.
Code: [`Field.swift`](../mac/Sources/Samo/Field.swift), [`clipboard.rs`](../linux/app/src/clipboard.rs)

## On a Mac

samo asks for two permissions.

**Microphone**, to hear you.

**Accessibility**, to notice its key in other apps and to paste. This is a powerful permission: an app that has it can see every key press and read other windows. This is all samo does with it:

- It watches key presses and clicks to find its own key, Escape and ⌃⌘V. Of everything else it notes only the time, to know whether the cursor may have moved. ([`HotKey.swift`](../mac/Sources/Samo/HotKey.swift))
- It reads the text around the cursor, to get the space and the capital letter right. ([`Field.swift`](../mac/Sources/Samo/Field.swift))
- It reads the text in the window in front when you start to dictate, to find names. The text is used for that one dictation and not saved. Password fields are left out, and while one is active samo reads nothing. You can switch this off. ([`Screen.swift`](../mac/Sources/Samo/Screen.swift))
- After a dictation it looks at that one text field, for two minutes at most, to learn names you correct. Only the corrected words are saved. You can switch this off. ([`Corrections.swift`](../mac/Sources/Samo/Corrections.swift))

Grammar repair and changing text by voice use the language model that is part of macOS and runs on your Mac. ([`Polisher.swift`](../mac/Sources/Samo/Polisher.swift))

## On Linux

Wayland lets no app see keys pressed in another one, so samo has to read them from the system itself. The right to do that would let a program read everything you type. samo therefore gives it to one small helper, `samo-keys`, and not to the app.

The helper tells the app when samo's key, Escape or a mouse button was pressed, and that some other key was pressed, but never which one. The only keys it can press are Shift+Insert, which pastes. It works only for the user at the screen.

There is one limit you should know. Any program that runs under your account can start the helper too. It would learn the same few things, and could make the helper paste what is on the clipboard. It could not read what you type.
Code: [`linux/keys/src/main.rs`](../linux/keys/src/main.rs)

## If you find a mistake

If samo does something this page doesn't say, that is a bug. When it could harm people, please [report it privately](../SECURITY.md).
