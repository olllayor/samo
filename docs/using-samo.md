# Using samo

Click into a text field, hold the key, speak, let go. That is most of it. This page covers the rest.

- [Dictating](#dictating)
- [Names and words](#names-and-words)
- [Languages](#languages)
- [What samo tidies up](#what-samo-tidies-up)
- [Changing text by voice](#changing-text-by-voice)
- [Past dictations](#past-dictations)
- [When something doesn't work](#when-something-doesnt-work)
- [Removing samo](#removing-samo)
- [What the Linux version can't do yet](#what-the-linux-version-cant-do-yet)

## Dictating

The key is **Right Option** on a Mac and **Right Ctrl** on Linux. You can pick another one in Settings.

**Hold it** while you speak. Wait for the short tone or for the meter to move: from then on samo hears you. When you let go, the text goes in at the cursor.

**Tap it twice** to dictate with your hands free. Tap once more to finish, or click the check mark in the bar.

**Press Escape** to cancel. If you change your mind, click Undo within four seconds.

If you press another key while you hold samo's key, samo takes it for a keyboard shortcut and stops listening.

### The bar

While you speak, a small bar shows what samo has heard. Words in grey can still change. The final text can differ a little from the bar, because samo goes over each sentence again with all of it in view.

On a Mac you can drag the bar to any edge of the screen while you dictate, and it stays there. On Linux, Settings lets you choose between the top and the bottom.

## Names and words

samo can't know how your friends and products are spelled. You can teach it on the **Words** page:

- **Names and terms** are words samo listens for, such as "Nilufar" or "tinyasr".
- **Replacements** write one thing when you say another. Say "my address" and get the whole address.

On a Mac, samo also learns by itself:

- **From the window you are writing in.** While you begin to speak, samo reads the text in that window and listens for the names in it. A reply to Nilufar then spells Nilufar right.
- **From your corrections.** When you fix a name in a text you just dictated, samo remembers it, and shows an Undo for four seconds. It learns only words that sound like what it had written and that are not in the Mac's dictionaries. So it learns names, but not "their" for "there".

Both work only in apps that tell macOS what is in their windows. Most do. Some apps built on web technology don't, and there samo writes what it hears. You can switch each of them off in Settings.

## Languages

Add the languages you speak in Settings. When there are several, samo listens for a moment, decides which one you are speaking, and stays with it until the dictation ends. It can't follow a change of language within one dictation. The fewer languages are switched on, the more often it is right.

Uzbek is an exception: "Uzbek (Latin, mixed with Russian)" is made for speech that mixes the two.

If you clearly speak a language that is not switched on, twice, samo offers to add it. You can go on dictating while a new language downloads.

### All languages

Afrikaans, Albanian, Amharic, Arabic (Egypt, Levantine, Gulf, Iraq, Morocco, Algeria, Tunisia, Libya, Sudan, Yemen, Mauritania), Armenian, Assamese, Azerbaijani, Bashkir, Belarusian, Bengali, Bosnian, Bulgarian, Burmese, Cantonese, Chinese (Simplified, Traditional), Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French, Georgian, German, Greek, Gujarati, Hebrew, Hindi (Devanagari only), Hungarian, Icelandic, Indonesian, Italian, Japanese (Hiragana, Katakana), Kannada, Kazakh, Khmer, Korean, Kurdish (Kurmanji, Sorani), Kyrgyz, Lao, Latvian, Lithuanian, Macedonian, Malay, Malayalam, Marathi (Devanagari only), Mongolian, Norwegian (Bokmål, Nynorsk), Odia, Persian, Polish, Portuguese, Punjabi, Romanian, Russian, Serbian (Cyrillic, Latin), Sinhala, Slovak, Slovenian, Spanish, Swedish, Tajik, Tamil, Tatar, Telugu, Thai, Turkish, Turkmen, Ukrainian, Urdu, Uzbek (Latin, Latin, mixed with Russian, Cyrillic), Vietnamese.

How good each one is differs. tinyasr publishes [its measurements](https://github.com/dkaraush/tinyasr#readme) for every language.

## What samo tidies up

| What | Where | Can be switched off |
| --- | --- | --- |
| Adds the space the text needs, and in English drops the capital letter in the middle of a sentence | Mac. On Linux only when you go on right behind your last dictation | No |
| Leaves out "um", and words doubled by accident ("the the") | English | Yes |
| Follows "new line", "new paragraph" and "scratch that", said with a short pause before and after | English | Yes |
| Leaves out the last full stop in chat apps: Messages, Slack, Telegram, WhatsApp, Discord, Signal, Teams, Messenger | Mac | Yes |
| Repairs grammar and false starts | Mac with Apple Intelligence | Off unless you switch it on |

These are fixed rules, except for the last one, which uses the language model built into macOS. If that model's text strays from what you said, samo keeps your words.

## Changing text by voice

This needs a Mac with macOS 26 or later and Apple Intelligence switched on.

Select some text, hold **Shift and samo's key**, and say what to do with it, such as "make this shorter" or "translate this into Russian". The new text replaces the selection.

## Past dictations

The Home page lists what you dictated, so nothing is lost when a text lands in the wrong place. You can copy each one or delete it, and on a Mac you can search. samo keeps the text for 30 days. In Settings you can choose one day, a year or not at all.

On a Mac, ⌃⌘V pastes the last dictation again.

## When something doesn't work

### On a Mac

**The key does nothing.** Look at samo's Home page, which says what is missing. Most often it is the Accessibility permission, which lets samo notice the key and paste. You find it in System Settings, Privacy & Security, Accessibility.

**The permission is on, but the key still does nothing.** This happens after you build samo again, because macOS takes the new build for a different app. Remove samo from the Accessibility list with the minus button, then allow it again. [Contributing](../CONTRIBUTING.md#building-the-mac-app) tells you how to avoid this.

**The Fn key also opens the emoji picker.** In System Settings, Keyboard, set "Press 🌐 key to" to "Do Nothing".

**macOS doesn't let you open samo.** This happens with a copy built on another Mac, because Apple has not checked it. If you trust where it came from, try to open it once, then go to System Settings, Privacy & Security, and click Open Anyway. Apple [explains the steps and the risk](https://support.apple.com/en-us/102445).

**You see "A password field is active. Copied instead."** samo does not paste while a password field is in use. Your text is on the clipboard, so paste it where you want it.

### On Linux

**samo says it can't see its key.** Install samo from its `.deb` package. The package sets up the small helper that watches the key, and running samo straight from the build folder doesn't.

**You can't find samo after closing its window.** It keeps running, and GNOME has no place to show that. Open samo again to see its window. You quit it from the menu there.

**The wrong microphone is used.** samo takes the one chosen in the system's sound settings.

**The key does something in the app too.** On Linux, the app in front also sees the key. Pick one in Settings that does nothing on its own there.

**What you had copied is gone.** samo borrows the clipboard to put in the text, then gives back text, formatted text, pictures and files. Other formats, such as spreadsheet cells, come back as plain text or not at all.

### On both

**samo picks the wrong language.** Switch off the ones you don't need, and begin with a longer sentence.

**A name is always wrong.** Add it under Words. If that is not enough, add a replacement from what samo writes to what you want.

Still stuck? [Open an issue](https://github.com/olllayor/samo/issues/new/choose).

## Removing samo

On a Mac, switch off "Open samo at login" if you had it on, quit samo from the menu bar, and move it to the Trash. This deletes its settings, models and past dictations:

```bash
rm -r ~/Library/"Application Support"/samo
defaults delete io.github.olllayor.samo
```

On Linux:

```bash
sudo apt remove samo
rm -r ~/.local/share/samo ~/.config/samo
rm -f ~/.config/autostart/io.github.olllayor.samo.desktop
```

## What the Linux version can't do yet

- Read names from the window you are writing in
- Learn from your corrections
- Leave out the last full stop in chat apps
- Repair grammar, or change text by voice
- Paste the last dictation again with a shortcut
- Search past dictations
- Choose a microphone in samo itself
- Drag the bar
