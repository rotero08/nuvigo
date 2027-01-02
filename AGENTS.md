# Working on Nuvigo

Nuvio Desktop with study tools for learners of Japanese, Chinese, English, French, German and Spanish, as an app of its own next to a normal Nuvio. Its parts talk over 127.0.0.1:

- **Program** (`src/`, Rust): starts Nuvio, looks words up, makes cards, keeps the settings, updates Nuvio and itself.
- **Agent** (`agent/src/`, Java): loaded into Nuvio with `-javaagent`. It changes Nuvio's classes in memory, one `…Transformer.java` for each purpose: the player bridge, the name and logo, the choice of streams, the settings, the updater.
- **Page script** (`assets/web/`): draws subtitles, popup, list, menus and the settings panel inside the player page, and asks the program for the rest over a WebSocket.
- **Kotlin inside Nuvio**, compiled against it: `agent/page/` is "Study tools" in Nuvio's own settings, made of Nuvio's own rows and dialogs, `agent/door/` lets it in, `agent/streams/` looks for streams ahead, remembers the one that was used last and chooses the first subtitle, `agent/advice/` puts recommendations and numbers on the home and says of each title how hard it is, `agent/home/` has the home start with the rows of the last time, and `agent/title/` draws the page of a title while an addon is asked.

Every source file starts with what it is for. The logo and all of its sizes come from `assets/brand/make.py`.

## Build and prove

```sh
agent/build.sh && cargo build                   # JDK 24 or newer, or one unpacked in .toolchain/jdk
cargo test
python3 tests/player/check.py                   # the newest Nuvio, or --version 0.1.45-beta, or --nuvio PATH
python3 tests/settings/check.py                 # Nuvio's own settings, the name and the start, in a Nuvio that the player check has downloaded, or --nuvio PATH
python3 tests/streams/check.py                  # which stream and which subtitle play, with stand-ins for the addons. Linux only
python3 tests/advice/check.py                   # recommendations and stats, with stand-ins for the services. Linux only
```

`agent/build.sh` downloads the Kotlin compiler and the Nuvio that the settings pages are compiled against into `.toolchain`, about 300 MB. `KOTLIN` in `agent/build.py` has to be the version that Nuvio was built with.

The **player check** is the proof for anything that touches Nuvio. It plays a test video in the real Nuvio, with a home, a display and an Anki of its own, so the user's Nuvio account, settings and cards stay out of it. It takes about two minutes, or 45 seconds as `--part 1/3`, `2/3` and `3/3` side by side, and fails with an exit code. The **settings check** does the same for our pages in Nuvio's settings: how they are reached, and that no mistake in them can harm Nuvio. It has parts, too. Add a check for whatever you repair.

What the pages do with every kind of setting is checked faster in a window of their own, on Linux: `python3 tests/page/check.py --nuvio PATH`, and once more with `--standin`, where the program makes mistakes. `tests/page/preview.py` takes pictures of all pages, in each of Nuvio's themes.

To look around: `--keep` leaves Nuvio open, and `--js 'popup.open'` in a second terminal runs code in its page, with every name of `study.js` in reach. Pictures, Nuvio's output and the log are in `target/player-check`.

On Linux the checks use a real mouse and keyboard on a hidden display, which needs Xvfb, or KWin with Xwayland. Elsewhere they play the input inside the page, so they cannot tell whether real keys reach it.

`python3 tests/player/moved.py` installs a release from before this was called Nuvigo and lets this build take over, which `src/before.rs` does.

The **pictures and the video of the README** come from the real app, twice as sharp as its window: `pictures.py` in `tests/player`, `tests/settings` and `tests/advice` takes them, and `tests/player/demo.py` makes `demo.webp` from the recording. Each says what it needs. They show a free film, free dictionaries, and made-up accounts and titles.

A check that fails only on GitHub, most often on the Intel Mac, can show a real mistake that needs a slow computer. `systemd-run --user --scope -p CPUQuota=20% python3 tests/player/check.py --part 1/3` makes this one as slow.

## Repairing after a change in Nuvio

Everything the mod needs from Nuvio is an entry in `NEEDS` in `src/flags.rs`, with the code that uses it and the place in Nuvio's source. A missing one raises its flag.

On a developer's computer, `config.toml` has a section that the default file leaves out:

```toml
[developer]
project = "/path/of/this/folder"
```

There Nuvigo uses a new Nuvio at once, and a raised flag comes with the prompt for an AI agent (`nuvigo repair`). Everybody else waits for the checks on GitHub and for the release with the repair, and reads only that.

1. **See the flags**: `python3 tests/player/check.py --version TAG` with the flagged version, then with the last one that worked. It downloads them. A vital flag stops the check early, and the flags it prints then include the ones that only show while Nuvio runs.
2. **Look inside**: an AppImage from https://github.com/NuvioMedia/NuvioDesktop/releases unpacks itself with `--appimage-extract`. The player page and the classes are in `lib/app/composeApp*.jar`. Installed files call version `0.1.45-beta` `1.1.45`.
3. **Read the change** in Nuvio's source: `git diff OLD NEW -- composeApp/src/desktopMain` covers the bridge, the page and the native player.
4. **Follow it**, and update the entry in `NEEDS` and what `look_into` searches for, so that the next change raises the right flag.
5. **Raise the patch version** in `Cargo.toml`. Installed copies only take newer versions.

