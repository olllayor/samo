<p align="center">
  <img src="mac/icon/samo.iconset/icon_128x128@2x.png" width="112" alt="">
</p>

<h1 align="center">samo</h1>

<p align="center">Hold a key, speak, let go. The text appears where your cursor is.<br>
Free voice dictation for macOS and Linux that runs on your own computer.</p>

<p align="center">
  <img src="docs/screens/panel-text.png" width="520" alt="The bar samo shows while you speak: the words heard so far, with a sound meter below">
</p>

- **Your voice stays with you.** Speech is recognized on your computer. samo has no account, and it never saves the audio. It asks whether it may share how much it is used and when it fails, and [sends nothing](docs/privacy.md#helping-to-make-samo-better) if you say no.
- **It works offline.** The first start downloads the models for your language, about 40 MB. After that, dictating needs no internet.
- **It is quick.** samo recognizes your speech while you talk, so a long dictation finishes about as fast as a short one.
- **It speaks more than 70 languages.** Switch on the ones you use, and samo hears which one you are speaking. [See the list](docs/using-samo.md#all-languages).

Speech recognition is done by [tinyasr](https://github.com/dkaraush/tinyasr). samo adds what makes it a dictation app: the key, the microphone, clean text, and putting that text into the app you are using.

samo is young (version 0.2.0). The Linux version has so far only been tested in virtual machines, so [reports](https://github.com/olllayor/samo/issues) from real computers are very welcome.

## Install

Download samo from the [newest release](https://github.com/olllayor/samo/releases/latest).

### On a Mac

You need macOS 14 or later and an Apple silicon Mac (M1 or newer).

1. Download the `.dmg` file, open it, and drag samo to Applications.
2. Open samo. macOS says it can't check it, because samo is not registered with Apple yet.
3. Go to System Settings, Privacy & Security, scroll down, and click **Open Anyway**. You do this only once. Apple [explains the steps and the risk](https://support.apple.com/en-us/102445).

samo then shows one page that asks for two permissions, downloads the language and lets you try a dictation.

### On Linux

You need Ubuntu 24.04 or later with GNOME, its standard desktop, on an Intel or AMD computer. Download the `.deb` file, then install it from the folder it is in:

```bash
sudo apt install ./samo_*_amd64.deb
```

Open samo from your apps once, and let it download the language.

### Build it yourself

You need [Rust](https://rustup.rs) 1.92 or later.

```bash
git clone https://github.com/olllayor/samo.git
cd samo
scripts/build-app.sh --run      # on a Mac, after xcode-select --install
scripts/build-deb.sh            # on Ubuntu, writes a package into dist/
```

[Contributing](CONTRIBUTING.md) lists what Ubuntu needs for this, and explains the rest.

## Use it

Click into any text field, then:

| | Mac | Linux |
| --- | --- | --- |
| Dictate | Hold Right Option (⌥), speak, let go | Hold Right Ctrl, speak, let go |
| Dictate without holding | Tap the key twice, tap once to finish | The same |
| Cancel | Escape. Undo is there for four seconds | The same |
| Paste the last dictation again | ⌃⌘V | Not yet |
| Change selected text by voice | Hold Shift and the key, say what to change | Not yet |

In English you can also say "new line", "new paragraph", or "scratch that" to take back the last sentence.

You can pick another key, add languages, and teach samo names in its window. [The guide](docs/using-samo.md) explains all of it, including what to do when something doesn't work.

<p align="center">
  <img src="docs/screens/home-light.png" width="640" alt="samo's window on the Mac, with how to dictate and the latest dictations">
</p>

## Learn more

| Page | What it tells you |
| --- | --- |
| [Using samo](docs/using-samo.md) | Every feature and setting, all languages, fixing problems, removing samo |
| [Privacy](docs/privacy.md) | What samo hears, reads, stores, downloads and sends, and the permissions it needs |
| [How samo works](docs/how-it-works.md) | The path from your voice to the text, and where to find each part in the code |
| [Contributing](CONTRIBUTING.md) | Building, testing and changing samo |
| [samo and Wispr Flow](docs/compared-with-wispr-flow.md) | Where each one is ahead, with sources |

## Help out

You don't have to write code. It helps a lot to know how samo does in your language, on your Linux computer, or in an app where the text does not arrive. [Open an issue](https://github.com/olllayor/samo/issues/new/choose) and tell us. If you do want to write code, start with [Contributing](CONTRIBUTING.md).

## License

samo is free software under the [GNU General Public License](LICENSE), version 3 or later. You may use, change and share it. If you give samo or a changed version to others, you have to offer them its source code under the same license. tinyasr and its language models have this license too, so it covers every app built with them.

Thanks to [tinyasr](https://github.com/dkaraush/tinyasr) for the speech recognition, to [YODAS](https://huggingface.co/datasets/espnet/yodas3), the speech most of its models learned from, to [kotib.ai](https://kotib.ai/) for its part in the Uzbek model, and to [Silero VAD](https://github.com/snakers4/silero-vad), which tells speech from silence.

The test recording `testdata/jfk.wav` is from John F. Kennedy's 1961 inaugural address and in the public domain. `testdata/names.wav` is a computer voice, made with `flite -voice rms`.
