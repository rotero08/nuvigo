#!/usr/bin/env python3
"""Opens episodes in the complete Nuvio with this build of Nuvigo, and sees which stream plays and when it was looked for.

    agent/build.sh && cargo build
    python3 tests/streams/check.py                          the newest Nuvio that the player check has downloaded
    python3 tests/streams/check.py --version 0.1.44-beta    another one of those
    python3 tests/streams/check.py --nuvio PATH             your own copy, as an unpacked folder
    python3 tests/streams/check.py --only last home         some of the checks: last, groups, home, off, quick

Nuvio runs without an account, with a home and a display of its own, and with two made-up addons: Alpha says which of
its streams belong together, Beta does not. The part of Nuvio that this is about is the same on every system.
Pictures and logs are in target/streams-check.
"""
import argparse
import importlib.util
import json
import os
import shutil
import signal
import socket
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "tests" / "player"), str(ROOT / "tests" / "streams")]
import addons  # noqa: E402
import driver  # noqa: E402
from driver import until  # noqa: E402

# The other checks are in files with the same name.
found = importlib.util.spec_from_file_location("settings_check", ROOT / "tests" / "settings" / "check.py")
settings = importlib.util.module_from_spec(found)
found.loader.exec_module(settings)
check, seen, picture = settings.check, settings.seen, settings.picture

OUT = ROOT / "target" / "streams-check"
nuvio: settings.Nuvio
site: addons.Addons
path: Path


def start(name, kept=(), ours="", java=""):
    """Opens Nuvio with the addons."""
    global nuvio
    installed = json.dumps([f"{site.site}/{addon}/manifest.json" for addon in ("Alpha", "Beta")]).replace(":", "\\:")
    nuvio = settings.nuvio = settings.Nuvio(
        path, name, kept={"nuvio_addons": f"installed_addon_urls_1={installed}"} | dict(kept),
        # mpv waits for a sound card and for the display, and here is neither.
        settings=f"[mpv.options]\ndisplay-fps-override = 60\n{ours}", environment={"NUVIO_MPV_AUDIO_DEVICE": "null"}, java=java)
    check(f"Nuvio starts ({name})", until(lambda: nuvio.shows("Checked - Series") or nuvio.shows("Continue Watching"), 40), nuvio.flags)
    nuvio.hands.fill()


def asked(since, kind="stream", video=""):
    return [path for _, path in site.since(since, kind) if video in path]


def waits():
    """Until the addons have answered."""
    time.sleep(site.slow["stream"] + 0.3)


def details(title):
    """Opens the page of a series, and says when. The large picture at the top has a title, too."""
    card = until(lambda: next((n for n in reversed(nuvio.screen()) if title in (n["text"], n["label"]) and n["box"][1] > 600), None))
    since = time.monotonic()
    nuvio.press(*card["box"])
    until(on_details)
    return since


def on_details():
    return any("Part 2" in text for text in seen()) and not listed()


def listed():
    return nuvio.shows("Refresh streams") and any("1080p" in text for text in seen())


def episode(number):
    time.sleep(0.5)
    node = until(lambda: next((n for n in nuvio.screen() if n["text"].startswith(f"S1 E{number}\n")), None))
    since = time.monotonic()
    nuvio.press(*node["box"])
    return since


def plays(what, since, wanted, seconds=10.0):
    """What the player asks for after a click."""
    until(lambda: site.since(since, "play"), seconds)
    after, video = next(iter(site.since(since, "play")), (0, "nothing"))
    check(f"{what} ({after:.1f} s after the click)", video == f"/play/{wanted}.mkv", video)


def leave():
    """Goes from the player back to the page of the series. After a choice, the list is in between."""
    time.sleep(1.0)
    for _ in range(3):
        nuvio.hands.key("Escape")
        if until(on_details, 1.5):
            break


def nothing_is_missing():
    check("nothing is missing", not nuvio.flags(), nuvio.flags)
    check("no exception was thrown", not nuvio.said("at study.") and not nuvio.said("Exception in thread"), nuvio.said_in)


def goes_on(what, since, wanted):
    """The list opens with the stream that was used last on top, and a click there plays it."""
    check(f"{what} shows the list", until(listed, 8), seen)
    top = lambda: next((n["box"] for n in nuvio.screen() if n["text"].upper().startswith("LAST USED")), None)
    check(f"{what} has the last stream on top", until(top, 6), seen)
    if not top():
        return
    left, _, right, bottom = top()
    others = [n["box"][1] for n in nuvio.screen() if n["text"].startswith(("Alpha ", "Beta ")) and n["box"][1] < bottom - 4]
    check(f"{what} has nothing above it", not [y for y in others if y > 200] or min(others) >= bottom - 40, others)
    picture("last-used")
    nuvio.hands.move(int(left) + 120, int(bottom) + 45)
    nuvio.hands.click(1)
    plays(f"{what} plays it", since, wanted)