Done when no flag is raised and the player check passes, with the new Nuvio and with the last one that worked.

## Languages

`Language` in `src/dict/language.rs` and `LANGUAGES` in `tv/app/languages.js` are the languages that can be learned. The first choice is none, and then Nuvio is as it is: nothing is looked up, drawn or loaded, and only AniList is left (`Config::at_rest`, `study.learns`). Settings from before there was a choice have no language in them and mean Japanese. `assets/deinflect/` has the rules for forms, made from Yomitan's source by `tools/update-deinflection.mjs`, and `assets/dictionaries.json` the free dictionaries, for every version.

- Most forms are found through the dictionary: those of Wiktionary have an entry for each form, with the tag `non-lemma`, that points to its word. Whether a word is a noun or a pronoun stands in its tags, and in `rules` only for a few kinds.
- A usual word has a long entry, and that is the only hint at how usual it is. So "est" is être before it is the east.
- `NUVIGO_DICTIONARIES=FOLDER NUVIGO_LOOK="de|Er ging gestern aus.|ging" cargo test look_around -- --nocapture --ignored` shows what is found in a real sentence, one for each line of `NUVIGO_LOOK`. Judge a change by many of them, in all languages.
- French explained in French and German in German are too large to be made on a TV. A computer does it on the page of *Add dictionaries*.

## Dictionaries

`dict/` is a crate of its own that reads Yomitan archives. `src/dict/` makes the dictionaries of a computer from them and searches in them, and `dict/src/small` makes the smaller ones of TVs and phones, where it runs in the page as WebAssembly.

- An archive becomes one file, `HASH.dict`, whose parts are described at the top of `src/dict/file.rs`. It is mapped into memory and read where it is needed. A change of its form needs another `MARK` and a way for files that are there already, as `renew` in `store.rs` is one for the databases of versions before 0.6.
- Speed was asked for: adding and answering have to be at least as fast as in Hachidori, a fork of Yomitan. All processors work on an archive, and a large dictionary takes a fifth of a second. A search takes one or two milliseconds with 25 dictionaries. After the start of the computer everything is still on the disk, and then it only stays quick because the disk is asked for all that a word needs at once (`expect_…`).
- `NUVIGO_DICTIONARIES=FOLDER NUVIGO_SENTENCES=FILE cargo test --release how_fast -- --nocapture --ignored` measures it, with a line `ja|昨日は何も食べなかった。` in the file for each sentence. With `NUVIGO_DUMP=FILE` it writes down all that was found, so that a faster way can be compared with the one before.
- On a computer the page asks 12 ms after the pointer has reached a word, and draws the first screenful first. Whether it shows the popup is another matter: without a key the pointer has to rest for `search.delay`, 200 ms, because its owner does not want anything to open when a hand only passes over a subtitle. With the key held it opens at once.
- A word inside of a popup opens another one over it on a computer, as in Yomitan (`popup.inner` in `study.js`). Each belongs to a word in the one before, and closes with it. A kanji of the word and everything on a phone (`openInside` in `mobile/app/popup.js`) takes the place of what was there instead, with a way back. Its owner asked for both.

## Text in the picture

`src/ocr.rs` reads text that is part of the picture, only on computers. MeikiOCR reads Japanese and PaddleOCR (PP-OCRv6, small) the other languages, because they are small and quick. The networks run in RTen, a library in Rust, so nothing else has to be installed.

- The networks come from their own makers when somebody reads a picture for the first time, with fixed addresses and checksums, into `readers` in the data folder. They are never part of a release.
- `tests/ocr/` has a made-up picture for each language. `NUVIGO_READERS=FOLDER cargo test text_in_pictures -- --ignored` reads them.
- `ocr.command` can still name another program that does it.

## Streams and subtitles

- **Continue watching** works as in Stremio, because its owner asked for that: a press opens the streams of the episode with the one that was used last on top, and never starts something by itself. `StudyLast.kt` keeps it on phones, computers and Android TV, and the thirteenth patch on Samsung and LG. It stands in the place that Nuvio has for the stream of a watch party.
- **The first subtitle** in the learned language is chosen when the sound is the original one and in that language, or always, or never (`choose`). `StudyChoice.kt` decides it for computers, phones and Android TV, and `learnedLanguage.js` in the first patch for Samsung and LG, so a change belongs into both. Nuvio's "Use forced subtitles" allows only forced ones when the sound is in the wanted language. For somebody who learns that language it is left out (`studyWants`).
- **What was seen stays in memory**, so that a jump back is as quick as one forward: `StudyBuffer.kt` for ExoPlayer, `demuxer-max-back-bytes` for mpv.

## Tracking

`src/tracking/` logs in NihongoTracker and AniList, and `tv/app/tracking.js` does the same with the same rules on the TVs, so a change belongs into both.

