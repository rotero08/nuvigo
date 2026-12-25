#!/usr/bin/env python3
"""Takes the pictures of the README in the real Nuvio, with an Anki and trackers that are only stand-ins. Linux only.

    python3 tests/player/pictures.py FOLDER --nuvio PATH [NAME ...]

FOLDER has `film.mkv` and, in `mod/data`, the free dictionaries that `nuvigo dict get` adds. The film is a part of
Sintel (© Blender Foundation, CC BY 3.0) from 1:40 on, with its subtitles in Japanese, English, German, French and
Chinese in this order. The pictures are in FOLDER/pictures, twice as sharp as the window is large. `video` records a
short session instead, as FOLDER/pictures/video.mkv, and in video.json when what happened
and where the pointer was, which is not in the recording.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time
import traceback
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check  # noqa: E402
import driver  # noqa: E402
import files  # noqa: E402
from check import configure, js, key, open_page, pause  # noqa: E402
from driver import until  # noqa: E402

CONFIG = """
[anki]
enabled = true
url = "http://127.0.0.1:{anki}"
profile = "test"
[anki.profiles.test.term]
deck = "Mining"
model = "Mining"
[anki.profiles.test.term.fields]
Word = "{{expression}}"
[updates]
nuvio = "off"
self = "off"
[nuvio]
path = '{nuvio}'
"""
# Where the accent of the words in the pictures falls.
PITCH = {"探す": ("さがす", 0), "来る": ("くる", 1), "門番": ("もんばん", 1), "一人旅": ("ひとりたび", 3), "大切": ("たいせつ", 0)}
SCALE = 2


class Hands(driver.Real):
    """Points in the measures of the page, and can take its time."""

    at = (0, 0)

    def __init__(self, display):
        super().__init__(display)
        self.way = []

    def move(self, x, y):
        self.at = x, y
        super().move(x * SCALE, y * SCALE)

    def glide(self, x, y, seconds=0.7):
        """The way a hand moves: slow at both ends."""
        (left, top), steps = self.at, max(int(seconds * 60), 1)
        for step in range(1, steps + 1):
            part = step / steps
            part = part * part * (3 - 2 * part)
            here = left + (x - left) * part, top + (y - top) * part
            self.way.append((time.time(), *here))
            self.test.XTestFakeMotionEvent(self.display, -1, round(here[0] * SCALE), round(here[1] * SCALE), 0)
            self.flush(seconds / steps)
        self.at = x, y

    def click(self, button=1, times=1):
        self.way.append((time.time(), *self.at, "click"))
        super().click(button, times)


def accents(file):
    words = [[word, "pitch", {"reading": reading, "pitches": [{"position": place}]}] for word, (reading, place) in PITCH.items()]
    with zipfile.ZipFile(file, "w") as out:
        out.writestr("index.json", json.dumps({"title": "Pitch accents", "format": 3, "revision": "1"}))
        out.writestr("term_meta_bank_1.json", json.dumps(words))
    return file


def at(seconds):
    check.nuvio.mpv("seek", seconds, "absolute+exact")
    time.sleep(0.5)
    until(lambda: check.nuvio.get("seeking") is False)


def still(seconds):
    """A moment of the film, paused and without Nuvio's controls."""
    js("panel.open && panel.close(), closePopup(), closeMenu(), closeList(), 0")
    at(seconds)
    pause(True)
    check.nuvio.hands.move(1180, 200)
    until(lambda: js("nuvio.classList.contains('chrome-hidden')"), 8)


def word(text, slot="primary"):
    """Points at the first letter of a word."""
    i = js(f"subs.{slot}.chars.map(c => c ? c.textContent : ' ').join('').indexOf({text!r})")
    assert i >= 0, f"no {text} in the subtitle"
    check.go(f"letter({i}, {slot!r})")
    assert until(lambda: js("popup.open")), f"no popup for {text}"
    time.sleep(0.5)


# ---- The pictures ----


def popup():
    still(36)
    word("探して")
    check.picture("popup")


def subtitles():
    """Both subtitles, and the list of lines."""
    configure('\n[subtitle.secondary]\nvisibility = "always"\n')
    # Of a subtitle inside of the film, the list has what was read so far.
    for seconds in (8, 13, 19, 23, 26, 31, 36):
        at(seconds)
    still(32)
    key("Ctrl+e")
    until(lambda: js("list.rows.length") >= 6)
    check.nuvio.hands.move(420, 300)
    time.sleep(0.4)
    check.picture("subtitles")
    configure()


def panel():
    """The settings next to the film, with the popup that shows how it looks."""
    still(36)
    open_page("Popup")
    until(lambda: js("popup.open && popup.sample"))
    time.sleep(0.6)
    check.picture("panel")


