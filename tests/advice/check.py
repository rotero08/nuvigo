#!/usr/bin/env python3
"""Opens the complete Nuvio with this build of Nuvigo, and looks at recommendations, numbers and the line about a title.

    agent/build.sh && cargo build
    python3 tests/advice/check.py                          the newest Nuvio that the player check has downloaded
    python3 tests/advice/check.py --version 0.1.44-beta    another one of those
    python3 tests/advice/check.py --nuvio PATH             your own copy, as an unpacked folder
    python3 tests/advice/check.py --only off rows          some of the checks: off, rows, account, numbers, title, switches

Nuvio runs without an account, with a home and a display of its own. Its addon, Jiten and NihongoTracker are made up,
and served by tests/tv/trackers.mjs, which needs Node. Pictures and logs are in target/advice-check.
"""
import argparse
import importlib.util
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "player"))
from driver import read, until  # noqa: E402

# The other checks are in files with the same name.
found = importlib.util.spec_from_file_location("settings_check", ROOT / "tests" / "settings" / "check.py")
settings = importlib.util.module_from_spec(found)
found.loader.exec_module(settings)
check, seen, picture = settings.check, settings.seen, settings.picture

OUT = ROOT / "target" / "advice-check"
KEYS = '[tracking.nihongotracker]\nkey = "test-key-0001"\n[jiten]\nkey = "jiten-key-0001"\n'
ROWS, NUMBERS, TITLES = "[recommendations]\nenabled = true\n", "[stats.home]\nenabled = true\n", "[stats.titles]\nenabled = true\n"
ROW, THEIRS, SOME = "Recommended for you", "Popular", "Level 45  ·  21 days in a row  ·  5.4 h this week"
NAMES = ("Continue Watching", ROW, "For me", "At your level", "Like what you have watched", THEIRS, "New")
nuvio: settings.Nuvio
site: dict
path: Path


def start(name, ours="", kept=(), java=""):
    global nuvio
    installed = json.dumps([f"{site['addon']}/manifest.json"]).replace(":", "\\:")
    nuvio = settings.nuvio = settings.Nuvio(
        path, name, kept={"nuvio_addons": f"installed_addon_urls_1={installed}"} | dict(kept), settings=ours,
        environment={"NUVIO_MPV_AUDIO_DEVICE": "null", "STUDY_TOOLS_TRACKERS": site["trackers"]}, java=java)
    check(f"Nuvio starts ({name})", until(lambda: nuvio.shows("View Details") or row(THEIRS), 40), nuvio.flags)
    nuvio.hands.fill()


def row(name):
    """The title of a row that is on the screen as a whole."""
    return next((n for n in nuvio.screen() if name == n["text"].split(" - ")[0] and 0 < n["box"][1] and n["box"][3] < nuvio.size()[1]), None)


def places():
    """Where the titles of the rows are, as far as they are on the screen as a whole."""
    height = nuvio.size()[1]
    titles = [(node["text"].split(" - ")[0], node["box"]) for node in nuvio.screen()]
    return {name: box for name, box in titles if name in NAMES and 0 < box[1] and box[3] < height}


def moves(turn):
    """Turns the wheel and waits until the home stands still again. Says whether it has moved, for which a busy computer needs a moment."""
    before = places()
    turn()
    until(lambda: places() != before, 1.5)
    now, still, end = places(), 0, time.time() + 15
    while still < 3 and time.time() < end:
        time.sleep(0.12)
        still = still + 1 if now == (now := places()) else 0
    return now != before


def top():
    """Goes to the top of the home, where the wheel moves nothing any more."""
    nuvio.hands.move(700, 400)
    while moves(lambda: nuvio.hands.click(4, 10)):
        pass


def onward():
    """Goes down the home, and from its end back to the top, where a new row can have come in the meantime."""
    if not moves(nuvio.wheel):
        top()


def rows():
    """The titles of all rows, from the top to the bottom of the home."""
    top()
    names = []
    for _ in range(14):
        names += [name for name, box in sorted(places().items(), key=lambda place: place[1][1]) if name not in names]
        if "New" in names and THEIRS in names or not moves(nuvio.wheel):
            break
    return names


def has(*names):
    """Whether these are the rows of the home. On a busy computer it takes a moment until they are."""
    return until(lambda: rows() == list(names), 15)