- On computers, `TrackingTransformer.java` lets Nuvio's own saving of progress say what plays and where its outro starts (`/agent/watching`). On Android, `watching()` in `StudyOverlay.kt` says it, and Kotlin asks the services, as NihongoTracker does not let a page of others read its answers.
- AniList is on Nuvio's own page "Tracking", as one of its services, and nowhere in the study tools. NihongoTracker is on "Tracking" of the study tools, and the same settings are on Nuvio's page as "Study tool trackers". On computers those parts are `agent/page/Trackers.kt`, and `pages.rs` describes AniList as a page that is `elsewhere`. On Samsung TVs they are at the end of `settings.js`, on Android in `StudyTrackers.kt`.
- A log has a random name (`Idempotency-Key`) and a body that is kept before it is sent. So the same log can go out again without being there twice.
- NihongoTracker can import a list of AniList by itself, and then counts an episode twice that went to both. The settings say so.
- Videos under 121 seconds are no episodes. Services for streams show such clips while they still fetch the file.
- `assets/anilist-client.txt` has Nuvigo's number at AniList. It is no secret. Its owner made it under Settings > Developer there. The redirect URL has to be `https://delfostdev.github.io/nuvigo/anilist/`, which GitHub Pages serves from `docs/`.
- One press connects AniList, as with Nuvio's own services. The browser gets `docs/anilist/index.html` with the address of the Nuvigo that asked behind a `#`, goes to AniList, comes back to that page with the key, and hands it to that address, which can only be on the same computer or in the same home: the program (`/anilist/CODE` in `src/web.rs`) or the page that a TV shows to a phone (`accounts.html`). With another redirect URL AniList shows a text, and both can take that, too.
- **The checks never use an account.** `tests/player/standins.py` and `tests/tv/trackers.mjs` stand in for all four services. Development builds take their address from `STUDY_TOOLS_TRACKERS`.

## Recommendations and stats

While Japanese is the language that is learned, Nuvigo can recommend what to watch, show a few numbers on the home, and say of every title what its Japanese is like. The knowledge comes from Jiten (jiten.moe) and NihongoTracker. Its owner wants all of it to be **off until somebody switches it on, also when both accounts are connected**, and wants it not to be too much. So the recommendations are rows like those of Nuvio, the numbers are one grey line next to the title of the first row, and the difficulty stands next to the rating of IMDb and looks like it. Put nothing else into a box, and rather leave something out than add a second line.

It also has to feel immediate: whoever switches something on or connects an account sees it without a restart, and nothing here holds back a row of Nuvio.