# ---- The checks ----


def last():
    """The stream that was chosen last, for the next episode and for the same one."""
    start("last")
    since = details(addons.SERIES)
    check("the addons are asked before play is pressed", until(lambda: len(asked(since, video="ck1:1:1")) == 2, 4), lambda: asked(since))
    waits()
    clicked = time.monotonic()
    nuvio.click("Play S1 E1")
    check("a video that was never open shows the list", until(listed, 6), seen)
    print(f"      after {time.monotonic() - clicked:.1f} s, where the addons need {site.slow['stream']} s", flush=True)
    check("and they are not asked again", not asked(clicked), lambda: asked(clicked))
    picture("list")
    since = time.monotonic()
    nuvio.click("Alpha 720p")
    plays("the chosen stream plays", since, "Alpha/ck1:1:1/720p")
    log = nuvio.mod / "data" / "log.txt"
    known = lambda: log.read_text(encoding="utf-8").count("tracking: another video plays")
    check("Nuvio says what is watched, for the trackers", until(lambda: known() == 1, 6), known)
    leave()
    goes_on("the next episode", episode(2), "Alpha/ck1:1:2/720p")
    check("and says when it is another episode", until(lambda: known() == 2, 6), known)
    leave()
    since = episode(2)
    goes_on("a video that was open", since, "Alpha/ck1:1:2/720p")
    check("without asking the addons", not asked(since, video="ck1:1:2"), lambda: asked(since))


def groups():
    """An addon that does not say which of its streams belong together."""
    start("groups")
    details(addons.OTHER)
    episode(1)
    until(listed, 6)
    since = time.monotonic()
    nuvio.click("Beta 720p")
    plays("the chosen stream plays", since, "Beta/ck3:1:1/720p")
    leave()
    goes_on("the next episode", episode(2), "Beta/ck3:1:2/720p")


def home():
    """What was watched some days ago is on the home page, with the kind of its stream."""
    watched = lambda number, title, episode: {
        "contentType": "series", "parentMetaType": "series", "parentMetaId": f"ck{number}", "videoId": f"ck{number}:1:{episode}", "title": title, "seasonNumber": 1,
        "episodeNumber": episode, "lastPositionMs": 600_000, "durationMs": 1_500_000, "lastUpdatedEpochMs": int(time.time() * 1000) - number * 86_400_000}
    progress = json.dumps({"entries": [watched(1, addons.SERIES, 3), watched(3, addons.OTHER, 2)]})
    # As BingeGroupCacheRepository.kt names it.
    place = 0
    for letter in "ck3":
        place = place * 31 + ord(letter)
    since = time.monotonic()
    start("home", {"nuvio_watch_progress": f"watch_progress_1={progress}", "nuvio_binge_group_cache": f"binge_group_{place}_1=Alpha-720p"})
    check("the addons are asked for what is on the home page", until(lambda: asked(since, video="ck1:1:3") and asked(since, video="ck3:1:2"), 15), lambda: asked(since))
    waits()
    picture("home")
    card = next((n for n in nuvio.screen() if n["text"].startswith(f"S1 E2\n{addons.OTHER}")), None)
    check("it is there as a card", card, seen)
    since = time.monotonic()
    nuvio.press(*card["box"])
    goes_on("a click", since, "Alpha/ck3:1:2/720p")
    check("and the addons are not asked again", not asked(since, video="ck3:1:2"), lambda: asked(since))


