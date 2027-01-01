<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset=".github/assets/logo-light.svg">
  <img src=".github/assets/logo-dark.svg" width="420" alt="Nuvigo">
</picture>

**The media centre for learning languages from what you watch.**<br>
Japanese, Chinese, English, French, German and Spanish. Point at a word in the subtitles to look it up, turn it into an Anki card with one key, and have what you watch logged in NihongoTracker and AniList.

[![Download](https://img.shields.io/badge/Download-FF5468?style=for-the-badge)](#install)
[![All settings](https://img.shields.io/badge/All_settings-1D1836?style=for-the-badge)](assets/default-config.toml)

[![Version](https://img.shields.io/github/v/release/delfostdev/nuvigo?style=flat-square&label=version&labelColor=1D1836&color=FF5468)](https://github.com/delfostdev/nuvigo/releases)
[![Linux, Windows, macOS](https://img.shields.io/badge/Linux_%C2%B7_Windows_%C2%B7_macOS-1D1836?style=flat-square)](#install)
[![Android, iPhone, iPad](https://img.shields.io/badge/Android_%C2%B7_iPhone_%C2%B7_iPad-1D1836?style=flat-square)](#on-phones)
[![Samsung, LG, Android TV, Fire TV](https://img.shields.io/badge/Samsung_%C2%B7_LG_%C2%B7_Android_TV_%C2%B7_Fire_TV-1D1836?style=flat-square)](#on-a-samsung-tv)

**On your phone or Android TV, get it with**

<a href="https://delfostdev.github.io/nuvigo/obtainium/"><img src=".github/assets/badges/obtainium.png" height="40" alt="Get it on Obtainium"></a>
<a href="https://komistore.app/app/?repo=delfostdev/nuvigo"><img src=".github/assets/badges/komi-store.png" height="40" alt="Get it on Komi Store"></a>
<a href="https://altstore.io/source/github.com/delfostdev/nuvigo/releases/download/phones/altstore.json"><img src=".github/assets/badges/altstore.png" height="40" alt="Download on AltStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#sidestore"><img src=".github/assets/badges/sidestore.png" height="40" alt="Add to SideStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#feather"><img src=".github/assets/badges/feather.png" height="40" alt="Add to Feather"></a>

<br>

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset=".github/assets/popup.jpg">
  <img src=".github/assets/demo.webp" width="880" alt="A short video. The pointer rests on a word of the Japanese subtitle, and a popup shows its reading and meaning. One click makes an Anki card. Then the translation, the list of all lines, and the settings next to the video">
</picture>

</div>

Nuvigo is [Nuvio](https://github.com/NuvioMedia/NuvioDesktop) with a player for learners. Your account, addons and library work in it as you know them, and everything below is there when a video opens.

## What it does

### Looks words up

Rest the pointer on a subtitle to see the word under it, in any form: *went* finds *go*, *ging … aus* finds *ausgehen*, and 食べられなかった finds 食べる. For Japanese there are pitch accents and kanji, too. It reads [Yomitan](https://yomitan.wiki) dictionaries, looks up words inside definitions, and plays recordings of them.

<p>
  <img src=".github/assets/de.jpg" width="32%" alt="A German subtitle. The popup for vergossen leads to vergießen">
  <img src=".github/assets/fr.jpg" width="32%" alt="A French subtitle. The popup for souvienne leads to souvenir, to remember">
  <img src=".github/assets/zh.jpg" width="32%" alt="A Chinese subtitle. The popup shows 寻找 with its pinyin and meaning">
</p>

### Reads text in the picture (computers only)

For subtitles that are part of the video, and for signs and letters. Press `Ctrl+O` or the button in the player, mark the place, and the text opens in the popup, where every word can be looked up. This is in the versions for Windows, macOS and Linux, and not in those for TVs and phones.

| Language you learn | Read by |
| --- | --- |
| Japanese, in rows and in columns | [MeikiOCR](https://github.com/rtr46/meikiocr) |
| Chinese, simplified and traditional | [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) (PP-OCRv6) |
| English, French, German, Spanish | PaddleOCR (PP-OCRv6) |

It reads these six languages and no others. Both are small and run on your computer, without a graphics card and without sending anything away. The one for your language is downloaded when you use it for the first time, 46 MB for Japanese and 31 MB for the others.

### Makes Anki cards

`Ctrl+D` sends the word to [AnkiConnect](https://ankiweb.net/shared/info/2055492159), with the sentence, its audio, a picture or a clip of the scene, and the definitions you ticked. The markers are the ones you know from Yomitan. A tag like `anime::{show}` files each card under the show it is from, and a show keeps the tag that it already has in Anki.

### Shows two subtitles

The second one appears when you point at its place, or always, or when paused. Both can be blurred, moved and restyled. Words can be looked up in whichever of the two is in the language you learn. Any subtitle works, the ones of your addons too. `Ctrl+E` lists every line, to search and to jump.

<img src=".github/assets/list.jpg" alt="Two subtitles in the player, with the list of lines next to the video">

### Remembers your stream

The stream you used last is on top of the list, for the same video and for the next episode, so one more click goes on. Streams are looked for as soon as you open a film or series, so the list is mostly there before you ask for it.

### Logs to NihongoTracker and AniList

Connect your account once, and what you watch is logged by itself.

- **[NihongoTracker](https://nihongotracker.app)** gets the minutes you really watched, without pauses, or the length of the episode if you prefer that. It is there while you learn Japanese, and by default only counts videos with Japanese sound.
- **[AniList](https://anilist.co)** gets each anime episode you finish. It only ever adds to your list.

An episode is logged when its outro starts, or at 90 % if nobody knows where that is, and you can change both. If you want one, a button in the player logs what you have watched so far, or the whole episode. Both are in the app's settings under *Tracking*, and work on TVs and phones, too. If your NihongoTracker account imports your AniList, connect only one of them here, or episodes count twice.

<img src=".github/assets/tracking.jpg" alt="The page Tracking in the settings, with AniList connected and NihongoTracker switched on below it">

### Recommends what to watch

If you learn Japanese, the home can have rows of titles that fit your level and what you have watched, and one for each difficulty, from [Jiten](https://jiten.moe) and [NihongoTracker](https://nihongotracker.app). Every title can say how hard its Japanese is and how much of it you know, next to its rating at IMDb. A few numbers can stand next to the first row, like your level and your streak.

All of this is off until you switch it on under *Study tools > Recommendations and stats*, where you also choose what you want to see. It works on TVs and phones, too, and an account is only needed for the parts that are about you.

<img src=".github/assets/recommended.jpg" alt="The home, where a row of recommended titles comes before the others. Next to its title stand a level, the days in a row and the hours of this week. The large picture and each poster say how hard the Japanese of a title is, and how much of it is known">

## Install

Nuvigo is an app of its own. If you have Nuvio, it stays as it is, and both share your account, addons and library.

**Linux**

```sh
curl -fLo nuvigo https://github.com/delfostdev/nuvigo/releases/latest/download/nuvigo-linux-x86_64
chmod +x nuvigo && ./nuvigo install
```

**Windows**: download [nuvigo-windows-x86_64.exe](https://github.com/delfostdev/nuvigo/releases/latest/download/nuvigo-windows-x86_64.exe) and open it. Windows warns about programs it does not know yet: choose *More info*, then *Run anyway*.

**macOS**, with `arm64` for Apple chips or `x86_64` for Intel

```sh
curl -fLo nuvigo https://github.com/delfostdev/nuvigo/releases/latest/download/nuvigo-macos-arm64
chmod +x nuvigo && ./nuvigo install
```

Then start **Nuvigo** from the menu. At first no language is chosen, and it is a Nuvio for watching. To learn, choose *Language you learn* under *Study tools > Looking words up* in the settings, open a video with subtitles in it and point at a word. It comes without dictionaries. The first time, you are offered a free one for your language, and you can add your own in the settings. Updates come from here and install themselves.

`./nuvigo doctor` checks the setup, Anki included, and `./nuvigo uninstall` removes it. On Windows and macOS, only automatic checks have used it so far. If something is off there, please open an [issue](https://github.com/delfostdev/nuvigo/issues).

## On a Samsung TV

There is a version for Samsung TVs with Tizen, made from [Nuvio's TV app](https://github.com/NuvioMedia/NuvioTVSmart). Press **Up** while a subtitle in the language you learn is on the screen: the first word is marked, with a short popup, and the arrows go from word to word. A phone or a mouse can be the pointer instead. *Subtitles* in the settings adds a second one, in another language, at the other end of the picture, and can hide either of them until you press **Up**. There are no Anki cards on the TV.

1. Switch on [developer mode](https://developer.samsung.com/smarttv/develop/getting-started/using-sdk/tv-device.html) on the TV, with the address of your computer.
2. Download the file that ends in `.wgt` from the [TV release](https://github.com/delfostdev/nuvigo/releases/tag/tv), and install it with [Apps2Samsung](https://github.com/Apps2Samsung/Apps2Samsung). It is an app of its own, so Nuvio can stay. Whoever has a Nuvigo from before 1.8.303 removes that one, which had the ID of Nuvio, and adds the dictionaries again.
3. Choose *Language you learn* under *Study tools* in the app's settings, then open *Dictionaries* there. Free ones are a download, and *Add dictionaries* shows an address where a phone or a computer sends your own Yomitan files to the TV.

After that it updates itself from here. It has been tried on one TV so far, an S90F from 2025.

## On an LG TV

The same version runs on LG TVs with webOS 5 or newer, from 2020 on. It is an app of its own, so Nuvio can stay.

1. Install *Developer Mode* from the TV's store, sign in with a free [LG developer account](https://webostv.developer.lge.com/develop/getting-started/developer-mode-app), and switch on *Dev Mode Status* and *Key Server*.
2. Download the file that ends in `.ipk` from the [TV release](https://github.com/delfostdev/nuvigo/releases/tag/tv), with `FullHD` in its name if the TV is not 4K, and install it with [webOS Dev Manager](https://github.com/webosbrew/dev-manager-desktop).
3. Choose your language and add dictionaries under *Study tools* in the app's settings, as on a Samsung TV.

LG ends developer mode after a while, and removes the app with it. Nuvio's app keeps extending it while the TV is online, and so does this one. So far it has only been tried in a simulation of such a TV. If something is off on yours, please open an [issue](https://github.com/delfostdev/nuvigo/issues).

## On Android TV and Fire TV

There is also a version for TVs, boxes and sticks with Android TV, Google TV or Fire OS, made from [Nuvio's Android TV app](https://github.com/NuvioMedia/NuvioTV). It works like the one for Samsung TVs, with **Up** for the words, a second subtitle and hidden ones, and it makes Anki cards: **Up** once more leads to *+ Anki* in the popup, and **OK** makes the card. Holding **OK** on a word does the same. It is an app of its own, so Nuvio can stay.

<img src=".github/assets/tv.jpg" alt="The version for Android TV. The first word of the subtitle is marked, a short popup explains it, and a line at the top says what the keys of the remote do">

<p>
<a href="https://delfostdev.github.io/nuvigo/obtainium/"><img src=".github/assets/badges/obtainium.png" height="48" alt="Get it on Obtainium"></a>
<a href="https://github.com/delfostdev/nuvigo/releases/download/android-tv/Nuvigo-AndroidTV.apk"><img src=".github/assets/badges/github.png" height="48" alt="Download from GitHub"></a>
</p>

1. Get [Nuvigo-AndroidTV.apk](https://github.com/delfostdev/nuvigo/releases/download/android-tv/Nuvigo-AndroidTV.apk) onto the TV. The easiest way is the app *Downloader* from the TV's store, which opens this address and installs the file. Android asks once whether Downloader may install apps.
2. Choose your language and add dictionaries under *Study tools* in the app's settings, as on a Samsung TV.
3. For Anki cards, install [AnkiDroid](https://github.com/ankidroid/Anki-Android/releases/latest) the same way, open it once and allow what it asks for. Then switch on *Make cards* in *Study tools*. *Tag* below it can name the show, as in `anime::{show}`.

It tells you when there is an update here. Fire TV sticks with Vega OS, like the 4K Select, cannot run Android apps. So far it has only been tried on a virtual TV. If something is off on yours, please open an [issue](https://github.com/delfostdev/nuvigo/issues).

## On phones

The version for phones and tablets is made from [Nuvio's mobile app](https://github.com/NuvioMedia/NuvioMobile), as an app of its own. **Tap a word** in the subtitles to look it up, and slide along the line for the next ones. The popup is the one of the computer version: scroll it, tap a word in a definition to look that up, too, and swipe it to the side when you are done. The buttons beside a word are its, too, and some more: **+** makes an Anki card, or shows the one that you have, **あ** makes it with the word in kana, and the pencil lets you change the card before. The others play a recording of the word, copy it, and share it with its meanings. You can switch off those that you do not need. It has the second subtitle and the logs, too, and a tap where a hidden subtitle belongs brings it up with the popup. Everything is set under *Study tools* in the app's settings, or with the button in the player.

<img src=".github/assets/phone.jpg" alt="The phone version, after a tap on a word of the subtitle. The popup has the word with its reading, how it is inflected, its pitch accent, its meanings, and buttons for an Anki card, a recording, copying and sharing">

### Android

<p>
<a href="https://delfostdev.github.io/nuvigo/obtainium/"><img src=".github/assets/badges/obtainium.png" height="48" alt="Get it on Obtainium"></a>
<a href="https://komistore.app/app/?repo=delfostdev/nuvigo"><img src=".github/assets/badges/komi-store.png" height="48" alt="Get it on Komi Store"></a>
<a href="https://github.com/delfostdev/nuvigo/releases/download/phones/Nuvigo-Android-arm64-v8a.apk"><img src=".github/assets/badges/github.png" height="48" alt="Download from GitHub"></a>
</p>

[Obtainium](https://github.com/ImranR98/Obtainium) and [Komi Store](https://komistore.app) are apps that install Nuvigo from here and keep it up to date. The file from GitHub fits nearly every phone, and the app tells you when there is a new one.

For Anki cards, install [AnkiDroid](https://github.com/ankidroid/Anki-Android/releases/latest) as well and switch on *Make cards*. *Tag* below it can name the show, as in `anime::{show}`.

### iPhone and iPad

<p>
<a href="https://altstore.io/source/github.com/delfostdev/nuvigo/releases/download/phones/altstore.json"><img src=".github/assets/badges/altstore.png" height="48" alt="Download on AltStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#sidestore"><img src=".github/assets/badges/sidestore.png" height="48" alt="Add to SideStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#feather"><img src=".github/assets/badges/feather.png" height="48" alt="Add to Feather"></a>
</p>

Apple allows apps from outside of its store only through a tool like [AltStore](https://altstore.io) or [SideStore](https://sidestore.io), which also brings the updates, up to a few hours after Android has them. [Feather](https://github.com/claration/Feather) is for those with a certificate of their own. If a button does nothing, add this source in the app:

```
https://github.com/delfostdev/nuvigo/releases/download/phones/altstore.json
```

For Anki cards, install [AnkiMobile](https://apps.apple.com/app/ankimobile-flashcards/id373493387) as well and switch on *Make cards*. AnkiMobile opens for a moment then, to say which decks and note types you have, and again for each card.

So far the app has only been tried on a virtual Android phone and never on a real iPhone, so please open an [issue](https://github.com/delfostdev/nuvigo/issues) if something is off on yours.

## Settings

Open them with the gear in the player or `Ctrl+,`, where the picture shows each change at once, or under **Study tools** in the app's settings.

<p>
  <img src=".github/assets/panel.jpg" width="49%" alt="The settings next to the video, with the page about the popup open and a popup that shows how it looks">
  <img src=".github/assets/settings.jpg" width="49%" alt="Study tools as the last entry in the app's settings, with their pages: looking words up, popup, subtitles, dictionaries, cards and more">
</p>

Three things are worth a look at the start: your language under *Looking words up*, a dictionary under *Dictionaries*, and with Anki open, *Make cards with Anki* under *Cards*. The rest works as it is. This is what each page is for:

| Page | What you can choose there |
| --- | --- |
| **Looking words up** | The language you learn. Whether pointing is enough or a key has to be held, and for how long. Words are looked up while the video is paused, and here you can allow it during playback, have it never pause, or let the video pause when you point at the subtitle. Looking up words inside definitions. |
| **Popup** | Size, dark, black or light, colors and fonts, and what is in it: conjugation, tags, frequencies, pitch accents. The word can be read aloud when it opens. |
| **Subtitles** | Cutting out parts like names or sound effects, joining lines, copying each line, and a pause at the end of every line. |
| **First and second subtitle** | For each one on its own: always there, only when you point at its place, or only when paused, and blurred until you point at it if you like. Place, size, font, colors, outline, and furigana. The second one is a translation, in the first of your languages that a video has. Whenever the first one is not in the language you learn, the second one is. |
| **Dictionaries** | Your Yomitan dictionaries, or a free one for your language. Their order, which are off or folded, and which stay off your cards. |
| **Cards** | Deck, note type and what goes into each field, with the markers of Yomitan. Tags, duplicates, and several profiles to switch between. |
| **Pictures and sound for cards** | Formats and quality, some extra time before and after the line, and the same loudness on every card. |
| **Word audio** | Where recordings come from, in which order, with a button to try each one. You can add sources of your own. |
| **Keys** | Every shortcut, and keys for any command of mpv. |
| **Player** | The list of lines, the buttons in the player, options and scripts for mpv, and the program that reads text in the picture. |
| **Tracking** | NihongoTracker, when a video counts as watched, and the button for logging by hand. |
| **Recommendations and stats** | Which rows the home has: for you, for your level, like what you have watched, and one for each difficulty. Your level, and which kinds of titles. Which numbers the home shows, and what it says about the Japanese of each title. Your account at Jiten, which also knows your words. |
| **Updates and files** | What updates itself, the settings file, and starting over. |

The versions for TVs and phones have fewer settings, made for a remote and for fingers.

On a computer, all of it is kept in one file, `config.toml`, with [an explanation of every line](assets/default-config.toml). You can also edit it by hand: changes apply when you save. For example, this hides the translation until you pause, and stops after each line:

```toml
[subtitle]
pause-at-end = true

[subtitle.secondary]
visibility = "paused"
```

## Build it

With Rust and a JDK, 24 or newer:

```sh
agent/build.sh && cargo build --release
```

[AGENTS.md](AGENTS.md) explains the parts, and the checks that use them in the real app.

## Credits

- [Nuvio](https://github.com/NuvioMedia/NuvioDesktop) is the app underneath, and its logo the base of this one.
- [Yomitan](https://github.com/yomidevs/yomitan) worked out the rules for the forms of words. It and [Memento](https://github.com/ripose-jp/Memento) were the inspiration for the study tools, whose code is their own.
- JMdict and KANJIDIC are from the [Electronic Dictionary Research and Development Group](https://www.edrdg.org/edrdg/licence.html), packaged by [jmdict-yomitan](https://github.com/yomidevs/jmdict-yomitan).
- The free dictionaries for the other languages are from [Wiktionary](https://www.wiktionary.org), packaged by [wiktionary-to-yomitan](https://github.com/yomidevs/wiktionary-to-yomitan), and for Chinese from [CC-CEDICT](https://cc-cedict.org), packaged by [cc-cedict-yomitan](https://github.com/MarvNC/cc-cedict-yomitan). Both are [CC BY-SA](https://creativecommons.org/licenses/by-sa/4.0/).
- Recordings of words come from [Tofugu's collection for WaniKani](https://github.com/tofugu/japanese-vocabulary-pronunciation-audio) ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)), the volunteers of [Wikimedia Commons](https://commons.wikimedia.org), and JapanesePod101.
- Text in the picture is read by [MeikiOCR](https://github.com/rtr46/meikiocr) by rtr46 and by [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) by PaddlePaddle (both Apache-2.0, the networks of MeikiOCR LGPL-3.0), with [RTen](https://github.com/robertknight/rten).
- What Nuvigo says about the Japanese of a title comes from [Jiten](https://jiten.moe) ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)). [arm](https://github.com/BeeeQueue/arm-server) knows which numbers an anime has on other sites. The large pictures of recommended titles are the ones that Stremio shows, from metahub.space.
- The pictures and the video show [Sintel](https://durian.blender.org), © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Nuvigo is a project of its own, not affiliated with Nuvio. [GPL-3.0-or-later](LICENSE).