def asked():
    """What the made-up services were asked."""
    return [line for line in json.load(urllib.request.urlopen(f"{site['trackers']}/asked", timeout=5)) if not line.startswith("/cover/")]


def home_settings():
    """What Nuvio keeps about the rows of its home."""
    file = next(iter(nuvio.kept.glob("nuvio_home_catalog_settings*.properties")), None)
    line = next((x for x in file.read_text(encoding="utf-8").splitlines() if "heroEnabled" in x), "") if file else ""
    return {item["key"]: item for item in json.loads(line.split("=", 1)[1].replace("\\:", ":").replace("\\=", "=").replace('\\\\"', '\\"'))["items"]} if line else {}


def watched(*titles):
    """A history for Nuvio, the newest first."""
    now = int(time.time() * 1000)
    entry = lambda i, id, name: {
        "contentType": "series", "parentMetaType": "series", "parentMetaId": id, "videoId": f"{id}:1:1", "title": name, "seasonNumber": 1, "episodeNumber": 1,
        "lastPositionMs": 600_000, "durationMs": 1_500_000, "lastUpdatedEpochMs": now - i * 86_400_000}
    return {"nuvio_watch_progress": "watch_progress_1=" + json.dumps({"entries": [entry(i, *title) for i, title in enumerate(titles)]})}


def nothing_is_missing():
    check("nothing is missing", not nuvio.flags(), nuvio.flags)
    check("no exception was thrown", not nuvio.said("at study.") and not nuvio.said("Exception in thread"), nuvio.said_in)


def first(click=True):
    """Clicks on the poster of the first title in the first row. When the mouse only rests there, Nuvio shows a preview."""
    title = row(ROW)["box"]
    card = min((n for n in nuvio.screen() if n["box"][1] > title[3] and n["box"][0] >= title[0] - 5 and (n["text"] or n["label"])), key=lambda n: (n["box"][0], n["box"][1]))
    nuvio.hands.move(int(card["box"][0]) + 60, int(title[3]) + 110)
    if click:
        nuvio.hands.click()


# ---- The checks ----


def off():
    """The accounts alone switch nothing on."""
    start("off", KEYS, watched(("tt0000001", "Test series")))
    check("the home has the rows of the addon and nothing else", has("Continue Watching", THEIRS, "New"), rows)
    check("no numbers", not any("Level 45" in text for text in seen()), seen)
    check("no service was asked for anything", not asked(), asked)


def recommended():
    """Rows with recommendations, where somebody wants them."""
    history = watched(("tt0000001", "Test series"), ("tt0001005", "Rooftop Radio"))
    start("rows", KEYS + ROWS, history)
    check("the recommendations are there", until(lambda: row(ROW) or onward(), 20), seen)
    check("before the rows of the addon", has("Continue Watching", ROW, THEIRS, "New"), rows)
    check("their row is the first one in Nuvio's settings for the home", until(lambda: home_settings().get("server:nuvigo:row:both", {}).get("order") == 0, 5), home_settings)
    pictures = lambda: [key for key, row in home_settings().items() if row["heroSourceEnabled"]]
    check("and leaves the large pictures to two others", until(lambda: pictures() == ["test.addon:series:popular", "test.addon:series:new"], 3), home_settings)
    kept = home_settings()
    told = lambda: json.loads((nuvio.mod / "data/advice/seen.json").read_text()) if (nuvio.mod / "data/advice/seen.json").exists() else []
    check("the program knows what was watched", until(lambda: [t["id"] for t in told()] == ["tt0000001", "tt0001005"], 10), told)
    first_list = nuvio.mod / "data/advice/row.both.json"
    check("and has waited for it with the very first list", json.loads(first_list.read_text())["value"].get("blind") is False, first_list.read_text()[:300])
    top()
    until(lambda: row(ROW) or onward(), 8)
    time.sleep(1)
    picture("row")
    # Its title does the same as the button at the end of the line.
    nuvio.press(*row(ROW)["box"])
    check("all of them open on a page", until(lambda: nuvio.shows("Back") and len(seen()) > 12, 8), seen)
    time.sleep(1)
    picture("all")
    check("Nuvio ends well", nuvio.quit(), nuvio.said_in)
    nuvio.close()
    # Somebody moves the row behind the others and gives it a name.
    kept["server:nuvigo:row:both"] |= {"order": 9, "customTitle": "For me"}
    own = {"heroEnabled": True, "items": list(kept.values())}
    file = next(nuvio.kept.glob("nuvio_home_catalog_settings*.properties"))
    name = next(line.split("=")[0] for line in file.read_text(encoding="utf-8").splitlines() if "heroEnabled" in line)
    start("rows", KEYS + ROWS, history | {file.stem: f"{name}=" + json.dumps(own)})
    check("without it the home has the others", has("Continue Watching", THEIRS, "New"), rows)
    check("and it is where it was put, with its name", until(lambda: row("For me") or onward(), 8), seen)