- `tv/app/advice.js` asks the services and weighs what they say, for every version, so a change there changes all of them. Its head says what goes in and out, and what its host has to give it. It has the addresses of the services itself, and a host only gives others in development builds. The stand-ins replace all of them, so a wrong one shows only in the real app. It has nothing that only a browser has, because it runs in the page on Samsung and LG TVs (`stats.js`), in the program on computers (`src/advice.rs`, with a small JavaScript engine), and on Android TV and phones in the engine that Nuvio has for its plugins (`StudyAdvice.kt`, `StudyScript.kt`).
- `titles/build.py` makes `titles.json`, one list with the difficulty of all 10,000 titles that Jiten has, what other sites call them, and which of them have a large picture and a logo at images.metahub.space (`art`). `.github/workflows/titles.yml` makes it anew once a week and publishes it as the release `titles`, which is never "latest". Every version loads it as soon as somebody switches something on. So the difficulty of a title is there at once, the rows are made without asking Jiten for each title, and Jiten itself is only asked for what is about the person.
- It never waits for a service. It answers with what was kept, and with `old: true` when the host should ask once more in the background. Each row is kept by itself, and is drawn as soon as it is made. What a row begins with comes last in those below it, because most of them go by the same level and would begin with the same titles. One that is only old changes when the home is opened the next time, so that nothing moves away under a hand. One that is not what the settings ask for, `other`, changes at once.
- **The level is a difficulty**, from 0 to 5 as at Jiten, and the rows go by that alone. With an account the number of known words says where somebody is (`usual`). How much they know of a single title does not: with 20,000 words that is over 90 % of nearly everything, so until 0.8.0 the row for their level was full of titles for beginners. It only moves those back that have many more new words than the others (`readable`). `MANY_KEY` in `tests/tv/jiten.mjs` is somebody like that.
- **No title waits for an addon.** For its large title, Nuvio's home on a TV waits until an addon has said everything about it, which takes seconds with some. So ours bring their picture, logo and text along and are shown at once. What the addon says is added to it, and nothing that somebody looks at already is exchanged. A title of another row that has a picture and a text in its catalog waits for 0.7 seconds. On Samsung and LG that is `heroReady` in the ninth patch, on Android TV the fourth patch with `showsAtOnce` and `keepShown` in `StudyHome.kt`. `/late/3000` at the address of `tests/tv/addon.mjs` makes that addon slow. The fourth patch also takes out Nuvio's limit of eight seconds for a picture on Android TV: Coil hears nothing when that ends a request, so a title had neither its logo nor its name.
- Compose is often the first to ask for these objects, in the middle of drawing. What another thread writes into their states before that drawing is done can be lost without any error, and then nothing is said of any title until the next start. So both wait for `there`, at the end of `StudyAdvice.kt` and in `Advice.kt`. Whether it happens depends on the moment, and with Nuvio 1.2.0 it was every start of a TV.
- The page of a title does not wait either. Every version of Nuvio shows a loading sign or grey bars there until an addon has answered. In their place stands Nuvio's own header with what was on a poster before, and the sign turns where the buttons will be. That is never put into what Nuvio holds for the page: without its episodes it would take a series for one with nothing watched. `StudySeen.kt` keeps what is known, one for Android TV and one for phones and computers, and `seenTitles.js` in the eleventh patch does it on Samsung and LG. `StudyWaiting.kt` draws it on phones and `agent/title/Title.kt` on computers, where `TitleTransformer.java` puts it in with the flag `title`. A title that nothing but its name is known of has Nuvio's own sign.
- For Nuvio the rows belong to a media server at home (`server:nuvigo:…`). So its settings for the home can move, rename and hide them, and nothing of them gets into the account. The first time, a row is put at the top. After that its place is the user's. The account has an order of the rows, too, which Nuvio takes from there at every start. On computers and phones it then forgets rows that the account does not know, unless their names have three colons (`server:nuvigo:row:both`). `StudyOrder.kt` looks after that. The checks have no account: `tests/advice/check.py --only account` plays its part.
- What is said of a title ("Easy 1.1 · 90 %") stands below its poster in place of the year, as there is no room for both, and is never a part of the year: Nuvio saves that with a title, in the library and in the account. On TVs the layout that Nuvio starts with has no text below the posters, so there it is only next to the rating of IMDb in the large title.
- `StudyTitles.kt` finds a title in the list on computers, Android TV and phones, and `about` in `advice.js` on Samsung and LG TVs, so a change belongs into both.
- `home.js` has the rows and numbers on Samsung and LG TVs and `titles.js` what is said of a title, `StudyHome.kt` has all of it on Android TV, another `StudyHome.kt` on phones, and `agent/advice/Advice.kt` on computers, where `AdviceTransformer.java` has Nuvio call it. A flag of its own, `advice`, says when a new Nuvio no longer fits, and everything else goes on.
- On computers and phones the home of Nuvio starts with what the addons have said the last time (`StudyStart.kt`), as Nuvio itself asks for every row at each start, four at a time, and shows nothing until the first ones have answered. On computers `HomeTransformer.java` puts it in, with the flag `home`, and it belongs to the quick start. Nuvio's apps for TVs keep their home themselves. On Samsung and LG the eighth patch makes that work on a real TV, which is busy with drawing for most of the first seconds: no time limit is worth anything there, and forty rows at once keep it from everything else for more than a second.
- The large pictures at the top of the home on computers and phones come from two rows, the first two unless somebody chooses others. When an addon takes those away, as after Christmas, Nuvio looks for no others and leaves the top empty for good. So `choose` in `StudyStart.kt` lets the first two that are there follow them, once their addon has said what it has. `tests/advice/check.py --only gone` plays that through. Nuvio's apps for TVs take the first rows when nothing is chosen.
- Only the documented API of Jiten is used, with few requests. Its knowledge about titles is CC BY-SA 4.0, so its name stands next to it. On the page of a title, computers and phones lead from there to its page at Jiten.
- NihongoTracker has more numbers in a part that people pay for (`/insights`). Nothing here asks for those.
- Whoever asks a site for something in `titles/build.py` or here says nothing about this project or its owner.
- `node tests/tv/advice.mjs` tries the script by itself, in a second. `tests/tv/jiten.mjs`, `trackers.mjs` and `addon.mjs` stand in for the services and for an addon with rows, and every version is tried with them in its real Nuvio: `tests/advice/check.py` on computers, the part `home` of `tests/tv/check.mjs` and `tests/mobile/phone.mjs`, and the end of `tests/android/tv.mjs`.

## Publishing

`.github/workflows/ci.yml` builds for Linux, Windows and macOS and runs the checks on each of them, for every push that changes more than the TV version or a text like this one. GitHub sends the owner an email for each run that fails, so run the checks here before a push, and try things out for Windows and macOS in one run by hand (`gh workflow run ci.yml`) instead of many pushes. A pushed tag `vX.Y.Z` that equals the version in `Cargo.toml` becomes a release once all of them pass, with the message of the annotated tag as its text. Installed copies update themselves from there.

To know whether a change compiles and works on Windows and macOS without touching `main`, push it to a branch and start it there: `gh workflow run ci.yml --ref BRANCH`. **Never put a stand-in for a compiler, an archiver or a linker in front of cargo** to check another system here. One that made empty files once emptied the sources of other people's crates in `~/.cargo/registry`, from which every project on the computer builds.

Every day it also checks the released version with the newest Nuvio, and writes the result into `works-with.json` of that release. Installed copies use a new Nuvio when it says `true`, or when there is no result three days after it came out. A failed check opens an issue and is repeated every day, until it passes or a release works with that Nuvio. GitHub pauses the daily check after 60 days without a commit. `gh workflow run ci.yml -f released=true` starts it by hand.

## The TV version

`tv/` makes Nuvigo for Samsung and LG TVs. It is built from another program, Nuvio's TV app (NuvioMedia/NuvioTVSmart, JavaScript), and everything happens on the TV: no program next to it, no Anki, and dictionaries that the user adds.