def languages():
    """The same scene for others."""
    for language, track, seconds, chosen in (("de", 3, 14, "vergossen"), ("fr", 4, 54, "souvienne"), ("zh", 5, 36, "寻找")):
        configure(f'\n[search]\nlanguage = "{language}"\n[popup]\nwidth = 400\nheight = 270\n')
        still(seconds)
        check.nuvio.mpv("set_property", "sid", track)
        until(lambda: chosen in js("subs.primary.text"))
        word(chosen)
        check.picture(language)
    check.nuvio.mpv("set_property", "sid", 1)
    configure()


def video():
    """A minute with a film: a word, a card, the translation, the list and the settings."""
    nuvio, hands, times = check.nuvio, check.nuvio.hands, {}
    configure('\n[search]\npause-on-hover = true\n')
    for seconds in (8, 13, 19, 23, 26):
        at(seconds)
    still(28.6)
    width, height = driver.SIZE
    camera = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-y", "-copyts", "-f", "x11grab", "-draw_mouse", "0", "-framerate", "30", "-video_size", f"{width}x{height}", "-i", nuvio.display.name, "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", check.PICTURES / "video.mkv"],
        stdin=subprocess.PIPE,
    )
    time.sleep(1.5)
    scene = lambda name: times.setdefault(name, time.time())
    film = lambda: nuvio.get("time-pos")
    middle = lambda selector: js(f"spot({selector!r})")
    scene("start")
    pause(False)
    until(lambda: film() >= 34.6, 12)
    scene("word")
    # The subtitle makes room for Nuvio's controls, which come with the pointer.
    hands.glide(900, 460, 0.5)
    until(lambda: js("subs.primary.text").startswith("探"))
    time.sleep(0.35)
    hands.glide(*js("letter(0)"), 0.7)
    until(lambda: js("popup.open"))
    time.sleep(2.4)
    scene("card")
    hands.glide(*middle('[data-do="add"]'), 0.8)
    time.sleep(0.3)
    hands.click()
    until(lambda: nuvio.anki.notes, 8)
    time.sleep(2)
    key("Escape")
    hands.glide(1000, 420, 0.6)
    pause(False)
    until(lambda: film() >= 38.4, 12)
    scene("second")
    hands.glide(640, 70, 0.8)
    time.sleep(2.6)
    hands.glide(900, 330, 0.7)
    until(lambda: film() >= 43.6, 12)
    scene("list")
    key("Ctrl+e")
    time.sleep(1.6)
    hands.glide(*middle(".line:nth-child(3)"), 0.8)
    time.sleep(0.4)
    hands.click()
    time.sleep(2.4)
    key("Escape")
    until(lambda: not js("list.open"))
    pause(True)
    scene("settings")
    key("Ctrl+comma")
    until(lambda: js("panel.open"))
    time.sleep(1.2)
    page = "[...panel.pages.children].find(p => p.textContent.startsWith('Popup'))"
    hands.glide(*js(f"middle({page}.getBoundingClientRect())"), 0.7)
    hands.click()
    until(lambda: js("popup.open && popup.sample"))
    time.sleep(1)
    for text in ("Light", "Dark"):
        hands.glide(*js(f"middle([...panel.sheet.querySelectorAll('button, label, span')].find(b => b.textContent.trim() === {text!r}).getBoundingClientRect())"), 0.6)
        hands.click()
        time.sleep(1.4)
    scene("end")
    time.sleep(0.5)
    camera.communicate(b"q", timeout=20)
    (check.PICTURES / "video.json").write_text(json.dumps({"scenes": times, "way": hands.way}))
    configure()


NAMES = {f.__name__: f for f in (popup, subtitles, panel, languages, video)}


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("folder", type=Path)
    options.add_argument("--nuvio", required=True)
    options.add_argument("names", nargs="*", metavar="NAME")
    chosen = options.parse_args()
    out = check.OUT = chosen.folder.resolve()
    check.HOME, check.MOD, check.PICTURES = out / "home", out / "mod", out / "pictures"
    for folder in (check.HOME, check.MOD / "cache", check.MOD / "run"):
        shutil.rmtree(folder, ignore_errors=True)
    for folder in (check.HOME, check.PICTURES):
        folder.mkdir(parents=True, exist_ok=True)
    files.VIDEO, check.CONFIG = out / "film.mkv", CONFIG
    driver.SIZE, driver.Real = (1280 * SCALE, 720 * SCALE), Hands
    os.environ |= {"GDK_SCALE": str(SCALE), "XCURSOR_SIZE": "32"}
    check.Nuvio.dictionary = staticmethod(lambda *_: accents(out / "accents.zip"))
    nuvio = check.nuvio = check.Nuvio(os.path.abspath(chosen.nuvio), {})
    try:
        if nuvio.wait():
            for name in chosen.names or NAMES:
                NAMES[name]()
                print(name, flush=True)
            print("flags", nuvio.raised())
    except Exception:
        traceback.print_exc()
    finally:
        nuvio.close()
        sys.stdout.flush()
        os._exit(0)


if __name__ == "__main__":
    main()