def account():
    """The order of the rows also comes from the account, which knows nothing of ours."""
    def home(*keys):
        items = [{"key": key, "customTitle": "", "enabled": True, "heroSourceEnabled": "nuvigo" not in key, "order": order} for order, key in enumerate(keys)]
        return {"nuvio_home_catalog_settings": "home_catalog_settings_1=" + json.dumps({"heroEnabled": True, "items": items})}
    order = lambda: sorted(home_settings(), key=lambda key: home_settings()[key]["order"])
    popular, new, ours = "test.addon:series:popular", "test.addon:series:new", "server:nuvigo:row:both"
    for name, before, after in (("first", [popular, new], [ours, popular, new]), ("moved", [popular, ours, new], [popular, ours, new])):
        start(f"account-{name}", KEYS + ROWS, home(*before), java='"-Dprobe.account=4"')
        check(f"the account has an order as well ({name})", until(lambda: nuvio.said("the account has given its order"), 20), nuvio.said_in)
        check("our row is where it belongs", until(lambda: order() == after, 5), order)
        time.sleep(2)
        check("and it stays there", order() == after, order)
        nuvio.close()


def numbers():
    """Next to the title of the first row."""
    start("numbers", KEYS + NUMBERS + ROWS)
    check("the numbers are there", until(lambda: nuvio.shows(SOME, ROW), 15), seen)
    time.sleep(1)
    title, text, button = row(ROW)["box"], nuvio.find(SOME)["box"], next(n["box"] for n in nuvio.screen() if "View All" in (n["label"], n["text"]))
    middle = lambda box: (box[1] + box[3]) / 2
    check("in the line of the first title", abs(middle(title) - middle(text)) <= 2, (title, text))
    check("before the button at its end", title[0] < text[0] and text[2] <= button[0] <= text[2] + 24, (text, button))
    picture("numbers")
    nuvio.resize((720, 720))
    check("they are shorter in a small window", until(lambda: any("45" in x and "21" in x and len(x) < len(SOME) for x in seen()), 5), seen)
    time.sleep(1)
    picture("numbers-small")


def title():
    """The line on the page of a title, in both layouts."""
    start("title", KEYS + ROWS + TITLES)
    until(lambda: row(ROW), 15)
    check("posters say how much of a title somebody knows", until(lambda: any("% known" in text for text in seen()) or onward(), 8), seen)
    time.sleep(1)
    picture("posters")
    nuvio.press(*row(ROW)["box"])
    check("on the page with all of them, too", until(lambda: nuvio.shows("Back") and sum("% known" in text for text in seen()) > 4, 8), seen)
    time.sleep(1)
    picture("all")
    nuvio.click("Back")
    until(lambda: row(ROW), 5)
    time.sleep(1)  # until the other page is gone
    for _ in range(2):  # after "Back", Nuvio shows no preview the first time
        nuvio.hands.move(700, 60)
        time.sleep(0.5)
        first(click=False)
    check("Nuvio's preview says it, too", until(lambda: any(re.search(r"\d{4} · \d+ % known\n", text) for text in seen()), 8), seen)
    time.sleep(0.6)
    picture("preview")
    # Nuvio saves the year with a title, also in the account. Nothing of ours may go with it.
    nuvio.click("Add to library")
    library = lambda: "".join(read(file) for file in nuvio.kept.glob("nuvio_library*") if file.is_file())
    check("a title gets into the library", until(lambda: "releaseInfo" in library(), 8), library)
    check("with its year and nothing else", re.search(r'"releaseInfo"\\?:"\d{4}"', library()) and "known" not in library(), library)
    nuvio.hands.move(700, 60)
    until(lambda: not nuvio.shows("Add to library"), 5)
    first()
    line = lambda: next((n for n in nuvio.screen() if n["text"].startswith("Jiten ")), None)
    check("the page of a title has a line about its Japanese", until(line, 10), seen)
    time.sleep(1)
    picture("title")
    print(f"      {line() and line()['text']}", flush=True)
    opened = nuvio.out / "opened.txt"
    nuvio.press(*line()["box"])
    check("a click opens it at Jiten", until(lambda: opened.exists() and opened.read_text().startswith("https://jiten.moe/decks/media/"), 5), lambda: opened.exists() and opened.read_text())
    nuvio.resize(settings.NARROW)
    check("it is there in a small window, too", until(line, 5), seen)
    time.sleep(1)
    picture("title-small")