- `tv/patches/` are our changes to Nuvio's source, one commit each. The first is what a launcher on the TV and the choice of tracks need, the second is the name, the updates and the way in for the study tools, the third makes jumps in a video quick, the fourth gets subtitles out of a file with few requests, the fifth opens Nuvio's page for tracking to ours, the sixth is what LG needs for all of that, the seventh draws what Jiten says of a title next to the rating of IMDb and below posters, the eighth lets the home start with its rows of the last time, a few at a time, and keeps each one until its addon has said something new, the ninth shows a title with what it has at once, the eleventh does the same for its page, and the tenth leaves styled subtitles to `ass.js`: since 1.8.3 Nuvio paints them into a picture on Samsung TVs (JASSUB), and no word can be opened in a picture. The twelfth keeps what was played in memory, and the thirteenth shows the sources with the last one on top from "Continue watching".
- `tv/app/` are the study tools, joined into one script. They change Nuvio's screens while it runs, as far as `start.js`, `words.js`, `menu.js` and `settings.js` say, and a part that fails leaves Nuvio as it was.
- `tv/app/convert.js` makes a small dictionary from a Yomitan file: explanations without examples, in packed blocks. It runs on the page that the TV shows to a phone or a computer (`add.html`), and on the TV for the free ones. The work is done by a program in Rust, `dict/src/small`, which `build.py` puts into `study.js` as WebAssembly, and `convert.js` gives it out to workers. On a TV of 2020 JMdict took half a minute before, and now it takes two seconds. The tests in `dict/src/small/tests.rs` have a small example for each kind of dictionary.
- `store.js` keeps the result in IndexedDB, where it outlives updates, and `dictionary.js` looks words up in whichever are there. The format is described at the top of `dict/src/small/mod.rs`. A change in it needs a way for dictionaries that are on a TV already. Files stay below 64 KB, as browsers keep larger values apart and take several times as long to read them.
- `second.js` reads and draws the second subtitle, and `menu.js` puts it into Nuvio's own menu: while "Second" is marked there, Nuvio's functions for the menu get our answers, and only during a key or a drawing. Words belong to the subtitle in the language that is learned, the main one or the second one, as `words` in `src/player.rs` says it for computers. Whenever the main one is in another language, or switched off, the second one is in the language that is learned. The setting for its language is only for the translation next to a main one in that language (`secondLanguages` in `languages.js`, `second_languages` in `src/config.rs`).
- `hide.js` keeps a subtitle out of sight until the video waits or until the button for words is pressed, which brings it up with the popup over it. A hidden line is still drawn, so everything about it is known. Where no words can be opened, nothing is hidden.
- `home.js` has recommendations and numbers for Nuvio's home, and `titles.js` what is said of a title. See "Recommendations and stats". Where Nuvio has no line below the names, as on the page with all titles of a row, it is a line of its own (`lineBelow`).
- `tv/older/` makes the study tools run on TVs from 2020 on. The workers get `convert.js` alone, as a text, so nothing in it may need a helper that esbuild puts in front of a script. `build.mjs` looks after that.
- An LG has the same page, but plays in a video element, reaches its service over a bridge, and has an ID of its own, which `build.py` writes at the end (`space.nuvigo.webos`). `phone.js` asks Nuvio for the port of that service.
- One dictionary says where words begin and end, JMdict if it is there, and every one that is switched on explains them, in the user's order. One that does not have the whole word tells what it has about a shorter one that the word begins with, 存分 for 存分に (`inner` and `complete`). `languages.js` does it for languages with spaces, the same way as `src/dict/search.rs`, so a change belongs into both.

```sh
python3 tv/build.py                          # the newest Nuvio with its tests. The package is in target/tv/out
node tests/tv/check.mjs                      # the package in a stand-in for the TV, a minute and a half, or parts by name
LG=1 node tests/tv/check.mjs                 # the same for the LG package. Links from a launcher and jumps are for Samsung only
OLDER=1 CHROMIUM=PATH node tests/tv/check.mjs words two hidden page    # in Chromium 68, which .github/workflows/tv.yml downloads
node tests/tv/look.mjs                       # the stand-in stays open, for --js, --keys and --picture
node tests/tv/device.mjs IP                  # the same for the app on a TV in developer mode
```

The stand-in is `chrome-headless-shell` 120, the TV's own version, from Chrome for Testing in `target/tv/chrome`, or `CHROMIUM=PATH`.

**When a patch no longer fits**, `build.py` says so and leaves the merge open in `target/tv/nuvio`. Solve it there, `git am --continue`, write the patches anew with `git format-patch --no-signature --zero-commit -o ROOT/tv/patches TAG`, and set `WRITTEN_FOR` in `build.py` to that tag. Done when the build and the check pass.

**The address of this project** was `rotero08/nuvigo` until January 2027. GitHub sends everybody on from there, but not for its Pages (`docs/`), and the updaters of both TVs compare the address of a download, so a TV with a Nuvigo from before 2.0.301 needs the new one by hand. The address is also in the patches. Changing it there by search and replace breaks the later ones, which name the files before them by checksum: apply them, change each commit, and write them anew.

