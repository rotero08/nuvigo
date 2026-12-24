# Working on nuvio-memento

Japanese study tools inside the player of Nuvio Desktop, in four parts that talk over 127.0.0.1:

- **Program** (`src/`, Rust): starts Nuvio, looks words up, makes cards, keeps the settings, updates Nuvio and itself.
- **Agent** (`agent/src/`, Java): loaded into Nuvio with `-javaagent`. It wraps the player bridge in memory, swaps the player page for a copy that has our script, and opens mpv's JSON IPC.
- **Page script** (`assets/web/`): draws subtitles, popup, list, menus and the settings panel inside the player page, and asks the program for the rest over a WebSocket.
- **Settings pages** (`agent/page/`, Kotlin): "Study tools" in Nuvio's own settings, made of Nuvio's own rows and dialogs. `agent/door/` and `SettingsTransformer.java` let them in.

Every source file starts with what it is for.

## Build and prove

```sh
agent/build.sh && cargo build                   # JDK 24 or newer, or one unpacked in .toolchain/jdk
cargo test
python3 tests/player/check.py                   # the newest Nuvio, or --version 0.1.45-beta, or --nuvio PATH
python3 tests/settings/check.py                 # the pages in Nuvio's own settings, in a Nuvio that the player check has downloaded, or --nuvio PATH
```

`agent/build.sh` downloads the Kotlin compiler and the Nuvio that the settings pages are compiled against into `.toolchain`, about 300 MB. `KOTLIN` in `agent/build.py` has to be the version that Nuvio was built with.

The **player check** is the proof for anything that touches Nuvio. It plays a test video in the real Nuvio, with a home, a display and an Anki of its own, so the user's Nuvio account, settings and cards stay out of it. It takes about two minutes, or 45 seconds as `--part 1/3`, `2/3` and `3/3` side by side, and fails with an exit code. The **settings check** does the same for our pages in Nuvio's settings: how they are reached, and that no mistake in them can harm Nuvio. Add a check for whatever you repair.

What the pages do with every kind of setting is checked faster in a window of their own, on Linux: `python3 tests/page/check.py --nuvio PATH`, and once more with `--standin`, where the program makes mistakes. `tests/page/preview.py` takes pictures of all pages, in each of Nuvio's themes.

To look around: `--keep` leaves Nuvio open, and `--js 'popup.open'` in a second terminal runs code in its page, with every name of `memento.js` in reach. Pictures, Nuvio's output and the log are in `target/player-check`.

On Linux the check uses a real mouse and keyboard on a hidden display, which needs Xvfb, or KWin with Xwayland. Elsewhere it plays the input inside the page, so it cannot tell whether real keys reach it.

A check that fails only on GitHub, most often on the Intel Mac, can show a real mistake that needs a slow computer. `systemd-run --user --scope -p CPUQuota=20% python3 tests/player/check.py --part 1/3` makes this one as slow.

## Repairing after a change in Nuvio

Everything the mod needs from Nuvio is an entry in `NEEDS` in `src/flags.rs`, with the code that uses it and the place in Nuvio's source. A missing one raises its flag.

On a developer's computer, `config.toml` has a section that the default file leaves out:

```toml
[developer]
project = "/path/of/this/folder"
```

There nuvio-memento uses a new Nuvio at once, and a raised flag comes with the prompt for an AI agent (`nuvio-memento repair`). Everybody else waits for the checks on GitHub and for the release with the repair, and reads only that.

1. **See the flags**: `python3 tests/player/check.py --version TAG` with the flagged version, then with the last one that worked. It downloads them. A vital flag stops the check early, and the flags it prints then include the ones that only show while Nuvio runs.
2. **Look inside**: an AppImage from https://github.com/NuvioMedia/NuvioDesktop/releases unpacks itself with `--appimage-extract`. The player page and the classes are in `lib/app/composeApp*.jar`. Installed files call version `0.1.45-beta` `1.1.45`.
3. **Read the change** in Nuvio's source: `git diff OLD NEW -- composeApp/src/desktopMain` covers the bridge, the page and the native player.
4. **Follow it**, and update the entry in `NEEDS` and what `look_into` searches for, so that the next change raises the right flag.
5. **Raise the patch version** in `Cargo.toml`. Installed copies only take newer versions.

Done when no flag is raised and the player check passes, with the new Nuvio and with the last one that worked.

## Publishing

`.github/workflows/ci.yml` builds for Linux, Windows and macOS and runs the player check on each of them, for every push. A pushed tag `vX.Y.Z` that equals the version in `Cargo.toml` becomes a release once all of them pass, with the message of the annotated tag as its text. Installed copies update themselves from there.

Every day it also checks the released version with the newest Nuvio, and writes the result into `works-with.json` of that release. Installed copies use a new Nuvio when it says `true`, or when there is no result three days after it came out. A failed check opens an issue and is repeated every day, until it passes or a release works with that Nuvio. GitHub pauses the daily check after 60 days without a commit. `gh workflow run ci.yml -f released=true` starts it by hand.

## Rules

- Nuvio's files stay as they are. Changes happen in memory or in copies.
- Nuvio always plays. The agent's hooks catch everything, and whatever fails in them leaves Nuvio's own behaviour.
- A change in Nuvio gets a repair in the source, started by a person. While Nuvio runs, the mod raises the flag and steps aside.
- `assets/default-config.toml` is the documentation of the settings. A new setting is a line there, a field in `src/config.rs` and an item in `src/settings/pages.rs`. `cargo test` fails when one of the three is missing.
- The panel in the player and the pages in Nuvio's settings draw what `src/settings/pages.rs` describes, and know no setting by name. When they have to know more about one, that is a new property of `Item` in `src/settings/item.rs`.
- Memento is the model for behaviour, option names and card markers. Its code is GPL-2.0-only and this is GPL-3.0-or-later, so write your own.
- Tests, pictures and examples use JMdict, KANJIDIC or made-up entries. Other dictionaries are not free to share.

## What the source of Nuvio does not tell at once

- The player page is loaded twice: a hidden copy first, then the visible one. Our script runs in both.
- On Linux the page is painted into the video only while Nuvio thinks something of it shows. A message to the bridge whose type starts with `keyboard` keeps it painted for about two seconds, and `keepDrawing` in `memento.js` lives on that. When everything is right in the page and nothing is on the screen, look there.
- `NUVIO_DESKTOP_SMOKE_PLAYER_URL` opens the player on a file without an account. That player ignores what the page tells Nuvio, so titles, addon subtitles and Nuvio's V key do nothing in it. The check speaks for the agent instead (`tell_agent`).
- mpv's `sub-start`, `sub-end` and `sub-lines` leave the subtitle delay out.
- Nuvio's CSS for `.action svg` beats SVG attributes. Inline styles win.