def off():
    """Our switch, and those of Nuvio for somebody who does want a video to start at once."""
    switches = "stream_reuse_last_link_enabled_1=true\nstream_auto_play_reuse_binge_group_1=true"
    start("off", {"nuvio_player_settings": switches}, "[streams]\nsearch-ahead = false\n")
    since = details(addons.SERIES)
    waits()
    check("no addon is asked ahead", not asked(since), lambda: asked(since))
    since = episode(1)
    check("the first episode shows the list", until(listed, 6), seen)
    nuvio.click("Alpha 720p")
    plays("the chosen stream plays", since, "Alpha/ck1:1:1/720p")
    leave()
    plays("with Nuvio's switches the next one starts at once", episode(2), "Alpha/ck1:1:2/720p")
    leave()
    time.sleep(0.5)
    left, top, right, bottom = next(n["box"] for n in nuvio.screen() if n["text"].startswith(("Play S1", "Resume S1")))
    nuvio.hands.move(int(left + right) // 2, int(top + bottom) // 2)
    nuvio.hands.click(3)
    check("a right click on the play button shows the list", until(listed, 6), seen)


def chosen_subtitle():
    """What mpv has turned on: "jpn", "eng" or nothing."""
    for path in sorted(Path(nuvio.display.folder).rglob("*"), key=os.path.getmtime, reverse=True):
        if not path.is_socket():
            continue
        with socket.socket(socket.AF_UNIX) as line:
            line.settimeout(3)
            try:
                line.connect(str(path))
                line.sendall(b'{"command": ["get_property", "track-list"], "request_id": 7}\n')
                for said in line.makefile():
                    answer = json.loads(said)
                    if answer.get("request_id") == 7:
                        return next((t.get("lang", "?") for t in answer["data"] if t["type"] == "sub" and t["selected"] and t.get("main-selection", 0) == 0), "")
            except OSError:
                continue
    return None


def subtitles():
    """Which subtitle is on when an episode starts: the one in the language that is learned, for what was made in it."""
    for choose, made_there, elsewhere in (("original", "jpn", ""), ("always", "jpn", "jpn"), ("never", "", "")):
        if choose != "original":
            nuvio.close()
        start(f"subtitles-{choose}", ours=f'[search]\nlanguage = "ja"\n[subtitle]\nchoose = "{choose}"\n')
        for title, wanted in ((addons.SERIES, made_there), (addons.OTHER, elsewhere)):
            details(title)
            since = episode(1)
            until(listed, 6)
            nuvio.click("Alpha 720p")
            until(lambda: site.since(since, "play"), 10)
            time.sleep(2.5)
            check(f"{choose}: {title} starts with {wanted or 'no subtitle'}", until(lambda: chosen_subtitle() == wanted, 4), chosen_subtitle)
            leave()
            nuvio.press(28, 32, 76, 80)
            until(lambda: not on_details() and any(addons.OTHER in text for text in seen()))
            time.sleep(0.8)


def quick():
    """The first run with a video prepares the classes of Nuvio, and the next one plays with them."""
    # The program notes the version in which the page and mpv have answered.
    kept = settings.OUT / "quick/mod/data/state.json"
    noted = lambda: until(lambda: kept.exists() and json.loads(kept.read_text())["works"], 10)
    start("quick")
    details(addons.SERIES)
    episode(1)
    until(listed, 6)
    since = time.monotonic()
    nuvio.click("Alpha 720p")
    plays("a stream plays", since, "Alpha/ck1:1:1/720p")
    check("with the study tools", noted(), nuvio.said_in)
    leave()
    check("Nuvio ends well", nuvio.quit(), nuvio.said_in)
    check("its classes are prepared", list(nuvio.mod.rglob("*.jsa")), nuvio.said_in)
    nuvio.close()
    kept.write_text(json.dumps(json.loads(kept.read_text()) | {"works": None}))
    start("quick", java="-Xlog:class+load=info:file=classes.txt")
    details(addons.SERIES)
    goes_on("the next run", episode(2), "Alpha/ck1:1:2/720p")
    ready = [line for line in (nuvio.out / "classes.txt").read_text().splitlines() if "shared objects file" in line]
    check("with the prepared classes of the player", any("NativePlayerController" in line for line in ready), len(ready))
    check("and the study tools", noted(), nuvio.said_in)


ALL = [last, groups, home, off, subtitles, quick]


def main():
    global site, path
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--nuvio", metavar="PATH")
    options.add_argument("--version", default="*", metavar="0.1.45-beta")
    options.add_argument("--only", nargs="+", choices=[t.__name__ for t in ALL], default=[t.__name__ for t in ALL], metavar="CHECK", help="last, groups, home, off or quick")
    chosen = options.parse_args()
    if not settings.PROGRAM.exists() or not settings.PROBE.exists():
        sys.exit("Build it first: agent/build.sh && cargo build")
    downloaded = [f.parent for f in ROOT.glob(f"target/player-check*/mod/data/nuvio/{chosen.version}/complete")]
    path = Path(chosen.nuvio).resolve() if chosen.nuvio else max(downloaded, key=os.path.getmtime, default=None)
    if not path or not path.is_dir():
        sys.exit("There is no such Nuvio. Run tests/player/check.py first, which downloads one, or give an unpacked one with --nuvio PATH.")
    started = time.time()
    for test in ALL:
        if test.__name__ not in chosen.only:
            continue
        # Each has a Nuvio, a home and a folder of its own, so they can run side by side.
        settings.OUT = OUT / test.__name__
        shutil.rmtree(settings.OUT, ignore_errors=True)
        (settings.OUT / "pictures").mkdir(parents=True)
        site = addons.Addons()
        # About as long as real ones need.
        site.slow.update(stream=1.0, meta=0.2)
        try:
            test()
            nothing_is_missing()
        except Exception as error:
            check(f"{test.__name__} runs to its end", False, f"{type(error).__name__}: {error}")
        finally:
            nuvio.close()
    print(f"\n{len(settings.passed)} passed, {len(settings.failed)} failed, {time.time() - started:.0f} seconds. Pictures and logs: {OUT}")
    sys.exit(1 if settings.failed or not settings.passed else 0)


if __name__ == "__main__":
    main()