**Publishing**: `.github/workflows/tv.yml` runs for every change in `tv/` and twice a day. When Nuvio's TV app or our part is newer than the release `tv` and everything passes, it replaces the files of that release. Its title is the version, which is where the TVs look: 1.8.102 is our second one with Nuvio 1.8.1. Its last line says what it was made of. The release `tv` is never "latest", because Nuvigo for computers looks there. A new Nuvio that fails opens an issue, and TVs keep what they have. `.github/report.py` writes that issue for the TV, Android TV and phone versions, with the lines of the log that matter, also when a job hung until its time limit. `GITHUB_RUN_ID=RUN GH_REPO=… GH_TOKEN=… python3 .github/report.py "TV version" 1.8.2 "" --dry` prints the same for any run. TVs install updates by themselves unless that is switched off under About.

**Installing**: `apps2samsung-cli install PACKAGE --tv IP --samsung-cert --partner --own-id`. Without `--own-id` it puts a second app next to the first, as it goes by the name. The ID is `NuvigoTV01.Nuvigo`, so it stands next to a normal Nuvio. Until 1.8.302 it had Nuvio's own, `NuvioTV001.NuvioTV`. Samsung takes the ID only from the installer, so those copies keep it, and still get every update. Settings and dictionaries belong to an ID and do not move to another by themselves.

A video that is played on a real TV lands in "Continue watching" of the account, whatever ID it has. Tests there first replace `watchProgressRepository.saveProgress` with a function that does nothing.

**Measure with a video of your own**, served by this computer, and never again and again with a stream of the user. After many tests and a version that read whole subtitle tracks ahead, a video server refused connections from here while it was up elsewhere. So nothing reads a track ahead of its window. `scripts/test-embedded-text-requests.mjs`, which the fourth patch brings, counts the requests.

What a TV does and the stand-in may not show:

- The player starts only at key pictures, and takes the next one after the place that it is asked for. With ten seconds between them, "ten seconds back" can end where it began, so `avplayJumps.js` asks further back.
- So a jump can land seconds before its target, which is known only at `seeked`. Whatever was placed for the target has to be placed again then: the drawing of styled subtitles goes only forward by itself, and lines may be on their way for a later moment.
- A server can refuse a request, and after a jump there are no lines to go on with. So a subtitle track that has worked before is asked again, less and less often, and not given up.
- After a jump it waits until `PLAYER_BUFFER_FOR_RESUME` is full, ten seconds of video by default. The value counts only when it is set before `prepareAsync`, and the TV keeps it for later videos and starts of the app. How far it reads ahead does not depend on it.
- Its list of tracks does not say where in the file they are. `getEmbeddedSubtitleTrackForAvPlayTrack` finds the one in Nuvio's own list, a few seconds after the start.
- Subtitles inside of a file are read by Nuvio's service on the TV, one request for each line. Addresses of addons forward to the file, and the service competes with the player for the connection, so each request that is saved counts.
- After a pause it leaves out a moment of the sound, although its clock goes on where it stood. *Play the line again* is off unless somebody wants it, because its owner did not like the jump. With it the video goes back when the words are closed (`goBack` in `words.js`), and never while they are open: after a jump that follows a pause at once, the TV goes on by itself although it says that it waits. How far back it has to ask is remembered for each video, as every jump more is seconds more.
- Subtitles from inside a file come once, with their time and a zero at the end, and that time goes on during a pause.
- An app that runs already gets a new link without an `appcontrol` event.
- Class names without `nuvigo-` meet Nuvio's own styles.
- Pictures of buttons are files of ours, as `study.svg`, which is the sign of the study tools everywhere (Material's "translate"). Nuvio 2.0.0 took away one that we had borrowed, and the button was empty.
- Styled subtitles draw two lines as two texts more often than not, each on a layer of its own and in any order.

## The Android TV version

`android/` makes Nuvigo for Android TV and Fire TV out of Nuvio's Android TV app (NuvioMedia/NuvioTV, Kotlin). Our part of it is a transparent web page over the player with the study tools of `tv/app/`, so a change there changes both versions.

- `android/app/stage.js` plays the Nuvio that those tools know. `second.js` and `anki.js` are not on Samsung and LG TVs, which have no Anki.
- A card is made with the button in the popup, or by holding OK. `anki.js` draws that button for a remote. On phones `popup.js` has one for each word, and both use `study.makeCard`.
- The tag of a card can name the show. `anki.js` finds that name by the rules of `src/tags.rs`, so a change belongs into both.
- `android/tv/kotlin/` owns the page. `Study.kt` decides at once which keys are for it, `StudyOverlay.kt` tells it about the video, `StudyLines.kt` keeps the lines of every subtitle track, and `StudyAnki.kt` talks to AnkiDroid. `StudyAdvice.kt` and `StudyHome.kt` have the recommendations and numbers for Nuvio's own pages, where there is no page of ours. The page tells them its settings, and they are kept for the next start.
- `android/tv/patches/` are the few places in Nuvio's source that call us. When it no longer fits, see the Samsung version. The clone is wherever `android/build.py tv FOLDER` has put it.
- Since 1.2.0 Nuvio starts with an animation of its logo, and phones do since 1.1.0. It has the form of the one for computers, so `assets/brand/splash.json` takes its place, and `launch.png` that of the still picture before it. On phones both have the colour of the icon that somebody has chosen (`film` and `first` in `mobile/build.py`).

```sh
node tests/android/page.mjs                  # the page in a browser, half a minute
kotlinc android/tv/kotlin/StudyLines.kt tests/android/lines/Lines.kt -include-runtime -d lines.jar && java -jar lines.jar
node tests/android/tv.mjs                    # Nuvio's real player on a virtual or real Android TV, through adb
```

Building needs about 9 GB of memory, with the options that stand under the phone version. `.github/workflows/android.yml` builds it, tries the shrunk build on a virtual TV with the real AnkiDroid (with `GPU=swangle_indirect`, as with the usual graphics the emulator itself crashes on Nuvio's home), and on `main` publishes the release `android-tv`, whose title is the version. Push to the branch `android` to try something without a release: no failure there sends an email.

To find a mistake, a virtual TV on this computer is much quicker. It needs 5 GB of free memory, starts as in `tests/android/emulator.sh`, and takes the test build that a run on GitHub leaves behind (`gh run download`). A changed page from `android/build.py page FOLDER` can be put into that build, which is then signed with any key.

The secrets `ANDROID_KEY` and `ANDROID_KEY_PASSWORD` sign it. Android refuses an update with another key, so that key stays the same for good. Its owner has it outside of this folder.

What Android does and the source does not tell at once:

- Nuvio's reader of MKV files hands over the lines of all tracks, chosen or not, as far as the video is loaded. Other files, and the other player (mpv), give only the chosen one.
- Nuvio can draw a subtitle only at the bottom. At the top, the page draws it, as plain text.
- The study tools find the player some milliseconds after their scripts have run. `stage.js` says "loaded" only then, because Kotlin opens a page of the settings right after it.
- A web view saves `localStorage` some seconds later. An app that is ended before that forgets the last change.
- `input keyevent` cannot hold a key on every Android, so the test build holds OK itself (`StudyCheckActivity.kt`).

## The phone version

`mobile/` makes Nuvigo for Android phones, iPhones and iPads out of Nuvio's mobile app (NuvioMedia/NuvioMobile, Kotlin and Compose for both systems). Our part is the page of the Android TV version, with `mobile/app/touch.js` for fingers, so a change in `tv/app/` or `android/app/` changes this one, too. In those files `study.phone` says that there is no remote.

- The popup is the one of the computer version, for a finger. `words.js` still opens, chooses and closes, and `mobile/app/popup.js` draws the entries, places them and scrolls. The other versions keep the short popup for a remote.
- The pitch accent looks the same everywhere, because its owner wants it like that: a line over the high part, a short hook at the fall, the number, and nothing else around the kana. Computers and phones have it in a label with the name of its dictionary, one for each, as in Yomitan. TVs have it over the word, without the name. `accent` in `words.js` draws it for TVs and phones.
- `BUTTONS` in `popup.js` are the buttons beside a word, and each has a switch in the settings by itself. They are the plain signs of the computer version with a finger's room around them, 44 points at least, because its owner wants them like that: no boxes and no colours before something is on.
- Nobody can type over the video, so the pencil opens `card.js` in the window of the settings, with the texts that `study.draft` has made. The words stay open behind it, and `Nuvigo.made` tells them what has become of the card.
- `sound.js` looks for recordings at the sources of the computer version, in the same order, and Kotlin plays them (`studyHear`). AnkiMobile loads them itself from the address, and AnkiDroid gets a file.
- Which text goes into which field of a note type is decided by names, in `FIELDS` of `anki.js` as in `WORD` of `src/settings/anki.rs`, so a change belongs into both.
- Cards on an iPhone go through links of AnkiMobile, as it has no other door. `ankimobile.js` answers `anki.js` in place of `StudyAnki.kt`, and `StudyPage.ios.kt` opens the links, hears `nuvigo://anki?…` when they come back, and reads what AnkiMobile leaves on the clipboard, which works only while the app is in front.
- Over the video the page is only looked at. It says where its fingers belong (`zones`), and `studyTouches` hands those over. Settings are the same page in a window that is touched (`StudyWindow.kt`).
- `mobile/kotlin/common/` is for both systems, with `StudyPage.kt` as what each of them has to bring. `build.py` takes `StudyLines.kt`, `StudyAnki.kt`, `StudyAdvice.kt`, `StudyTitles.kt` and `StudyScript.kt` from `android/tv/kotlin/`, puts everything together, and draws Nuvio's icons anew with our mark, in each of its colours.
- Nuvio collects the rows of its home in another thread, and ours can change meanwhile. So `studyRowsWith` puts ours in at the moment when they are used.
- A window over Nuvio lets every pointer event pass without using it. Android takes an event that Compose has used away from a web view, and then a tap that moves a little never ends. Every real finger moves a little and `input tap` does not, so the checks use `touchNode`. Because of this nobody could choose a language on a phone until 1.0.112.
- The page of the settings is loaded as soon as something is on the screen that can open it, and starts anew out of sight when it closes (`Door` in `StudyWindow.kt`, `StudyReady` on Android TV).
- `mobile/patches/` are the few places in Nuvio's source that call us. When it no longer fits, see the Samsung version.

```sh
node tests/mobile/page.mjs                   # the page in a browser of a phone's size, half a minute
python3 mobile/build.py app FOLDER --check   # then ./gradlew :androidApp:assembleFullBenchmark in it
node tests/mobile/phone.mjs                  # Nuvio's real player on a virtual or real Android phone, through adb
tests/mobile/ios.sh                          # our Kotlin for iPhones against Apple's libraries, in seconds
```

`.github/workflows/mobile.yml` builds both, tries the shrunk Android build on a virtual phone, and publishes the release `phones` with `altstore.json`, from which AltStore and SideStore update iPhones. Android is released as soon as it has passed, and iPhones follow when their build is done, which takes between one and two and a half hours. If that fails, the next run builds the iPhone app again with the number that Android has. A push to `main` waits for the run before it, so stop that one if only its iPhone build is left: the new one makes it anyway. Push to the branch `try-phones` to try something without a release. The virtual phone needs `GPU=swangle_indirect`, too. An iPhone app can only be built on a Mac, which GitHub has, so run `ios.sh` before.

The Android builds fit into 9 GB of memory with few workers and one process: `--no-daemon --max-workers=4 -Pkotlin.compiler.execution.strategy=in-process -Dorg.gradle.jvmargs="-Xmx6144m -XX:MaxMetaspaceSize=1536m"`.

- The app tells about updates and leaves them to the user or to Obtainium. It never installs one by itself, which its owner decided. `docs/obtainium/index.html` adds it to Obtainium, which goes by the names of the files and the title of the release, so both keep their form: `Nuvigo-Android-….apk`, `Nuvigo-AndroidTV.apk`, and a bare version as the title. It also has the fingerprint of the signing key there, and refuses every other file. Komi Store finds the phone version by itself, and sees by the checksum that the files behind the same tag are new. `docs/iphone/index.html` does the same for SideStore and Feather. The badges in the README are in `.github/assets/badges`, those of Obtainium and AltStore from their makers, the others drawn to match.
- Nuvio has two players on Android, ExoPlayer with libass and mpv, and mpv on iPhones. `StudyExtractor.kt` keeps the lines of all tracks for the first, and `StudyNow.kt` hears the shown line of all of them.
- Styled subtitles give nothing to the player's own output, as libass draws them. Our reader around its parser writes the line down first.
- Android's keyboard takes its room in steps, and a web view brings the text that somebody writes into sight only at the first one. `touch.js` does it at each of them.
- The checks on virtual devices read the screen with `adbMeanwhile`, because the stand-ins are in the same program. With `adb` they stand still for as long as that takes, and pictures do not come in time.
- A page of an iPhone's app cannot read other servers, so `StudyPage.ios.kt` answers `/away?ADDRESS` for the downloads.

## Rules

- Nuvio's files stay as they are. Changes happen in memory or in copies.
- Nuvio always plays. The agent's hooks catch everything, and whatever fails in them leaves Nuvio's own behaviour.
- A change in Nuvio gets a repair in the source, started by a person. While Nuvio runs, the mod raises the flag and steps aside.
- `assets/default-config.toml` is the documentation of the settings. A new setting is a line there, a field in `src/config.rs` and an item in `src/settings/pages.rs`. `cargo test` fails when one of the three is missing.
- The panel in the player and the pages in Nuvio's settings draw what `src/settings/pages.rs` describes, and know no setting by name. When they have to know more about one, that is a new property of `Item` in `src/settings/item.rs`.
- This is GPL-3.0-or-later. Code that is GPL-2.0-only, like Memento's, stays out.
- Tests, pictures and examples use JMdict, KANJIDIC or made-up entries. Other dictionaries are not free to share.

## What the source of Nuvio does not tell at once

- The player page is loaded twice: a hidden copy first, then the visible one. Our script runs in both.
- On Linux the page is painted into the video only while Nuvio thinks something of it shows. A message to the bridge whose type starts with `keyboard` keeps it painted for about two seconds, and `keepDrawing` in `study.js` lives on that. When everything is right in the page and nothing is on the screen, look there.
- On Linux every change on the page, however small, costs a picture of all of it, and there are at most 30 in a second. A transition is then eight coarse steps in a third of a second, and a wide shadow makes each of them twice as slow. So the layers have the class `still` there, in which nothing moves and shadows are small, scroll bars are ours because those of the system fade, and a notch of the wheel scrolls at once. Its owner found the panel heavy before.
- `NUVIO_DESKTOP_SMOKE_PLAYER_URL` opens the player on a file without an account. That player ignores what the page tells Nuvio, so titles, addon subtitles and Nuvio's V key do nothing in it. The check speaks for the agent instead (`tell_agent`).
- mpv's `sub-start`, `sub-end` and `sub-lines` leave the subtitle delay out.
- A transformer that loads classes while it changes one breaks Nuvio's start. `ClassFile.of()` alone does that, so they use the resolver called `FILES`.
- On Linux a closed Nuvio can stay behind without an end: Java stops all threads, and then libGLX waits for a lock that one of them holds. The agent tells the program that the end has begun, and `launch.rs` finishes it.
- Nuvio's CSS for `.action svg` beats SVG attributes. Inline styles win.