def switches():
    """Everything is switched on and off in Nuvio's settings while it runs."""
    start("switches", KEYS)
    nuvio.start()
    nuvio.ours()
    nuvio.scroll("Recommendations and stats")
    nuvio.click("Recommendations and stats")
    until(lambda: nuvio.shows("Recommend what to watch"))
    time.sleep(0.6)
    picture("page-off")
    check("the page is short while everything is off", not nuvio.shows("Based on") and not nuvio.shows("Level"), seen)
    nuvio.click("Recommend what to watch")
    check("then it has what can be chosen", until(lambda: nuvio.shows("Based on"), 5), seen)
    nuvio.scroll("Show a few numbers")
    nuvio.click("Show a few numbers")
    until(lambda: nuvio.shows("Days in a row"), 5)
    time.sleep(0.6)
    picture("page-on")
    nuvio.tab("Home")
    check("the home has the recommendations without a new start", until(lambda: row(ROW), 20), seen)
    check("and the numbers", until(lambda: nuvio.shows(SOME), 10), seen)
    picture("switched-on")
    text = read(nuvio.config)
    check("the file has both switches", text.count("enabled = true") == 2, text)
    nuvio.config.write_text(text.replace('"test-key-0001"', '""'), encoding="utf-8")
    check("with Jiten alone, the number is that of the words", until(lambda: nuvio.shows("6,120 words") and not nuvio.shows(SOME), 15), seen)
    nuvio.config.write_text(text.replace("enabled = true", "enabled = false"), encoding="utf-8")
    check("switched off, they are gone", until(lambda: not row(ROW) and not any("Level 45" in x for x in seen()), 15), seen)
    check("and the rows of the addon are as before", has(THEIRS, "New"), rows)


ALL = {"off": off, "rows": recommended, "account": account, "numbers": numbers, "title": title, "switches": switches}


def main():
    global site, path
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--nuvio", metavar="PATH")
    options.add_argument("--version", default="*", metavar="0.1.45-beta")
    options.add_argument("--only", nargs="+", choices=ALL, default=list(ALL), metavar="CHECK", help=", ".join(ALL))
    chosen = options.parse_args()
    if not settings.PROGRAM.exists() or not settings.PROBE.exists():
        sys.exit("Build it first: agent/build.sh && cargo build")
    downloaded = [f.parent for f in ROOT.glob(f"target/player-check*/mod/data/nuvio/{chosen.version}/complete")]
    path = Path(chosen.nuvio).resolve() if chosen.nuvio else max(downloaded, key=os.path.getmtime, default=None)
    if not path or not path.is_dir():
        sys.exit("There is no such Nuvio. Run tests/player/check.py first, which downloads one, or give an unpacked one with --nuvio PATH.")
    started = time.time()
    for name in chosen.only:
        # Each has a Nuvio, a home, services and a folder of its own, so they can run side by side.
        settings.OUT = OUT / name
        shutil.rmtree(settings.OUT, ignore_errors=True)
        (settings.OUT / "pictures").mkdir(parents=True)
        services = subprocess.Popen(["node", ROOT / "tests/tv/trackers.mjs"], stdout=subprocess.PIPE, text=True)
        site = json.loads(services.stdout.readline())
        try:
            ALL[name]()
            nothing_is_missing()
        except Exception as error:
            check(f"{name} runs to its end", False, f"{type(error).__name__}: {error}")
        finally:
            nuvio.close()
            services.kill()
    print(f"\n{len(settings.passed)} passed, {len(settings.failed)} failed, {time.time() - started:.0f} seconds. Pictures and logs: {OUT}")
    sys.exit(1 if settings.failed or not settings.passed else 0)


if __name__ == "__main__":
    main()
