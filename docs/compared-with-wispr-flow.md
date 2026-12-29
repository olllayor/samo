# samo compared with Wispr Flow

[Wispr Flow](https://wisprflow.ai) is a commercial dictation app. This page says where we think each one is ahead, and samo is not ahead everywhere.

Checked on 27 December 2026. What Wispr Flow does comes from its own help pages and blog, linked below. We have not run Wispr Flow, so nothing here is a side-by-side test. samo's numbers were measured on an M2 Mac, and its column describes the Mac app.

"Design" in the last column means a judgment that somebody using both should confirm.

| Part | Wispr Flow | samo | Who is ahead |
| --- | --- | --- | --- |
| Wait after speaking | Aims for text within 700 ms ([blog](https://wisprflow.ai/post/technical-challenges), 2025), network included | Recognition takes about 50 ms for an 11 s recording. The recording adds 80 to 180 ms by design. samo times the way from letting go to the moment it pastes, and shows it on its home screen, but we have no figure from real use yet | samo, on paper |
| Offline | We found no offline dictation in its help pages | Works offline after one download | samo |
| Long dictation | Stops at 20 minutes ([help](https://docs.wisprflow.ai/articles/6391241694-use-flow-hands-free)) | No limit set. Tested with 2.3 minutes of audio | samo |
| Seeing your words | Bar shows that it records | Live text, words that may still change are dimmer | samo (design) |
| On screen when idle | Bar always shown by default, can be hidden | Nothing | samo (design) |
| Moving the bar | Drag to the left or right edge | Drag to any edge, and it stays there | Even |
| Knowing when to speak | Start sound | Start sound and meter follow the first real audio, not the key press | samo (design) |
| Setup | Needs an account | One page, no account, ends in a real dictation | samo (design) |
| Cancel, undo, paste last | Yes | Yes | Even |
| History with search | Yes, on the device; failed ones can be retried from audio | Yes, text only, for as long as you choose | Even |
| Fits text around the cursor | Yes, and uses names from the screen | Spaces, capital and full stop, names from the window in front, no last full stop in chat apps. Does not change the wording to suit the app | Wispr Flow for tone |
| Learns from corrections | Yes ([help](https://docs.wisprflow.ai/articles/4052411709-teach-flow-your-words-with-the-dictionary)) | Names and terms, on this Mac, with an Undo right after | Open |
| Fillers and corrections | A language model removes fillers and fixes grammar by default, and can reword | Fixed rules remove "um", doubled words and "scratch that", English only. Never rewords unless asked | Wispr Flow for polish, samo for exact words |
| Grammar repair | On by default | Optional, macOS's own model, 0.5 s. In our one test it left "the tests they fail" as it was | Wispr Flow |
| Editing by voice | Paid plans | Built, needs Apple Intelligence, not tried yet | Open |
| Accuracy | No comparable figure | tinyasr reports 7.8% wrong words in English (FLEURS) | Unknown |
| Languages | Says 100+ | 73, some in several scripts or dialects | Wispr Flow |
| Memory | Recommends 8 GB of RAM. We have no figure for what it uses | 94 MB measured | Unknown |
| Disk | About 500 MB free ([help](https://docs.wisprflow.ai/articles/1036674442-supported-devices-and-system-requirements)) | 3.2 MB app, 81 MB models for two language packs | samo |
| Other devices | Windows, Linux, iPhone, iPad, Android | Mac, and Linux with [fewer features](using-samo.md#what-the-linux-version-cant-do-yet) | Wispr Flow |

Wispr Flow is a trademark of its owner. samo has no connection to it.

Sources: [hands-free](https://docs.wisprflow.ai/articles/6391241694-use-flow-hands-free), [Auto Cleanup](https://docs.wisprflow.ai/articles/4283510616-auto-cleanup-control-how-much-flow-edits-your-dictation-beta), [Context Awareness](https://docs.wisprflow.ai/articles/4678293671-feature-context-awareness), [Flow Bar](https://docs.wisprflow.ai/articles/1790396454-move-and-dock-the-flow-bar-on-desktop), [pasting](https://docs.wisprflow.ai/articles/7971211038-fix-text-not-pasting-after-dictation), [Command Mode](https://docs.wisprflow.ai/articles/4816967992-how-to-use-command-mode), [app overview](https://docs.wisprflow.ai/articles/5096240724-navigating-the-wispr-flow-app-desktop-ios-and-android), [features](https://wisprflow.ai/features).
