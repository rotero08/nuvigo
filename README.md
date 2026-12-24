<div align="center">

<img src=".github/assets/logo.svg" width="96" height="96" alt="nuvio-memento logo: a dictionary popup above a line of subtitles">

# nuvio-memento

**Japanese study tools inside the player of Nuvio Desktop.**<br>
Point at a word in the subtitles to look it up, and turn it into an Anki card with one key.

[![Download](https://img.shields.io/badge/Download-7BA7F7?style=for-the-badge)](https://github.com/rotero08/nuvio-memento/releases/latest)
[![All settings](https://img.shields.io/badge/All_settings-14151A?style=for-the-badge)](assets/default-config.toml)

[![Works with the newest Nuvio](https://img.shields.io/github/actions/workflow/status/rotero08/nuvio-memento/ci.yml?branch=main&style=flat-square&label=newest%20Nuvio&labelColor=14151A&color=7BA7F7)](https://github.com/rotero08/nuvio-memento/actions/workflows/ci.yml)
[![Version](https://img.shields.io/github/v/release/rotero08/nuvio-memento?style=flat-square&label=version&labelColor=14151A&color=7BA7F7)](https://github.com/rotero08/nuvio-memento/releases)
![Linux, Windows, macOS](https://img.shields.io/badge/Linux_%C2%B7_Windows_%C2%B7_macOS-14151A?style=flat-square)

<br>

<img src=".github/assets/popup.jpg" width="880" alt="A film in Nuvio. The pointer rests on a word of the Japanese subtitle, and a popup shows its reading and meaning">

</div>

## What it is

[Memento](https://github.com/ripose-jp/Memento) is a video player for learning Japanese. [Nuvio](https://github.com/NuvioMedia/NuvioDesktop) is a media centre with a player of its own. nuvio-memento brings the way Memento works to Nuvio's player: you start Nuvio as always, and the tools are there when a video opens.

## What it does

### Looks words up

Rest the pointer on a subtitle to see the word under it, in any conjugation, with frequencies, pitch accents and kanji. It reads [Yomitan](https://yomitan.wiki) dictionaries, looks up words inside definitions, plays word audio, and can read text in the picture with an OCR program of your choice.

### Makes Anki cards

`Ctrl+D` sends the word to [AnkiConnect](https://ankiweb.net/shared/info/2055492159), with the sentence, its audio, a picture or a clip of the scene, and the definitions you ticked. Profiles, fields and markers are the ones of Memento and Yomitan.

### Shows two subtitles

The second one appears when you point at its place, or always, or when paused. Both can be blurred, moved and restyled. Any subtitle works, the ones of your addons too. `Ctrl+E` lists every line, to search and to jump.

<img src=".github/assets/list.jpg" alt="Two subtitles in the player, with the list of lines next to the video">

### Follows Nuvio

New versions of Nuvio are downloaded while you watch, and used from the next start. Your installed Nuvio is never modified. Each new version is first [checked](https://github.com/rotero08/nuvio-memento/actions/workflows/ci.yml) with the study tools. If it changes too much for them, the last one that works stays in use until nuvio-memento has an update for it, which installs itself as well.

## Install

**Linux**

```sh
curl -fLo nuvio-memento https://github.com/rotero08/nuvio-memento/releases/latest/download/nuvio-memento-linux-x86_64
chmod +x nuvio-memento && ./nuvio-memento install
```

**Windows**: download [nuvio-memento-windows-x86_64.exe](https://github.com/rotero08/nuvio-memento/releases/latest/download/nuvio-memento-windows-x86_64.exe) and open it. Windows warns about programs it does not know yet: choose *More info*, then *Run anyway*.

**macOS**, with `arm64` for Apple chips or `x86_64` for Intel

```sh
curl -fLo nuvio-memento https://github.com/rotero08/nuvio-memento/releases/latest/download/nuvio-memento-macos-arm64
chmod +x nuvio-memento && ./nuvio-memento install
```

On Windows and macOS, only automatic checks have used it so far. If something is off there, please open an [issue](https://github.com/rotero08/nuvio-memento/issues).

Now start **Nuvio** from the menu, or **Nuvio Memento** on Windows and macOS. If you do not have Nuvio yet, it is downloaded. Open a video with Japanese subtitles and point at a word: the first time, you are offered the dictionaries JMdict and KANJIDIC.

The file you downloaded has a few more commands, which you type in a terminal:

```sh
./nuvio-memento import-memento    # take over the dictionaries, settings and Anki profiles of Memento
./nuvio-memento doctor            # check the setup, Anki included
./nuvio-memento uninstall         # put everything back
```

## Settings

Open them where you are: under **Study tools** in Nuvio's own settings, or with `Ctrl+,` during a video, where the picture shows each change at once.

<p>
  <img src=".github/assets/settings.jpg" width="49%" alt="Study tools as the last entry in Nuvio's settings, with their pages: looking words up, popup, subtitles, dictionaries, cards and more">
  <img src=".github/assets/panel.jpg" width="49%" alt="The same settings next to the video, with the page about the popup open and a popup that shows how it looks">
</p>

- **Dictionaries**: add your own Yomitan dictionaries, choose their order, and switch off the ones you do not need.
- **Cards**: with Anki open, switch on *Make cards with Anki*, and choose the deck, the note type and what goes in each field.
- **Updates and files**: take over the settings, dictionaries and Anki profiles of Memento, or set everything back to the default.

All of it is kept in one file, `config.toml`, with [an explanation of every line](assets/default-config.toml). You can also edit it by hand: changes apply when you save.

## Build it

With Rust and a JDK, 24 or newer:

```sh
agent/build.sh && cargo build --release
```

[AGENTS.md](AGENTS.md) explains the parts, and the check that uses the tools in the real Nuvio.

## Credits

- [Memento](https://github.com/ripose-jp/Memento) by Ripose is the model for all of this. The code here is written anew.
- The deinflection rules are from [Yomitan](https://github.com/yomidevs/yomitan).
- JMdict and KANJIDIC are from the [Electronic Dictionary Research and Development Group](https://www.edrdg.org/edrdg/licence.html), packaged by [jmdict-yomitan](https://github.com/yomidevs/jmdict-yomitan).
- The pictures show [Sintel](https://durian.blender.org), © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

nuvio-memento is a project of its own, not affiliated with Nuvio or Memento. [GPL-3.0-or-later](LICENSE).
