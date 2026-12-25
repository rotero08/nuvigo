<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset=".github/assets/logo-light.svg">
  <img src=".github/assets/logo-dark.svg" width="420" alt="Nuvigo">
</picture>

**The media centre for learning languages from what you watch.**<br>
Japanese, Chinese, English, French, German and Spanish. Point at a word in the subtitles to look it up, and turn it into an Anki card with one key.

[![Download](https://img.shields.io/badge/Download-FF5468?style=for-the-badge)](#install)
[![All settings](https://img.shields.io/badge/All_settings-1D1836?style=for-the-badge)](assets/default-config.toml)

[![Version](https://img.shields.io/github/v/release/delfostdev/nuvigo?style=flat-square&label=version&labelColor=1D1836&color=FF5468)](https://github.com/delfostdev/nuvigo/releases)
[![Linux, Windows, macOS](https://img.shields.io/badge/Linux_%C2%B7_Windows_%C2%B7_macOS-1D1836?style=flat-square)](#install)
[![Android, iPhone, iPad](https://img.shields.io/badge/Android_%C2%B7_iPhone_%C2%B7_iPad-1D1836?style=flat-square)](#on-phones)
[![Samsung, LG, Android TV, Fire TV](https://img.shields.io/badge/Samsung_%C2%B7_LG_%C2%B7_Android_TV_%C2%B7_Fire_TV-1D1836?style=flat-square)](#on-a-samsung-tv)

**On your phone, get it with**

<a href="https://delfostdev.github.io/nuvigo/obtainium/"><img src=".github/assets/badges/obtainium.png" height="40" alt="Get it on Obtainium"></a>
<a href="https://komistore.app/app/?repo=delfostdev/nuvigo"><img src=".github/assets/badges/komi-store.png" height="40" alt="Get it on Komi Store"></a>
<a href="https://altstore.io/source/github.com/delfostdev/nuvigo/releases/download/phones/altstore.json"><img src=".github/assets/badges/altstore.png" height="40" alt="Download on AltStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#sidestore"><img src=".github/assets/badges/sidestore.png" height="40" alt="Add to SideStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#feather"><img src=".github/assets/badges/feather.png" height="40" alt="Add to Feather"></a>

<br>

<img src=".github/assets/popup.jpg" width="880" alt="A film in the player. The pointer rests on a word of the Japanese subtitle, and a popup shows its reading and meaning">

</div>

Nuvigo is [Nuvio](https://github.com/NuvioMedia/NuvioDesktop) with a player for learners. Your account, addons and library work in it as you know them, and everything below is there when a video opens.

## What it does

### Looks words up

Rest the pointer on a subtitle to see the word under it, in any form: *went* finds *go*, *ging … aus* finds *ausgehen*, and 食べられなかった finds 食べる. For Japanese there are pitch accents and kanji, too. It reads [Yomitan](https://yomitan.wiki) dictionaries, looks up words inside definitions, plays recordings of them, and can read text in the picture with an OCR program of your choice.

### Makes Anki cards

`Ctrl+D` sends the word to [AnkiConnect](https://ankiweb.net/shared/info/2055492159), with the sentence, its audio, a picture or a clip of the scene, and the definitions you ticked. The markers are the ones you know from Yomitan.

### Shows two subtitles

The second one appears when you point at its place, or always, or when paused. Both can be blurred, moved and restyled. Any subtitle works, the ones of your addons too. `Ctrl+E` lists every line, to search and to jump.

<img src=".github/assets/list.jpg" alt="Two subtitles in the player, with the list of lines next to the video">

### Remembers your stream

A video opens with the stream you chose last, and the next episode with one of the same kind. Streams are looked for as soon as you open a film or series, so the list is mostly there before you ask for it.

### Keeps your logs

Connect [AniList](https://anilist.co) or [NihongoTracker](https://nihongotracker.app) in Nuvio's settings, under *Tracking*. An episode is logged when its outro starts, or at 90 % if nobody knows where that is, and you can change both. NihongoTracker gets the minutes you really watched, without pauses. If you want one, a button in the player logs what you have watched so far, or the whole episode. NihongoTracker is there while you learn Japanese, AniList for anime, and both work on the TVs, too.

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

Then start **Nuvigo** from the menu, choose *Language you learn* under *Study tools > Looking words up* in the settings, open a video with subtitles in it and point at a word. It comes without dictionaries. The first time, you are offered a free one for your language, and you can add your own in the settings. Updates come from here and install themselves.

`./nuvigo doctor` checks the setup, Anki included, and `./nuvigo uninstall` removes it. On Windows and macOS, only automatic checks have used it so far. If something is off there, please open an [issue](https://github.com/delfostdev/nuvigo/issues).

## On a Samsung TV

There is a version for Samsung TVs with Tizen, made from [Nuvio's TV app](https://github.com/NuvioMedia/NuvioTVSmart). Press **Up** while a subtitle in the language you learn is on the screen: the first word is marked, with a short popup, and the arrows go from word to word. A phone or a mouse can be the pointer instead. *Two subtitles* in the settings adds a second one, in another language, at the other end of the picture. There are no Anki cards on the TV.

1. Switch on [developer mode](https://developer.samsung.com/smarttv/develop/getting-started/using-sdk/tv-device.html) on the TV, with the address of your computer.
2. Download the file that ends in `.wgt` from the [TV release](https://github.com/delfostdev/nuvigo/releases/tag/tv), and install it with [Apps2Samsung](https://github.com/Apps2Samsung/Apps2Samsung). It takes the place of Nuvio's own app, so if that is on the TV, remove it first.
3. Choose *Language you learn* under *Study tools* in the app's settings, then open *Dictionaries* there. Free ones are a download, and *Add dictionaries* shows an address where a phone or a computer sends your own Yomitan files to the TV.

After that it updates itself from here. It has been tried on one TV so far, an S90F from 2025.

## On an LG TV

The same version runs on LG TVs with webOS 5 or newer, from 2020 on. It is an app of its own, so Nuvio can stay.

1. Install *Developer Mode* from the TV's store, sign in with a free [LG developer account](https://webostv.developer.lge.com/develop/getting-started/developer-mode-app), and switch on *Dev Mode Status* and *Key Server*.
2. Download the file that ends in `.ipk` from the [TV release](https://github.com/delfostdev/nuvigo/releases/tag/tv), with `FullHD` in its name if the TV is not 4K, and install it with [webOS Dev Manager](https://github.com/webosbrew/dev-manager-desktop).
3. Choose your language and add dictionaries under *Study tools* in the app's settings, as on a Samsung TV.

LG ends developer mode after a while, and removes the app with it. Nuvio's app keeps extending it while the TV is online, and so does this one. So far it has only been tried in a simulation of such a TV. If something is off on yours, please open an [issue](https://github.com/delfostdev/nuvigo/issues).

## On Android TV and Fire TV

There is also a version for TVs, boxes and sticks with Android TV, Google TV or Fire OS, made from [Nuvio's Android TV app](https://github.com/NuvioMedia/NuvioTV). It works like the one for Samsung TVs, with **Up** for the words and a second subtitle, and it makes Anki cards: hold **OK** on a word. It is an app of its own, so Nuvio can stay.

<p>
<a href="https://delfostdev.github.io/nuvigo/obtainium/"><img src=".github/assets/badges/obtainium.png" height="48" alt="Get it on Obtainium"></a>
<a href="https://github.com/delfostdev/nuvigo/releases/download/android-tv/Nuvigo-AndroidTV.apk"><img src=".github/assets/badges/github.png" height="48" alt="Download from GitHub"></a>
</p>

1. Get [Nuvigo-AndroidTV.apk](https://github.com/delfostdev/nuvigo/releases/download/android-tv/Nuvigo-AndroidTV.apk) onto the TV. The easiest way is the app *Downloader* from the TV's store, which opens this address and installs the file. Android asks once whether Downloader may install apps.
2. Choose your language and add dictionaries under *Study tools* in the app's settings, as on a Samsung TV.
3. For Anki cards, install [AnkiDroid](https://github.com/ankidroid/Anki-Android/releases/latest) the same way, open it once and allow what it asks for. Then switch on *Make cards* in *Study tools*.

It tells you when there is an update here. Fire TV sticks with Vega OS, like the 4K Select, cannot run Android apps. So far it has only been tried on a virtual TV. If something is off on yours, please open an [issue](https://github.com/delfostdev/nuvigo/issues).

## On phones

The version for phones and tablets is made from [Nuvio's mobile app](https://github.com/NuvioMedia/NuvioMobile), as an app of its own. **Tap a word** in the subtitles to look it up, and slide along the line for the next ones. It has the second subtitle and the logs, too. Everything is set under *Study tools* in the app's settings, or with the button in the player.

### Android

<p>
<a href="https://delfostdev.github.io/nuvigo/obtainium/"><img src=".github/assets/badges/obtainium.png" height="48" alt="Get it on Obtainium"></a>
<a href="https://komistore.app/app/?repo=delfostdev/nuvigo"><img src=".github/assets/badges/komi-store.png" height="48" alt="Get it on Komi Store"></a>
<a href="https://github.com/delfostdev/nuvigo/releases/download/phones/Nuvigo-Android-arm64-v8a.apk"><img src=".github/assets/badges/github.png" height="48" alt="Download from GitHub"></a>
</p>

[Obtainium](https://github.com/ImranR98/Obtainium) and [Komi Store](https://komistore.app) are apps that install Nuvigo from here and keep it up to date. The file from GitHub fits nearly every phone, and the app tells you when there is a new one.

For Anki cards, install [AnkiDroid](https://github.com/ankidroid/Anki-Android/releases/latest) as well and switch on *Make cards*.

### iPhone and iPad

<p>
<a href="https://altstore.io/source/github.com/delfostdev/nuvigo/releases/download/phones/altstore.json"><img src=".github/assets/badges/altstore.png" height="48" alt="Download on AltStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#sidestore"><img src=".github/assets/badges/sidestore.png" height="48" alt="Add to SideStore"></a>
<a href="https://delfostdev.github.io/nuvigo/iphone/#feather"><img src=".github/assets/badges/feather.png" height="48" alt="Add to Feather"></a>
</p>

Apple allows apps from outside of its store only through a tool like [AltStore](https://altstore.io) or [SideStore](https://sidestore.io), which also brings the updates. [Feather](https://github.com/claration/Feather) is for those with a certificate of their own. If a button does nothing, add this source in the app:

```
https://github.com/delfostdev/nuvigo/releases/download/phones/altstore.json
```

There are no Anki cards on an iPhone yet. The app has only been tried on a virtual Android phone so far, so please open an [issue](https://github.com/delfostdev/nuvigo/issues) if something is off on yours.

## Settings

Open them with the gear in the player or `Ctrl+,`, where the picture shows each change at once, or under **Study tools** in the app's settings.

<p>
  <img src=".github/assets/panel.jpg" width="49%" alt="The settings next to the video, with the page about the popup open and a popup that shows how it looks">
  <img src=".github/assets/settings.jpg" width="49%" alt="Study tools as the last entry in the app's settings, with their pages: looking words up, popup, subtitles, dictionaries, cards and more">
</p>

- **Dictionaries**: add your own Yomitan dictionaries, choose their order, and switch off or delete the ones you do not need.
- **Cards**: with Anki open, switch on *Make cards with Anki*, and choose the deck, the note type and what goes in each field.
- **Word audio**: choose where recordings come from, and try each source.

All of it is kept in one file, `config.toml`, with [an explanation of every line](assets/default-config.toml). You can also edit it by hand: changes apply when you save.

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
- The pictures show [Sintel](https://durian.blender.org), © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Nuvigo is a project of its own, not affiliated with Nuvio. [GPL-3.0-or-later](LICENSE).
