#!/usr/bin/env python3
"""Starts the real Nuvio with this build of Nuvigo and uses the study tools in it.

    agent/build.sh && cargo build
    python3 tests/player/check.py                          the newest Nuvio, which is downloaded and kept
    python3 tests/player/check.py --version 0.1.44-beta    another version
    python3 tests/player/check.py --nuvio PATH             your own copy: a program, an AppImage or an unpacked folder
    python3 tests/player/check.py --only lookup keys       some of the checks
    python3 tests/player/check.py --part 1/2               the first half, while another terminal runs --part 2/2
    python3 tests/player/check.py --keep                   leaves it open afterwards
    python3 tests/player/check.py --js 'popup.open'        runs code in the page of the one that was left open

Nuvio plays a test video without an account, with a home, a display and an Anki of its own.
Pictures and logs are in target/player-check, or in target/player-check-1 for the first part.
"""
import argparse
import json
import os
import platform
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.request
from pathlib import Path

import driver
import files
import installer
import standins
from driver import read, until

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target" / "player-check"
HOME, MOD, PICTURES = OUT / "home", OUT / "mod", OUT / "pictures"
WINDOWS, LINUX = os.name == "nt", sys.platform.startswith("linux")
PROGRAM = ROOT / "target" / "debug" / ("nuvigo.exe" if WINDOWS else "nuvigo")

CONFIG = """
[anki]
enabled = true
url = "http://127.0.0.1:{anki}"
profile = "test"
[anki.profiles.test]
tags = ["shows::{{show}}"]
[anki.profiles.test.term]
deck = "Mining"
model = "Mining"
[anki.profiles.test.term.fields]
Word = "{{expression}}"
Reading = "{{reading}}"
Sentence = "{{cloze-prefix}}<b>{{cloze-body}}</b>{{cloze-suffix}}"
Audio = "{{audio}}"
SentenceAudio = "{{audio-media}}"
Picture = "{{screenshot-video:max-width=400}}"
Video = "{{video}}"
Selection = "{{selection}}"
Glossary = "{{glossary}}"
Frequency = "{{frequencies}}"
Pitch = "{{pitch-positions}}"
Translation = "{{sentence-2}}"
[anki.profiles.test.kanji]
deck = "Mining"
model = "Kanji"
[anki.profiles.test.kanji.fields]
Front = "{{character}}"
Back = "{{onyomi}} {{kunyomi}} {{stroke-count}} {{glossary}}"
[[audio.sources]]
name = "Test voices"
url = "http://127.0.0.1:{site}/list?term={{term}}&reading={{reading}}"
type = "json"
[updates]
nuvio = "off"
self = "off"
[nuvio]
path = '{nuvio}'
[developer]
project = '{project}'
"""


class Nuvio:
    """The running player, with the ways to look into it."""

    def __init__(self, path, release):
        """`path` is a copy of Nuvio. Without one, Nuvigo downloads `release`."""
        self.path = path
        self.anki, self.site, self.page, self.trackers = standins.Anki(), standins.Site(), standins.Page(), standins.Trackers()
        self.site.releases = [release]
        self.js = self.page.js
        (OUT / "port").write_text(str(self.page.port))
        MOD.joinpath("config").mkdir(parents=True, exist_ok=True)
        self.config = MOD / "config" / "config.toml"
        self.settings = CONFIG.format(anki=self.anki.port, site=self.site.port, nuvio=path, project=ROOT)
        if LINUX:
            # Xvfb has no refresh rate. mpv 0.41 asks for it again and again then, and hardly gets to draw.
            self.settings += "[mpv.options]\ndisplay-fps-override = 60\n"
        self.config.write_text(self.settings, encoding="utf-8")
        web = OUT / "web"
        web.mkdir(exist_ok=True)
        source = ROOT / "assets" / "web"
        script, end = (source / "study.js").read_text(encoding="utf-8"), "connect();\n})();"
        assert script.count(end) == 1, "study.js ends in another way"
        harness = (files.HERE / "harness.js").read_text(encoding="utf-8").replace("${HARNESS}", str(self.page.port))
        (web / "study.js").write_text(script.replace(end, f"{harness}\n{end}"), encoding="utf-8")
        shutil.copy(source / "study.css", web)

        self.log = open(OUT / "nuvio.txt", "wb")
        self.environment = {
            **os.environ,
            "HOME": str(HOME),
            "STUDY_TOOLS_HOME": str(MOD),
            "STUDY_TOOLS_WEB": str(web),
            "STUDY_TOOLS_DEBUG": "1",
            "STUDY_TOOLS_GITHUB": f"http://127.0.0.1:{self.site.port}",
            "STUDY_TOOLS_ALONE": "1",
            "STUDY_TOOLS_TRACKERS": f"http://127.0.0.1:{self.trackers.port}",
            "NUVIO_MPV_AUDIO_DEVICE": "null",
            "NUVIO_DESKTOP_SMOKE_PLAYER_URL": f"http://127.0.0.1:{self.site.port}/test.mkv",
            # Where Java looks for the home folder, on every system.
            "JAVA_TOOL_OPTIONS": f'"-Duser.home={HOME}"',
        }
        if WINDOWS:
            self.environment |= {"APPDATA": str(HOME), "LOCALAPPDATA": str(HOME)}
        if sys.platform == "darwin" and "CI" in os.environ:
            library = OUT / "software_gl.dylib"
            subprocess.run(["cc", "-dynamiclib", "-Wno-deprecated-declarations", "-framework", "OpenGL", files.HERE / "software_gl.c", "-o", library], check=True)
            self.environment["STUDY_TOOLS_INSERT"] = str(library)
        self.display, command = None, []
        if LINUX:
            self.display = driver.Display(self.log)
            for name in ("WAYLAND_DISPLAY", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_BIN_HOME", "XDG_CURRENT_DESKTOP"):
                self.environment.pop(name, None)
            self.environment |= {"DISPLAY": self.display.name, "XDG_RUNTIME_DIR": self.display.folder, "GDK_BACKEND": "x11", "PULSE_SERVER": "none"}
            # Notifications go nowhere, instead of to the desktop of whoever runs this.
            self.environment["DBUS_SESSION_BUS_ADDRESS"] = "disabled:"
            if shutil.which("dbus-run-session"):
                command = ["dbus-run-session", "--"]
        self.run("dict", "add", self.dictionary("First", files.WORDS))
        self.process = subprocess.Popen([*command, PROGRAM, "run"], env=self.environment, stdout=self.log, stderr=self.log, start_new_session=True, cwd=OUT)

    def run(self, *arguments, **environment):
        """Another command of Nuvigo, with the same settings."""
        return subprocess.run([PROGRAM, *map(str, arguments)], env=self.environment | environment, capture_output=True, text=True, encoding="utf-8", timeout=60)

    def chosen(self):
        return ["--nuvio", self.path] if self.path else []

    @staticmethod
    def dictionary(title, words, language=None):
        file = OUT / f"{title}.zip"
        files.dictionary(file, title, words, language)
        return file

    def wait(self, simulated=False):
        """Until the video plays and both subtitles are chosen."""
        end = time.time() + (90 if self.path or any(MOD.glob("data/nuvio/*/complete")) else 600)
        plays, flagged = False, None
        while not plays and time.time() < end and self.process.poll() is None:
            try:
                plays = self.js("tracks.primary !== null && tracks.secondary !== null", 2)
            except (TimeoutError, RuntimeError):
                if self.raised() and flagged is None:
                    # More flags may follow while the video starts.
                    flagged = time.time()
                    end = min(end, flagged + 12)
        if not plays:
            print("FAIL  Nuvio plays with both subtitles", *self.raised(), sep="\n      ")
            print(f"See {OUT / 'nuvio.txt'} and {MOD / 'data' / 'log.txt'}")
            failed.append("Nuvio plays with both subtitles")
            return False
        self.hands = real = driver.Real(self.display.name) if LINUX else driver.Played(self.js)
        self.hands.fill()
        if LINUX and simulated:
            self.hands = driver.Played(self.js)
            self.hands.picture = real.picture
        return True

    @staticmethod
    def raised():
        state = MOD / "data" / "state.json"
        flags = json.loads(state.read_text(encoding="utf-8"))["flags"] if state.exists() else {}
        return [f"flag {flag['name']} in {version}: {flag['found']}" for version, raised in flags.items() for flag in raised]

    def mpv(self, *command):
        """A command for the player, past the mod."""
        request = json.dumps({"command": command, "request_id": 1}).encode() + b"\n"
        if WINDOWS:
            names = [n for n in os.listdir(r"\\.\pipe") if n.startswith("nuvigo-")]
            with open(rf"\\.\pipe\{names[-1]}", "r+b", buffering=0) as pipe:
                pipe.write(request)
                return self.answer(pipe)
        # Deep down in the folders the program gives its sockets a place with a short name.
        short = Path(self.environment.get("XDG_RUNTIME_DIR") or tempfile.gettempdir())
        with socket.socket(socket.AF_UNIX) as line:
            line.connect(str(max([*MOD.glob("run/mpv-*"), *short.glob("nuvigo-*/mpv-*")], key=os.path.getmtime)))
            line.sendall(request)
            with line.makefile("rb") as pipe:
                return self.answer(pipe)

    @staticmethod
    def answer(pipe):
        for line in pipe:
            answer = json.loads(line)
            if answer.get("request_id") == 1:
                return answer.get("data") if answer["error"] == "success" else f"ERROR {answer['error']}"
        return None

    def get(self, name):
        return self.mpv("get_property", name)

    def close(self):
        if WINDOWS:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.process.pid)], capture_output=True, check=False)
        else:
            driver.end(self.process)
        if self.display:
            self.display.close()


# ---- Words for the checks ----

nuvio: Nuvio
passed, failed = [], []


def js(code):
    return nuvio.js(code)


def check(what, value, seen=None):
    (passed if value else failed).append(what)
    print(f"{'pass' if value else 'FAIL'}  {what}{'' if value or seen is None else f'  (saw: {seen() if callable(seen) else seen})'}", flush=True)
    if not value:
        picture(f"failed-{len(failed)}")


def picture(name):
    time.sleep(0.4)
    nuvio.hands.picture(PICTURES / f"{name}.png")


def seek(to):
    """Jumps, and waits for the line that is spoken there. That takes longer on a slow computer."""
    nuvio.mpv("seek", to, "absolute+exact")
    time.sleep(0.15)
    ending = next((line[2][-4:] for line in files.LINES if line[0] <= to < line[1]), "")
    until(lambda: nuvio.get("seeking") is False and ending in js("`${subs.primary.text} ${subs.secondary.text}`"))


def pause(on):
    nuvio.mpv("set_property", "pause", on)
    until(lambda: js("paused") == on)


def go(code):
    """Moves the pointer to a place that the page knows, when it has stopped moving."""
    places = [None]

    def found():
        places.append(js(code))
        return places[-1] if places[-1] == places[-2] else None
    place = until(found)
    assert place, f"{code} is nowhere"
    nuvio.hands.move(*place)


def click(selector, button=1):
    go(f"spot({selector!r})")
    nuvio.hands.click(button)


def key(name):
    nuvio.hands.key(name)


def point(i, slot="primary"):
    """Points at a character of a subtitle, and waits for the popup."""
    go(f"letter({i}, {slot!r})")
    return until(lambda: js("popup.open"))


def aside():
    """Puts the pointer where neither the popup nor a line is, however large the window is."""
    nuvio.hands.move(*js("""(() => {
      const near = [...levels().map(one => one.node), subs.primary.node, subs.secondary.node].map(n => n.getBoundingClientRect());
      const free = ([x, y]) => near.every(b => x < b.left - 20 || x > b.right + 20 || y < b.top - 20 || y > b.bottom + 20);
      return [[0.5, 0.35], [0.02, 0.42], [0.85, 0.35], [0.5, 0.15], [0.02, 0.15]].map(([x, y]) => [Math.round(innerWidth * x), Math.round(innerHeight * y)]).find(free);
    })()"""))


def setting(path):
    value = tomllib.loads(read(nuvio.config))
    for name in path.split("."):
        value = value.get(name, {})
    return value


def configure(more=""):
    """Adds something to the settings and waits until it is in use. Without anything, they are as before."""
    js("config.old = true")
    nuvio.config.write_text(nuvio.settings + more, encoding="utf-8")
    until(lambda: not js("config.old || false"))


def add_card(press):
    """Adds a card and gives what Anki got."""
    before = len(nuvio.anki.notes)
    press()
    return nuvio.anki.notes[-1]["fields"] if until(lambda: len(nuvio.anki.notes) > before, 20) else None


def enter(text):
    """Puts another text into the field that has the keyboard."""
    key("Ctrl+a")
    nuvio.hands.type(text)


def drawn(what, box, colour, least):
    """Nuvio draws the page into the video by itself, so what is in the page is not always on the screen."""
    if nuvio.hands.real:
        share = lambda: nuvio.hands.share(js(f"(r => [r.left, r.top, r.right, r.bottom].map(Math.round))({box}.getBoundingClientRect())"), colour)
        check(f"on the screen: {what}", until(lambda: share() >= least), share)


# ---- The checks ----


def drawing():
    window, white = (27, 28, 32), (255, 255, 255)
    point(0)
    drawn("the popup", "popup.node", window, 0.5)
    js("closePopup(), 0")
    nuvio.hands.move(640, 100)
    seek(8)
    pause(False)
    check("a video without controls", until(lambda: js("nuvio.classList.contains('chrome-hidden')"), 20))
    until(lambda: js("subs.primary.text").startswith("食べ"), 8)
    # One from the middle, where Nuvio's controls have nothing white.
    drawn("a new line while the video plays", "subs.primary.chars[7]", white, 0.1)
    picture("playing")
    key("Ctrl+s")
    drawn("the menu while the video plays", "menu.node", window, 0.5)
    key("Escape")
    until(lambda: (nuvio.get("time-pos") or 0) > 18.3, 8)
    if nuvio.hands.real:
        check("no line on the screen between two lines", until(lambda: nuvio.hands.share((440, 600, 840, 700), white) < 0.02, 0.5), lambda: nuvio.hands.share((440, 600, 840, 700), white))
    before = lambda: js("shown[shown.findLastIndex(text => text.startsWith('彼女')) - 1]")
    check("nor in the page", until(lambda: before() is not None, 8) is True and before() == "", lambda: js("shown"))


def in_memory():
    sizes = [nuvio.get(f"demuxer-max-{side}bytes") for side in ("", "back-")]
    check("as much stays in memory of what was seen as of what comes", sizes == [300 * 2**20] * 2, sizes)


def controls():
    seek(14)
    pause(True)
    nuvio.hands.move(640, 100)
    low = "subs.primary.node.getBoundingClientRect().bottom"
    bar = "document.getElementById('seek').getBoundingClientRect().top"
    check("a line is above Nuvio's controls", until(lambda: js(f"!nuvio.classList.contains('chrome-hidden') && {low} <= {bar}")), lambda: js(f"[{low}, {bar}]"))
    until(lambda: js("nuvio.classList.contains('chrome-hidden')"), 8)
    check("and lower without them", until(lambda: js(f"{low} > {bar}")), lambda: js(f"[{low}, {bar}]"))
    point(0)
    # They fade out, and that can take longer than the popup.
    quiet, seen = lambda: js(f"{low} > {bar} && getComputedStyle(document.querySelector('.progress')).opacity < 0.5"), lambda: js(f"[{low}, {bar}, document.documentElement.className]")
    check("under the pointer the controls keep away", until(quiet), seen)
    time.sleep(0.4)
    check("and the line stays where it is", quiet(), seen)
    key("Escape")
    nuvio.hands.move(640, 100)
    check("afterwards they are back", until(lambda: js(f"{low} <= {bar} && !document.documentElement.classList.contains('study-quiet')")), lambda: js(f"[{low}, {bar}]"))
    configure('\n[subtitle.secondary]\nvisibility = "always"\nsize = 0.08\n')
    top = "subs.secondary.node.getBoundingClientRect().top"
    button = "Math.max(...[...document.querySelectorAll('.header-button')].map(b => b.getBoundingClientRect().bottom))"
    nuvio.hands.move(640, 300)
    nuvio.hands.move(640, 310)
    check("a long line at the top is below Nuvio's buttons", until(lambda: js(f"!nuvio.classList.contains('chrome-hidden') && {top} >= {button}")), lambda: js(f"[{top}, {button}]"))
    until(lambda: js("nuvio.classList.contains('chrome-hidden')"), 8)
    check("and higher without them", until(lambda: js(f"{top} < {button}")), lambda: js(f"[{top}, {button}]"))
    configure()


def lookup():
    check("pointing at a word opens the popup", point(0) and js("view().name") == "食べる", lambda: js("view()?.name"))
    labels = js("[...popup.node.querySelectorAll('.chips .chip')].map(n => [n.className, n.textContent, n.getBoundingClientRect().height])")
    check("its labels have one height, the accent too", len(labels) > 1 and labels[-1][:2] == ["chip pitch", "First たべる 2"] and max(h for *_, h in labels) - min(h for *_, h in labels) < 0.1, labels)
    accent = js("[...popup.node.querySelectorAll('.accent span')].map(n => n.textContent + (n.matches('.high') ? '+' : '') + (n.matches('.drop') ? '!' : ''))")
    check("which has a line over the high part, up to the fall", accent == ["た", "べ+!", "る"], accent)
    picture("popup")
    go("letter(11)")
    check("another word takes its place", until(lambda: js("view()?.name") == "困る"), lambda: js("view()?.name"))
    point(0)
    until(lambda: js("view()?.name") == "食べる")
    click(".popup .expression a")
    check("a kanji in it shows the kanji", until(lambda: js("popup.views.length === 2 && view().node.querySelector('.entry').classList.contains('kanji')")))
    key("Escape")
    check("Escape goes back", until(lambda: js("popup.views.length === 1")))
    key("Escape")
    check("Escape closes the popup", until(lambda: not js("popup.open")))
    point(0)
    pause(False)
    check("playing closes the popup", until(lambda: not js("popup.open")))
    pause(True)
    point(0)
    seek(20)
    check("so does seeking", until(lambda: not js("popup.open")))


def card():
    # A video without a page of its own has no name. Nuvio gives it like this for all others.
    js("playerControls({ title: 'Test: Video', episodeText: 'S1E2' }), 0")
    point(0)
    if nuvio.hands.real:
        (x, y), (to, _) = js("where('to eat')"), js("where('eat')")
        nuvio.hands.move(x - 6, y)
        nuvio.hands.button(1, True)
        nuvio.hands.move(to + 14, y)
        nuvio.hands.button(1, False)
    else:
        js("(() => { const n = popup.node.querySelector('.gloss, li'); getSelection().selectAllChildren(n); return 0; })()")
    # A slow computer is still moving the mouse when the last command has returned.
    chosen = ""
    for _ in range(20):
        before, chosen = chosen, js("selectedText()")
        if chosen and chosen == before:
            break
        time.sleep(0.15)
    check("text in the popup can be selected", chosen)
    fields = add_card(lambda: key("Ctrl+d"))
    check("a card is added", fields)
    if not fields:
        return
    check("with the word, its reading and the selection", (fields["Word"], fields["Reading"], fields["Selection"]) == ("食べる", "たべる", chosen), fields)
    check("with the sentence, and the word marked in it", fields["Sentence"] == "<b>食べさせられなかったら</b>困るよね。", fields["Sentence"])
    check("with the other subtitle as translation", fields["Translation"] == files.LINES[2][3], fields["Translation"])
    check("with frequency and accent", "184" in fields["Frequency"] and "2" in fields["Pitch"], fields)
    for name, start in {"Audio": b"ID3", "SentenceAudio": None, "Picture": None, "Video": None}.items():
        file = re.search(r"nuvigo_[\w.-]+", fields[name])
        data = nuvio.anki.media.get(file[0], b"") if file else b""
        check(f"with media: {name}", len(data) > 500 and (start is None or data.startswith(start) or data[:1] == b"\xff"), fields[name])
        if name == "Video":
            check("which has a picture and sound", b"vide" in data and b"soun" in data, len(data))
    check("afterwards the button opens the card", until(lambda: js("view().can.terms[0].word === false")))
    # Anki already has a tag for this show, which is written in another way.
    tags = nuvio.anki.notes[-1]["tags"]
    check("with the show in its tag", tags == ["shows::Test_video"], tags)
    check("and the message says so", "shows::Test_video" in js("toasts.textContent"), lambda: js("toasts.textContent"))


def anki_closed():
    with_anki = nuvio.settings
    nuvio.settings = with_anki.replace(f"http://127.0.0.1:{nuvio.anki.port}", "http://127.0.0.1:9")
    configure()
    js("popup.open && closePopup(), 0")
    point(0)
    time.sleep(1)
    shown = js("[view().notice.textContent, [...popup.node.querySelectorAll('[data-do=add], [data-do=kana]')].filter(n => !n.hidden).length]")
    check("while Anki is closed, the popup has nothing of it and says nothing", shown == ["", 0], shown)
    nuvio.settings = with_anki
    configure()
    js("closePopup(), 0")
    point(0)
    check("and with it the button is there", until(lambda: js("!popup.node.querySelector('[data-do=add]').hidden")))


def kanji():
    point(0)
    js("popup.node.querySelector('.entry.kanji').scrollIntoView(), 0")
    fields = add_card(lambda: click(".entry.kanji [data-do=add]")) or {}
    told = js("[...popup.node.querySelectorAll('.entry.kanji .kanji-info')].map(n => n.textContent)")
    check("each dictionary says something about it", told and not any("[object" in text for text in told) and "[object" not in js("popup.node.textContent"), told)
    check("a card for a kanji", fields.get("Front") == "食" and all(part in fields["Back"] for part in ("ショク", "た.べる", "9", "eat")), fields)


def inside():
    """Words in a definition open popups of their own, one over the other."""
    names = lambda: js("levels().map(one => one.views.at(-1)?.name)")
    for way in ("click", "hover", "modifier"):
        configure(f'\n[search]\nnested = "{way}"\n')
        js("closePopup(), 0")
        point(11)
        until(lambda: js("view()?.name") == "困る")
        before = js("JSON.stringify(popup.node.getBoundingClientRect())")
        held = ["Shift"] if way == "modifier" else []

        def pick(text):
            go(f"where({text!r})")
            nuvio.hands.hold(held, True)
            if held:
                # Input inside the page tells of a key only with the next movement.
                go(f"where({text!r})")
            if way == "click":
                nuvio.hands.click()

        pick("映画")
        check(f"{way}: a word in a definition opens a popup of its own", until(lambda: names() == ["困る", "映画"]), names)
        places = js("levels().map(one => one.node.getBoundingClientRect()).map(r => [r.left, r.top, r.right, r.bottom])")
        word = js("popup.inner[0].origin.ranges[0].getBoundingClientRect().toJSON()")
        over, sub = places[1], js("subs.primary.node.getBoundingClientRect().toJSON()")
        check("the first one stays as it is", js("JSON.stringify(popup.node.getBoundingClientRect())") == before)
        check("the new one is next to the word, and the subtitle stays free", (over[3] <= word["top"] or over[1] >= word["bottom"]) and over[0] >= 0 and over[2] <= js("innerWidth") and over[3] <= sub["top"], (places, word, sub))
        pick("猫")
        check("and a word in that one another", until(lambda: names() == ["困る", "映画", "猫"]), names)
        if way == "click":
            picture("inside")
        nuvio.hands.hold(held, False)
        time.sleep(0.7)
        check("they stay while the pointer is in one of them", names() == ["困る", "映画", "猫"], names)
        if way == "click":
            go("(r => [Math.round(r.right - 30), Math.round(r.bottom - 12)])(popup.node.getBoundingClientRect())")
            nuvio.hands.click()
            check("a click in the first one closes those over it", until(lambda: names() == ["困る"]), names)
            pick("友達")
            check("and another word there opens another", until(lambda: names() == ["困る", "友達"]), names)
        elif way == "hover":
            key("Escape")
            check("Escape closes one after the other", until(lambda: names() == ["困る", "映画"]), names)
            key("Escape")
            check("down to the first", until(lambda: names() == ["困る"]) and js("popup.open"), names)
            pick("友達")
            until(lambda: names() == ["困る", "友達"])
        gone = lambda: not js("popup.open") and js("above.root.querySelectorAll('.popup').length") == 1
        aside()
        nuvio.hands.click()
        check("a click next to them closes all", until(gone), names)
        pause(True)
    # When the pointer has paused the video, they go as soon as it leaves them.
    configure('\n[search]\nnested = "hover"\npause-on-hover = true\n')
    pause(False)
    seek(14)
    point(11)
    until(lambda: js("view()?.name") == "困る")
    go("where('映画')")
    check("a popup in a popup while the video waits for the pointer", until(lambda: names() == ["困る", "映画"]), names)
    go("middle(popup.inner[0].node.getBoundingClientRect())")
    time.sleep(0.7)
    check("both stay while the pointer is in it", names() == ["困る", "映画"] and nuvio.get("pause") is True, names)
    aside()
    check("both go when it leaves, and the video goes on", until(lambda: gone() and nuvio.get("pause") is False, 1.5), lambda: (names(), nuvio.get("pause")))
    configure()
    pause(True)


def middle_click():
    configure('\n[search]\nmethod = "modifier"\nmiddle-click = true\n')
    go("letter(11)")
    time.sleep(0.6)
    check("without the key nothing opens", not js("popup.open"))
    nuvio.hands.click(2)
    check("the middle button looks a word up", until(lambda: js("view()?.name")) == "困る", lambda: js("view()?.name"))
    key("Escape")
    configure()


def sound():
    start, end = files.LINES[2][:2]
    for encoder in ["mpv"] + ["ffmpeg"] * bool(shutil.which("ffmpeg")):
        configure(f'\n[media]\naudio-format = "wav"\nencoder = "{encoder}"\n')
        point(11)
        fields = add_card(lambda: key("Ctrl+d")) or {}
        name = re.search(r"nuvigo_\w+\.wav", fields.get("SentenceAudio", ""))
        found = files.moment(nuvio.anki.media[name[0]]) if name else (0, 0)
        check(f"{encoder} records the right moment", abs(found[0] - start) < 0.05 and abs(found[1] - (end - start)) < 0.1, (found, fields.get("SentenceAudio")))
        nuvio.anki.notes.pop()
        key("Escape")
    configure()


READER = """import shutil, sys
shutil.copy(sys.argv[-1], sys.argv[1])
sys.stdout.buffer.write('窓を眺める'.encode())
"""


def ocr():
    script, given = OUT / "ocr.py", OUT / "ocr.png"
    script.write_text(READER, encoding="utf-8")
    given.unlink(missing_ok=True)
    configure(f"\n[ocr]\ncommand = ['{sys.executable}', '{script}', '{given}']\n")
    key("Ctrl+o")
    check("text in the picture can be marked", until(lambda: js("snip.open")))
    nuvio.hands.move(320, 180)
    nuvio.hands.button(1, True)
    nuvio.hands.move(640, 300)
    nuvio.hands.move(960, 540)
    nuvio.hands.button(1, False)
    check("what the OCR program reads is looked up", until(lambda: js("popup.open && view()?.name"), 8) == "窓", lambda: js("[popup.open, view()?.name, toasts.textContent]"))
    size = struct.unpack(">II", given.read_bytes()[16:24]) if given.exists() else None
    if nuvio.hands.real:
        # The window is twice as big as the video.
        check("it gets the marked part, as sharp as the video is", size == (320, 180), size)
    check("afterwards the page is as before", js("!document.documentElement.classList.contains('study-snip')"))
    key("Escape")
    configure()


def recordings():
    point(11)
    click("[data-do=audio]", 3)
    check("a right click lists the recordings", until(lambda: js("menu.open && menu.items.filter(i => i.label?.startsWith('Voice')).length === 2")))
    asked = lambda file: any(path.startswith(file) for path in nuvio.site.asked[before:])
    before = len(nuvio.site.asked)
    click(".menu [data-item=\"2\"]")
    check("and plays the chosen one", until(lambda: asked("/b.mp3")), lambda: nuvio.site.asked[before:])
    check("a page about the word is in the same menu", js("menu.items.at(-1).label") == "Look on forvo.com", lambda: js("menu.items.map(i => i.label)"))
    key("Escape")
    silent = '[[audio.sources]]\nname = "Silent"\nurl = "http://127.0.0.1:{}/silent?{{term}}"\n'.format(nuvio.site.port)
    js("config.old = true")
    # With another address for the list, the recordings have other ones as well and are loaded again.
    nuvio.config.write_text(nuvio.settings.replace("[[audio.sources]]", silent + "[[audio.sources]]", 1).replace("/list?", "/list?again&", 1), encoding="utf-8")
    until(lambda: not js("config.old || false"))
    before, start = len(nuvio.site.asked), time.monotonic()
    key("Ctrl+b")
    check("a source that does not answer is not waited for", until(lambda: asked("/a.mp3")) and time.monotonic() - start < 8, lambda: (nuvio.site.asked[before:], time.monotonic() - start))
    configure()


def definitions():
    seek(20)
    point(3)
    check("a word with two definitions", js("view().data.terms[0].definitions.length") == 2, lambda: js("view().name"))
    click(".entry .definition input")
    fields = add_card(lambda: key("Ctrl+d"))
    check("one that is not ticked stays off the card", fields and "calm" in fields["Glossary"] and "quiet" not in fields["Glossary"], fields)


def lines():
    go("letter(3)")
    nuvio.hands.click(times=2)
    check("a double click copies the line", until(lambda: js("[...toasts.children].some(t => t.textContent === 'Copied')")))
    check("and does not start the video", nuvio.get("pause") is True)
    time.sleep(0.4)
    nuvio.hands.click()
    check("a single click does", until(lambda: nuvio.get("pause") is False))
    pause(True)


def keys():
    text = lambda: nuvio.get("sub-text") or ""
    key("Ctrl+Left")
    check("previous line", until(lambda: text().startswith("（店員）")), text)
    key("Ctrl+Right")
    check("next line", until(lambda: text().startswith("食べ")), text)
    seek(15)
    key("Ctrl+space")
    check("the line again", until(lambda: nuvio.get("pause") is False and nuvio.get("time-pos") < 14.5), lambda: nuvio.get("time-pos"))
    pause(True)
    seek(14)
    before = js("config.subtitle.primary.size")
    key("Ctrl+2")
    check("larger text, also in the settings file", until(lambda: (setting("subtitle.primary.size") or 0) > before), lambda: setting("subtitle.primary"))
    key("Ctrl+1")
    readings = lambda: js("[...subs.primary.front.querySelectorAll('rt')].map(r => r.textContent)")
    key("Alt+a")
    check("readings above kanji", until(lambda: readings() == ["た", "こま"]), readings)
    picture("readings")
    key("Alt+a")
    until(lambda: not readings())
    shown = lambda: js("subs.primary.node.classList.contains('shown')")
    key("Ctrl+0")
    check("subtitles off", until(lambda: not shown()))
    key("Ctrl+0")
    check("and on", until(shown))
    key("Delete")
    check("controls off", until(lambda: js("document.documentElement.classList.contains('study-bare')")))
    key("Delete")


def second_subtitle():
    chosen = lambda: (nuvio.get("sid"), nuvio.get("secondary-sid"))
    first = chosen()
    check("the second subtitle is chosen by its language", first == (1, 2), first)
    check("the page draws both", until(lambda: js("[subs.primary.text, subs.secondary.text]") == list(files.LINES[2][2:])), lambda: js("[subs.primary.text, subs.secondary.text]"))
    check("mpv draws none", (nuvio.get("sub-visibility"), nuvio.get("secondary-sub-visibility")) == (False, False))
    check("Nuvio's own list has one of them selected", js("state.subtitleTracks.filter(t => t.selected).length") == 1, lambda: js("state.subtitleTracks"))
    key("Ctrl+x")
    check("both can be swapped", until(lambda: chosen() == (2, 1)), chosen)
    key("Ctrl+x")
    check("and back", until(lambda: chosen() == first), chosen)
    js("Promise.all([ask('swap'), ask('swap')]).then(() => 0)")
    check("and twice at once", chosen() == first, chosen)
    # Nuvio's own menu does this. mpv only writes an error then.
    nuvio.mpv("set_property", "sid", 2)
    check("in Nuvio's menu the second one can become the first one", until(lambda: chosen() == (2, 1)), chosen)
    nuvio.mpv("set_property", "sid", 1)
    check("and is the second one again after that", until(lambda: chosen() == first), chosen)
    offer = [{"url": f"http://127.0.0.1:{nuvio.site.port}/third.srt", "language": "spa", "display": "Third", "addonName": "Test addon"}]
    tell_agent("addon-subtitles", offer)
    menu = lambda label: js(f"menu.items.findIndex(i => i.label === {label!r})")
    for label, wanted in {"Off": lambda: chosen()[1] in (None, False), "Spanish": lambda: js("subs.secondary.text") == files.THIRD[2][2], "Automatic": lambda: chosen()[1] == 2}.items():
        key("Ctrl+s")
        until(lambda: js("menu.open"))
        picture("menu")
        click(f".menu [data-item=\"{menu(label)}\"]")
        check(f"second subtitle in the menu: {label}", until(wanted, 8), chosen)
        if label == "Spanish":
            js("list.slot = 'secondary', openList(), 0")
            check("the list has every line of a subtitle from an addon", until(lambda: js("list.rows.length") == 4), lambda: js("list.rows.length"))
            js("list.slot = 'primary', closeList(), 0")


def words_in_second():
    """The popup goes with the language that is learned, also when that subtitle waits for the pointer."""
    chosen = lambda: (nuvio.get("sid"), nuvio.get("secondary-sid"))
    shown = lambda: js("subs.secondary.node.classList.contains('shown')")
    nuvio.mpv("set_property", "sid", 2)
    try:
        check("next to a translation, the language that is learned is chosen", until(lambda: chosen() == (2, 1)), chosen)
        # During a pause mpv only reads them after that, which takes a while on a slow computer. Sometimes it leaves one
        # out until the video goes on or jumps.
        both = lambda: js("[subs.primary.text, subs.secondary.text]") == [files.LINES[2][3], files.LINES[2][2]]
        until(both, 5) or seek(14)
        check("it waits for the pointer", until(both, 12) and not shown(), lambda: js("[subs.primary.text, subs.secondary.text]"))
        nuvio.hands.move(640, 40)
        check("and is there when the pointer is near", until(shown))
        check("its words have the popup", point(11, "secondary") and js("view().name") == "困る", lambda: js("[popup.open, view()?.name]"))
        nuvio.hands.move(640, 400)
        time.sleep(0.4)
        check("it stays as long as the popup", shown() and js("popup.open"), lambda: js("popup.open"))
        picture("words-in-second")
        fields = add_card(lambda: key("Ctrl+d")) or {}
        check("the card has this line, and the other one as translation", (fields.get("Sentence"), fields.get("Translation")) == ("食べさせられなかったら<b>困る</b>よね。", files.LINES[2][3]), fields)
        key("Escape")
        until(lambda: not js("popup.open"))
        go("letter(8)")
        time.sleep(0.6)
        check("the translation has no popup", not js("popup.open"))
        key("Ctrl+Left")
        check("the keys for lines go by this one", until(lambda: (nuvio.get("secondary-sub-text") or "").startswith("（店員）")), lambda: nuvio.get("secondary-sub-text"))
        seek(14)
        key("Ctrl+e")
        check("and so does the list", until(lambda: js("list.slot") == "secondary" and any("食べ" in line[2] for line in js("list.lines"))), lambda: js("[list.slot, list.lines]"))
        check("which has no lines of the other one", {line[2] for line in js("list.lines")} <= {line[2] for line in files.LINES}, lambda: js("list.lines"))
        key("Ctrl+e")
    finally:
        # All that comes later needs them as they were.
        nuvio.mpv("set_property", "sid", 1)
        check("the first one has the words again", until(lambda: chosen() == (1, 2) and js("tracks.learned") == "primary"), lambda: js("tracks"))


def tell_agent(what, data):
    """Says something in the place of the agent, for what the test player of Nuvio does not do."""
    request = urllib.request.Request(f"{js('base')}/agent/{what}", json.dumps(data).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=10) as answer:
        return answer.read().decode()


def nuvios_switch():
    """Nuvio's V key. Its test player ignores it, so only our end can be checked."""
    number = js("Number(state ? 1 : 0)")
    check("Nuvio's switch is handled by us", tell_agent("visible", {"player": number, "visible": False}) == "handled")
    check("it hides the subtitles", until(lambda: not js("visible")))
    tell_agent("visible", {"player": number, "visible": True})
    check("and shows them again", until(lambda: js("visible")))
    check("mpv still draws none", nuvio.get("sub-visibility") is False)


def subtitle_list():
    margin = lambda: nuvio.get("video-margin-ratio-right") or 0
    key("Ctrl+e")
    # Of a subtitle inside the video, only the part that was read is known. Before mpv 0.42 it is what was shown.
    check("the list has the lines so far", until(lambda: js("list.rows.length") >= 3), lambda: js("list.rows.length"))
    check("the video makes room for it", until(lambda: margin() > 0.2), margin)
    picture("list")
    first, last = js("list.lines[0][0]"), js("list.lines.at(-1)[2].slice(0, 2)")
    click(".line:nth-child(1)")
    check("a click goes to the line", until(lambda: abs(nuvio.get("time-pos") - first) < 0.3), lambda: [first, nuvio.get("time-pos")])
    nuvio.hands.hold(["Ctrl"], True)
    click(".line:nth-child(2)")
    click(".line:nth-child(3)")
    nuvio.hands.hold(["Ctrl"], False)
    check("Ctrl and a click collect lines", until(lambda: js("list.picked.size") == 2), lambda: js("list.picked.size"))
    key("Ctrl+f")
    js(f"list.input.value = {last!r}, findAll(), 0")
    check("it can be searched", js("list.count.textContent") == "1 of 1", lambda: js("list.count.textContent"))
    for _ in range(4):
        if js("list.open"):
            key("Escape")
    check("Escape closes it", until(lambda: not js("list.open")))
    check("the video fills the window again", until(lambda: margin() == 0), margin)


def pause_at_end():
    key("Ctrl+p")
    until(lambda: js("config.subtitle['pause-at-end']"))
    seek(17.5)
    nuvio.mpv("set_property", "pause", False)
    stopped = lambda: nuvio.get("pause") is True and nuvio.get("time-pos")
    at = until(stopped, 5)
    check("the video pauses at the end of a line", at and 17.8 < at < 18.1, at)
    there = lambda: js("subs.primary.text").startswith("食べ")
    check("with the line still there", until(there), lambda: js("subs.primary.text"))
    nuvio.mpv("set_property", "pause", False)
    time.sleep(0.5)
    check("and goes on from there", nuvio.get("pause") is False)
    # So fast that it stops behind the line at first, as on a slow computer.
    pause(True)
    nuvio.mpv("set_property", "speed", 100)
    seek(13)
    nuvio.mpv("set_property", "pause", False)
    until(stopped, 5)
    check("even if it comes too late for that", until(lambda: there() and 17.8 < nuvio.get("time-pos") < 18), lambda: (js("subs.primary.text"), stopped()))
    nuvio.mpv("set_property", "speed", 1)
    nuvio.mpv("set_property", "pause", False)
    time.sleep(0.5)
    check("and goes on from there too", nuvio.get("pause") is False)
    key("Ctrl+p")
    until(lambda: not js("config.subtitle['pause-at-end']"))


def search_box():
    key("Ctrl+r")
    until(lambda: js("Boolean(popup.input)"))
    nuvio.hands.type("neko")
    check("romaji finds words", until(lambda: js("view()?.name") == "猫"), lambda: js("[popup.input?.value, view()?.name]"))
    key("Escape")


def settings():
    configure("\n[search]\npause-on-hover = true\n")
    check("a change in the settings file works at once", js("config.search['pause-on-hover']"))
    nuvio.hands.move(640, 250)
    pause(False)
    go("letter(3)")
    check("pointing at a subtitle pauses", until(lambda: nuvio.get("pause") is True))
    until(lambda: js("popup.open"), 1)
    key("Escape")
    nuvio.hands.move(640, 250)
    check("leaving it goes on", until(lambda: nuvio.get("pause") is False))
    seek(14)
    check("the popup of a word at the pointer opens while the video waits", point(0) and nuvio.get("pause") is True)
    go("middle(popup.node.getBoundingClientRect())")
    time.sleep(0.7)
    check("it stays while the pointer is in it", js("popup.open") and nuvio.get("pause") is True)
    aside()
    check("it goes when the pointer leaves it, and the video goes on", until(lambda: not js("popup.open") and nuvio.get("pause") is False, 1.5), lambda: (js("popup.open"), nuvio.get("pause")))
    configure("\n[search]\npause-on-hover = true\nmethod = \"modifier\"\n")
    seek(14)
    js("Object.defineProperty(pointer, 'shift', { get: () => true, set() {}, configurable: true }), 0")
    check("with a key the popup opens", point(0) and nuvio.get("pause") is True)
    js("Object.defineProperty(pointer, 'shift', { value: false, writable: true, configurable: true, enumerable: true }), 0")
    aside()
    time.sleep(0.7)
    check("and stays where it is without the pointer", js("popup.open") and nuvio.get("pause") is True)
    nuvio.hands.click()
    check("a click next to it closes it, and the video goes on", until(lambda: not js("popup.open") and nuvio.get("pause") is False, 1.5), lambda: (js("popup.open"), nuvio.get("pause")))
    time.sleep(0.5)
    check("the same click does not pause it again", nuvio.get("pause") is False)
    configure("\n[search]\npause-on-hover = true\nkeep-playing = true\n")
    seek(14)
    check("a word can be looked up without a pause", point(0) and nuvio.get("pause") is False)
    check("and its popup stays when the line is gone", until(lambda: not js("subs.primary.text"), 5) and js("popup.open"), lambda: js("[subs.primary.text, popup.open]"))
    aside()
    check("until the pointer leaves", until(lambda: not js("popup.open"), 1.5) and nuvio.get("pause") is False)
    pause(True)
    seek(14)
    nuvio.config.write_text(nuvio.settings + "\n[subtitle]\nsize = 3\n", encoding="utf-8")
    check("mistakes are told", until(lambda: js("[...toasts.children].some(t => t.textContent.includes('config.toml'))")))
    configure()


# The settings inside the player. A setting is found by its name in the settings file.


def part(setting, inside=""):
    """An element of a setting, for code in the page."""
    return f"panel.rows.get({setting!r})?.node" + (f"?.querySelector({inside!r})" if inside else "")


def open_page(title):
    """One page of the settings, with the key that opens them and a click."""
    if not js("panel.open"):
        key("Ctrl+comma")
    # It comes in from the side, and is no place to click on before it stands still.
    until(lambda: js("panel.open && Boolean(panel.about) && panel.node.getBoundingClientRect().right <= innerWidth"))
    if js("Boolean(panel.page)"):
        click(".settings .round")
        until(lambda: not js("panel.page"))
    page = f"[...panel.pages.children].find(p => p.textContent.startsWith({title!r}))"
    js(f"{page}.scrollIntoView({{ block: 'center' }}), 0")
    time.sleep(0.25)
    go(f"middle({page}.getBoundingClientRect())")
    nuvio.hands.click()
    until(lambda: js("panel.title.textContent") == title)
    time.sleep(0.25)


def press(setting, inside="", button=1):
    """Goes to a part of a setting, which may be further down on the page, and clicks it."""
    until(lambda: js(f"Boolean({part(setting, inside)})"))
    js(f"{part(setting)}.scrollIntoView({{ block: 'center' }}), 0")
    go(f"middle({part(setting, inside)}.getBoundingClientRect())")
    if button:
        nuvio.hands.click(button)


def said(setting, what="error"):
    """What stands at a setting when something is wrong with it."""
    return js(f"{part(setting, f'.{what}')}?.textContent || ''")


def typed(setting):
    return js(f"{part(setting, '.in')}.value")


def panel_opens():
    margin = lambda: nuvio.get("video-margin-ratio-right") or 0
    key("Ctrl+e")
    until(lambda: js("list.open"))
    key("Ctrl+comma")
    check("the settings open with their key, in the place of the list", until(lambda: js("panel.open && !list.open")))
    check("all pages are there", until(lambda: js("panel.pages.children.length") >= 12), lambda: js("panel.node.textContent"))
    check("the video makes room for them", until(lambda: margin() > 0.3), margin)
    # One closes the other, which tells the player twice at once. The last word counts, each time.
    ends = []
    for _ in range(10):
        js("(() => { for (let i = 0; i < 5; i++) { openDock(list); openDock(panel); } return 0; })()")
        time.sleep(0.3)
        ends.append(round(margin(), 2))
    check("also when they take the place of the list again and again", min(ends) > 0.3, ends)
    drawn("the settings", "panel.node", (22, 23, 29), 0.5)
    picture("settings")
    key("Ctrl+comma")
    check("the same key closes them", until(lambda: not js("panel.open") and margin() == 0), margin)
    nuvio.hands.move(640, 250)
    until(lambda: js("controlsShown()"))
    click(".action[title^='Second subtitle']")
    until(lambda: js("menu.open"))
    click(f".menu [data-item=\"{js('menu.items.findIndex(i => i.label === `Settings`)')}\"]")
    check("they are in the menu of our button", until(lambda: js("panel.open")))
    gear = ".action[title^='Settings of']"
    click(gear)
    check("and have a button of their own, which closes them", until(lambda: not js("panel.open")))
    nuvio.hands.move(640, 250)
    until(lambda: js("controlsShown()"))
    picture("buttons")
    click(gear)
    check("and opens them", until(lambda: js("panel.open")))
    check("without taking the keys from the player", js("document.activeElement !== gear"), lambda: js("document.activeElement.outerHTML.slice(0, 80)"))
    open_page("Popup")
    check("a sample shows what the popup looks like", until(lambda: js("popup.open && popup.sample && view().name") == "食べる"), lambda: js("[popup.open, popup.sample]"))
    press("popup.theme", ".segments button:nth-child(3)")
    check("and changes with its settings", until(lambda: js("above.layer.dataset.theme") == "light" and setting("popup.theme") == "light"))
    picture("settings-popup")
    click(".settings .round")
    check("it goes with the page", until(lambda: not js("popup.open")))
    click(".settings header .push")
    check("the button closes them too", until(lambda: not js("panel.open")))
    configure()


def panel_changes():
    size, bold, edge, when = (f"subtitle.primary.{name}" for name in ("size", "bold", "position", "visibility"))
    height = lambda: js("parseFloat(getComputedStyle(subs.primary.node).fontSize)")
    open_page("First subtitle")
    press(bold, ".switch")
    check("a switch changes the settings file", until(lambda: setting(bold) is False), lambda: setting("subtitle"))
    check("and the player at once", until(lambda: js("getComputedStyle(subs.primary.node).fontWeight") == "400"))
    was = height()
    press(size, ".knob", None)
    nuvio.hands.button(1, True)
    nuvio.hands.move(*js(f"middle({part(size, '.slider')}.getBoundingClientRect())"))
    check("a slider shows the new size while it moves", until(lambda: height() > was + 20) and setting(size) == {}, lambda: (was, height(), setting(size)))
    picture("settings-slider")
    nuvio.hands.button(1, False)
    check("and saves it in the end", until(lambda: setting(size) != {}) and abs(setting(size) * js("innerHeight") - height()) < 1, lambda: (setting(size), height()))
    press(size, ".in")
    enter("7,5\n")
    check("a number can be typed", until(lambda: setting(size) == 0.075), lambda: setting(size))
    enter("900\n")
    check("one that is too big is refused at its place", until(lambda: "Between" in said(size)) and typed(size) == "900" and setting(size) == 0.075, lambda: (said(size), typed(size)))
    key("Escape")
    check("Escape takes it back", until(lambda: typed(size) == "7.5" and not said(size)), lambda: (said(size), typed(size)))
    press(size, ".reset")
    check("a setting goes back to its default", until(lambda: setting(size) == 0.055 and typed(size) == "5.5"), lambda: (setting(size), typed(size)))
    press(edge, ".segments button:nth-child(2)")
    check("one of a few choices", until(lambda: setting(edge) == "top" and js("subs.primary.node.getBoundingClientRect().top") < 200), lambda: setting(edge))
    press(when, ".handle")
    until(lambda: js(f"!{part(when, '.fold')}.hidden"))
    click(".settings .option:nth-child(3)")
    check("one of a list", until(lambda: setting(when) == "paused" and js(f"{part(when, '.fold')}.hidden")), lambda: setting(when))
    configure()


def panel_colors():
    color, seen = "subtitle.primary.color", lambda: js("getComputedStyle(subs.primary.node).getPropertyValue('--color').trim()")
    open_page("First subtitle")
    press(color, ".swatch")
    left, top, right, bottom = until(lambda: js(f"(r => r.height > 100 && [r.left, r.top, r.right, r.bottom].map(Math.round))({part(color, '.area')}.getBoundingClientRect())"))
    nuvio.hands.move(left + 20, top + 20)
    nuvio.hands.button(1, True)
    nuvio.hands.move(right, top)
    check("a color changes while the pointer moves", until(lambda: seen() == "#FF0000") and setting(color) == {}, lambda: (seen(), setting(color)))
    nuvio.hands.button(1, False)
    check("and is saved in the end", until(lambda: setting(color) == "#FF0000"), lambda: setting(color))
    picture("settings-color")
    press(color, ".swatches [title='#FFD700']")
    check("some are ready", until(lambda: setting(color) == "#FFD700"), lambda: setting(color))
    press(color, ".in")
    enter("0fc8\n")
    check("one can be typed, with transparency", until(lambda: setting(color) == "#00FFCC88" and seen() == "#00FFCC88"), lambda: (setting(color), said(color)))
    enter("green\n")
    check("and has to be one", until(lambda: "#FFCC00" in said(color)) and typed(color) == "green", lambda: said(color))
    configure()


def panel_keys():
    search, find = "keys.search", "keys.find"
    open_page("Keys")

    def listen(row, part):
        press(row, part)
        until(lambda: js("Boolean(panel.recording)"))
    listen(search, ".caps")
    picture("settings-keys")
    key("Escape")
    check("Escape does not become a key", until(lambda: js("!panel.recording && panel.page === 'keys'")) and setting(search) == {}, lambda: setting(search))
    listen(search, ".caps")
    key("Ctrl+j")
    check("pressed keys become the setting", until(lambda: setting(search) == "Ctrl+J"), lambda: setting(search))
    until(lambda: js("config.keys.search") == "Ctrl+J")
    key("Ctrl+j")
    check("and work at once", until(lambda: js("Boolean(popup.input)")))
    js("closePopup(), 0")
    listen(find, ".more")
    key("Ctrl+j")
    check("one thing can have several", until(lambda: setting(find) == ["Ctrl+F", "Ctrl+J"]), lambda: setting(find))
    check("two things with the same key are told", until(lambda: "same key" in said(search, "warning") and "same key" in said(find, "warning")), lambda: said(search, "warning"))
    press(find, ".combo:last-child .off-badge")
    check("each can be turned off", until(lambda: setting(find) == "Ctrl+F" and not said(search, "warning")), lambda: setting(find))
    configure()


def panel_texts():
    cut, field = "subtitle.remove", "anki.profiles.test.term.fields.Word"
    open_page("Subtitles")
    press(cut, ".in")
    # Letters and the space are keys of Nuvio.
    nuvio.hands.type("a problem \n(m|f")
    check("what is typed stays in the field", until(lambda: typed(cut) == "a problem \n(m|f") and nuvio.get("pause") is True, lambda: (typed(cut), nuvio.get("pause")))
    click(".settings h2")
    check("a mistake is explained, and what was typed is kept", until(lambda: "regular expression" in said(cut)) and typed(cut).endswith("(m|f") and setting(cut) == {}, lambda: (said(cut), typed(cut)))
    picture("settings-error")
    press(cut, ".in")
    enter("a problem \nit.$")
    key("Ctrl+Return")
    check("one entry for every line", until(lambda: setting(cut) == ["a problem ", "it.$"]), lambda: (setting(cut), said(cut)))
    check("in use at once", until(lambda: js("subs.secondary.text") == "It'd be if I couldn't be made to eat"), lambda: js("subs.secondary.text"))
    open_page("Cards")
    press(field, ".in")
    key("End")
    press(field, ".push")
    nuvio.hands.type("reading\n")
    picture("settings-markers")
    click(".settings h2")
    check("a marker is put into a field of a card", until(lambda: setting(field) == "{expression}{reading}"), lambda: (setting(field), typed(field)))
    configure()


def panel_lists():
    names = lambda: js("[...panel.sheet.querySelectorAll('.record .name')].filter(n => !n.closest('.inside')).map(n => n.textContent)")
    record = ".settings .record:nth-child({})"
    open_page("Dictionaries")
    press("dictionaries.add", ".push")
    until(lambda: js("Boolean(panel.answer)"))
    wrong = lambda: js("panel.ask.querySelector('.error')?.textContent || ''")
    nuvio.hands.type("nowhere.zip\n")
    check("a question stays until its answer works", until(lambda: "no file" in wrong()) and js("Boolean(panel.answer)"), wrong)
    enter(f"{nuvio.dictionary('Fourth', files.WORDS)}\n")
    check("a dictionary is added by the path of its file", until(lambda: names() == ["First", "Fourth"], 10) and not js("Boolean(panel.answer)"), lambda: (names(), wrong()))
    picture("settings-dictionaries")
    click(f"{record.format(1)} .switch")
    check("one is turned off", until(lambda: setting("dictionaries.disabled") == ["First"]), lambda: setting("dictionaries"))
    click(f"{record.format(1)} .switch")
    until(lambda: not setting("dictionaries.disabled"))
    go(f"spot('{record.format(1)} .grip')")
    nuvio.hands.button(1, True)
    x, y = js(f"spot('{record.format(2)} .grip')")
    nuvio.hands.move(x, y + 12)
    picture("settings-moving")
    nuvio.hands.button(1, False)
    check("they can be put in another order", until(lambda: names() == setting("dictionaries.order") == ["Fourth", "First"]), lambda: (names(), setting("dictionaries")))
    # A list takes one change after the other, and a key comes quicker here than from a person.
    until(lambda: not js("panel.waits"))
    js(f"above.root.querySelector('{record.format(1)} .grip').focus(), 0")
    key("Down")
    held = lambda: js("above.root.activeElement?.closest('.record')?.querySelector('.name').textContent")
    check("also by the keyboard, which stays with what it moves", until(lambda: names() == setting("dictionaries.order") == ["First", "Fourth"]) and held() == "Fourth", lambda: (names(), held()))
    click(f"{record.format(2)} .handle")
    until(lambda: js("panel.opened.size") == 1)
    js(f"above.root.querySelector('{record.format(2)}').scrollIntoView({{ block: 'center' }}), 0")
    click(f"{record.format(2)} .foot .push")
    until(lambda: js("Boolean(panel.answer)"))
    picture("settings-question")
    click(".question .main")
    check("and removed", until(lambda: names() == ["First"]), names)
    # These have no name of their own in the file, only their place.
    voices = lambda: [source["name"] for source in setting("audio.sources")]
    open_page("Word audio")
    press("audio.try", ".push")
    check("each source of recordings can be tried", until(lambda: js("[...toasts.children].some(t => t.textContent === 'Test voices: works, 2 recordings of 食べる')")), lambda: js("[...toasts.children].map(t => t.textContent)"))
    press("audio.known.0", ".push")
    check("the ones from the start can come back", until(lambda: names() == ["Test voices", "JapanesePod101"]), names)
    js(f"above.root.querySelector('{record.format(2)} .grip').focus(), 0")
    # The program answers late here, as it does on a slow computer.
    js("socket.onmessage = event => window.setTimeout(() => receive(JSON.parse(event.data)), 700), 0")
    key("Up")
    first = lambda: names() == ["JapanesePod101", "Test voices"] and held() == "JapanesePod101"
    until(first)
    click(f"{record.format(1)} .handle")
    is_open = lambda: js(f"above.root.querySelector('{record.format(1)}').classList.contains('open')")
    check("and move to the front", until(is_open) and first(), lambda: (names(), held()))
    until(lambda: not js("panel.waits"))
    check("one that is opened meanwhile stays open", first() and is_open() and voices() == names(), lambda: (names(), voices(), held()))
    js("socket.onmessage = event => receive(JSON.parse(event.data)), 0")
    press("audio.sources", ".record:nth-child(1) .foot .push")
    until(lambda: js("Boolean(panel.answer)"))
    click(".question .main")
    check("and go again", until(lambda: names() == voices() == ["Test voices"]), lambda: (names(), voices()))
    configure()


def panel_follows():
    size, bold = "subtitle.primary.size", "subtitle.primary.bold"
    open_page("First subtitle")
    press(size, ".in")
    enter("9")
    place = js("panel.sheet.scrollTop")
    configure("\n[subtitle.primary]\nbold = false\nsize = 0.08\n")
    check("a change in the file shows in the settings", until(lambda: js(f"{part(bold, '.switch')}.ariaChecked") == "false"))
    check("but does not disturb somebody who types", js(f"above.root.activeElement === {part(size, '.in')}") and typed(size) == "9" and js("panel.sheet.scrollTop") == place, lambda: (typed(size), place, js("panel.sheet.scrollTop")))
    key("Return")
    check("which counts in the end", until(lambda: setting(size) == 0.09), lambda: setting(size))
    configure()


def panel_by_keyboard():
    held = lambda: js("above.root.activeElement?.textContent || above.root.activeElement?.ariaLabel || ''")
    # As on a system with less motion, where they are shown a little later if the styles do not see to it.
    js("above.root.append(Object.assign(document.createElement('style'), { textContent: '.settings { transition-duration: 1ms !important; }' })), 0")
    key("Ctrl+comma")
    until(lambda: js("panel.open && Boolean(panel.about)"))
    key("space")
    plays = until(lambda: nuvio.get("pause") is False)
    # Nuvio plays faster while the space bar is held.
    time.sleep(0.5)
    check("Nuvio's space bar still plays the video, at its speed", plays and nuvio.get("speed") == 1, lambda: (nuvio.get("pause"), nuvio.get("speed")))
    key("space")
    until(lambda: nuvio.get("pause") is True)
    key("Tab")
    check("and the keyboard stays with the settings", until(lambda: held() == "Close"), held)
    key("Down")
    nuvio.hands.type("bold")
    check("a setting can be searched", until(lambda: js("panel.pages.children.length") == 2), lambda: js("panel.pages.textContent"))
    key("Return")
    check("and opened, with the keyboard on it", until(lambda: held() == "Bold"), held)
    key("space")
    check("the space bar turns it off", until(lambda: setting("subtitle.primary.bold") is False), lambda: setting("subtitle"))
    key("Up")
    key("Up")
    before = js("config.subtitle.primary.size")
    key("Escape")
    check("Escape goes back to the list", until(lambda: js("panel.open && !panel.page")))
    key("Escape")
    key("Escape")
    check("and out of the settings", until(lambda: not js("panel.open")))
    check("Nuvio did not hear any of it", nuvio.get("pause") is True and js("config.subtitle.primary.size") == before)
    configure()


def dictionaries():
    shutil.move(nuvio.dictionary("Second", [("困る", "こまる", "v5", "v5", ["a word from the second dictionary"])]), MOD / "config" / "dictionaries")
    check("a dictionary in the folder is added by itself", until(lambda: js("config.dictionaries") == 2, 10), lambda: js("config.dictionaries"))
    point(11)
    check("and used at once", until(lambda: "second dictionary" in js("view()?.node.textContent || ''")))

    def shown():
        key("Escape")
        nuvio.hands.move(640, 250)
        point(11)
        return js("view()?.node.textContent || ''")

    newer = nuvio.dictionary("Second", [("困る", "こまる", "v5", "v5", ["a word from its newer version"])])
    shutil.move(newer, MOD / "config" / "dictionaries" / "Second, newer.zip")
    check("a newer version takes its place", until(lambda: "newer version" in shown(), 10) and "second dictionary" not in shown(), shown)
    said = nuvio.run("dict", "add", nuvio.dictionary("Third", files.WORDS)), nuvio.run("dict", "remove", "Third")
    check("the commands add and remove one", said[0].returncode == 0 and "Removed Third" in said[1].stdout, lambda: [s.stdout + s.stderr for s in said])


def languages():
    shutil.move(nuvio.dictionary("Made-up English", files.ENGLISH, "en"), MOD / "config" / "dictionaries")
    check("a dictionary for another language is added", until(lambda: "Made-up English" in nuvio.run("dict", "list").stdout, 15))
    time.sleep(1)
    configure('\n[search]\nlanguage = "en"\n[subtitle.secondary]\nvisibility = "always"\n')
    seek(3)
    line = files.LINES[0][3]
    until(lambda: js("subs.secondary.text") == line)
    check("a conjugated word of another language is found", point(line.index("went") + 2, "secondary") and js("view().name") == "go", lambda: js("[popup.open, view()?.name]"))
    check("all of the word is marked", js("[...subs.secondary.node.querySelectorAll('.front .hit')].map(n => n.textContent).join('')") == "went", lambda: js("subs.secondary.node.querySelector('.front').innerHTML.slice(0, 900)"))
    picture("english")
    go(f"letter({line.index('movie')}, 'secondary')")
    check("another word takes its place there, too", until(lambda: js("view()?.name") == "movie"), lambda: js("view()?.name"))
    fields = add_card(lambda: key("Ctrl+d"))
    check("the card has the sentence with the word", fields and "<b>movie</b>" in fields["Sentence"], fields)
    check("and other languages have no Japanese buttons", not js("Boolean(document.querySelector('.kana') || above.root.querySelector('.tool.kana'))"))
    key("Escape")
    until(lambda: not js("popup.open"))
    check("words of the first language are not looked up", not point(0) or js("view()?.name") != "昨日", lambda: js("view()?.name"))
    key("Escape")
    configure()
    nuvio.run("dict", "remove", "Made-up English")


def no_language():
    """Whoever learns nothing has Nuvio as it is, and gets everything back at once."""
    configure('\n[search]\nlanguage = "none"\n')
    seek(14)
    time.sleep(0.3)
    check("without a language Nuvio draws the subtitles", until(lambda: nuvio.get("sub-visibility") is True), lambda: nuvio.get("sub-visibility"))
    check("and there is nothing of ours in the player", js("!below.root.querySelector('.shown') && !button.isConnected && !gear.isConnected && !subs.primary.text"))
    key("Ctrl+r")
    time.sleep(0.4)
    check("its keys do nothing", not js("popup.open"))
    key("Ctrl+comma")
    check("the settings have only what is left", until(lambda: js("panel.about?.pages.map(p => p.id).join()") == "lookup,player,anilist,updates"), lambda: js("panel.about?.pages.map(p => p.id).join()"))
    picture("no-language")
    js("panel.close(), 0")
    configure()
    check("with a language it is all there again", until(lambda: nuvio.get("sub-visibility") is False and js("button.isConnected && subs.primary.text.startsWith('食べ')")) and point(0) and js("view().name") == "食べる", lambda: js("[subs.primary.text, view()?.name]"))
    key("Escape")


def flags():
    result = nuvio.run("repair", "--check", *nuvio.chosen())
    raised = [line.strip() for line in result.stdout.splitlines() if line.startswith("  ")]
    check("no flag is raised", result.returncode == 0 and not raised, "; ".join(raised) or result.stderr.strip())


def updates():
    """People get a new Nuvio when the checks on GitHub have passed with it. Only developers go first."""
    site, version = f"http://127.0.0.1:{nuvio.site.port}", nuvio.run("--version").stdout.split()[-1]
    packages = "Nuvio-Linux-x86_64-{}.AppImage", "Nuvio-Windows-x64-{}.msi", "Nuvio-macOS-arm64-{}.dmg", "Nuvio-macOS-x86_64-{}.dmg"
    out = {"9.9.9-beta": "2100-01-01T00:00:00Z", "9.9.8-beta": "2020-01-01T00:00:00Z"}
    nuvio.site.releases = [{"tag_name": tag, "published_at": time, "assets": [{"name": name.format(tag), "browser_download_url": site} for name in packages]} for tag, time in out.items()]
    nuvio.site.own = [{"tag_name": f"v{version}", "assets": [{"name": "works-with.json", "browser_download_url": f"{site}/checked"}]}]

    def someone(*arguments):
        said = nuvio.run(*arguments, STUDY_TOOLS_HOME=str(HOME / "someone"))
        return said.stdout + said.stderr

    def expect(name, checked, text):
        nuvio.site.checked = checked
        said = someone("update", "--check")
        check(name, text in said, said)

    expect("a new Nuvio waits for the checks on GitHub", {}, "Nuvio 9.9.8-beta is out\n")
    expect("it is offered when they passed", {"9.9.9-beta": True}, "Nuvio 9.9.9-beta is out\n")
    expect("and not when they failed", {"9.9.9-beta": False, "9.9.8-beta": False}, "Nuvio 9.9.9-beta is out. It is used once")
    said = someone("--help") + someone("repair")
    check("prompts for a repair are for developers", "This is for developers" in said and not re.search(r"\bAI\b|prompt", said), said)


def installing():
    if not installer.POSSIBLE:
        return
    neighbour = installer.LINUX and shutil.which("xdg-mime") and installer.Neighbour(HOME, nuvio.environment)
    said = nuvio.run("install")
    copy = installer.Installed(HOME, nuvio.environment)
    check("the program installs itself", copy.there(), said.stdout + said.stderr)
    if neighbour:
        check("links of other programs stay with them", neighbour.opens() == "some-player.desktop", neighbour.opens())
    does, should = copy.menu()
    check("the menu starts the installed copy", does == should, does)
    said = copy.run("doctor")
    check("which finds Nuvio, its settings and Anki", 'ready, profile "test"' in said and "is used" in said and "not the installed copy" not in said, said)
    nuvio.site.newer, version, release_of_it = installer.newer(PROGRAM, OUT, f"http://127.0.0.1:{nuvio.site.port}/newer")
    nuvio.site.own = [release_of_it]
    said = copy.run("update")
    check("it updates itself", version in copy.run("--version"), said)
    said = copy.uninstall()
    check("it uninstalls itself", until(lambda: not copy.program.exists() and not copy.entry.exists(), 20), said)


def tracking():
    """The test player of Nuvio says nothing about what it plays, so it is said here, in the place of the agent."""
    trackers = nuvio.trackers
    here = lambda part: f"[tracking{part}]\n"
    keys = f'button = true\n{here(".nihongotracker")}key = "{trackers.KEY}"\n{here(".anilist")}token = "{trackers.TOKEN}"\n'
    configure(f"\n{here('')}percent = 0.8\n{keys}")
    until(lambda: js("config.tracking.button"))

    def plays(number, end=None, **more):
        about = {"contentType": "series", "parentMetaId": "tt0000001", "videoId": f"tt0000001:2:{number}", "title": "Test series", "seasonNumber": 2, "episodeNumber": number, "end": end, "offset": 0}
        tell_agent("watching", about | more)

    def watch(since, until_, speed=4):
        seek(since)
        nuvio.mpv("set_property", "speed", speed)
        pause(False)
        until(lambda: nuvio.get("time-pos") >= until_, 20)
        pause(True)
        nuvio.mpv("set_property", "speed", 1)

    logs = lambda: list(trackers.logs.values())
    # A message goes away again, sometimes before a slow computer comes to look at it.
    js("window.told = []; new MutationObserver((all) => all.forEach((one) => one.addedNodes.forEach((node) => told.push(node.textContent)))).observe(toasts, { childList: true })")
    seek(0)
    plays(3, end=60)
    watch(0, 17)
    time.sleep(2.5)
    check("nothing is logged before the outro", not trackers.sent and not trackers.list, (logs(), trackers.list))
    watch(17, 22)
    check("an episode is logged when its outro starts", until(lambda: len(logs()) == 1, 10), (logs(), trackers.sent))
    log = logs()[0] if logs() else {}
    facts = {name: log.get(name) for name in ("type", "mediaId", "description", "episodes", "time", "private")}
    check("with what NihongoTracker wants to know", facts == {"type": "anime", "mediaId": "102", "description": "作品2", "episodes": 1, "time": 1, "private": False} and log["mediaData"]["contentId"] == "102", log)
    check("AniList has the episode of the right season", until(lambda: trackers.list.get(102, {}).get("progress") == 3, 10), trackers.list)
    check("and that it goes on", trackers.list.get(102, {}).get("status") == "CURRENT", trackers.list)
    check("the player says so", until(lambda: js("told.join()").count("NihongoTracker: 1 min") == 1), lambda: js("told"))
    watch(23, 30)
    time.sleep(2.5)
    check("it is logged once", len(trackers.sent) == 1, trackers.sent)

    # Its start has to be watched for a moment, or the jump would be the one to where somebody goes on.
    plays(4, end=70)
    watch(0, 6.5, 1)
    watch(28, 31, 1)
    time.sleep(2.5)
    check("a jump to the end is no episode", len(trackers.sent) == 1 and trackers.list[102]["progress"] == 3, (trackers.sent, trackers.list))
    nuvio.hands.move(640, 300)
    nuvio.hands.move(640, 310)
    until(lambda: js("!nuvio.classList.contains('chrome-hidden')"))
    click('[title^="Log this video"]')
    check("the button shows what can be logged", until(lambda: js("menu.open && menu.items.length === 3 && menu.items[0].heading") == "Test series, episode 4"), lambda: js("menu.items"))
    picture("log")
    trackers.down = True
    click('.menu [data-item="2"]')
    check("without a connection a log waits", until(lambda: len(trackers.sent) == 2 and trackers.list[102]["progress"] == 4, 10) and len(logs()) == 1, (trackers.sent, trackers.list))
    trackers.down = False
    js("ask('settings', { request: { do: 'send-logs' } }).then(() => 0)")
    check("and is sent later, under the same name", until(lambda: len(logs()) == 2, 10) and trackers.sent[1] == trackers.sent[2], trackers.sent)
    said = js("ask('track', { whole: true }).then(() => 'logged', e => e.message)")
    check("the same episode is not logged twice", said == "This is logged already", said)

    plays(1, contentType="movie", parentMetaId="tmdb:129", videoId="tmdb:129", title="Film", seasonNumber=None, episodeNumber=None)
    until(lambda: js("ask('tracking').then(a => a.name)") == "Film")
    js("ask('track', { whole: true }).then(() => 0)")
    check("a film has its own kind of log", until(lambda: len(logs()) == 3 and (logs()[2]["type"], logs()[2]["mediaId"]) == ("movie", "m129"), 10), logs())
    accounts = lambda: js("ask('settings', { request: { do: 'get' } }).then(a => a.settings.pages.filter(p => ['tracking', 'anilist'].includes(p.id)).flatMap(p => p.groups).flatMap(g => g.items).filter(i => i.id.endsWith('.account')).map(i => i.value))")
    check("the settings say whose accounts they are", until(lambda: accounts() == ["tester", "lister"], 10), accounts)
    configure()
    check("without a setting there is no button", until(lambda: not js("logger.isConnected")))


CHECKS = [drawing, in_memory, controls, lookup, inside, middle_click, card, kanji, anki_closed, ocr, sound, recordings, definitions, lines, keys, second_subtitle, words_in_second, nuvios_switch, subtitle_list, pause_at_end, search_box, settings, panel_opens, panel_changes, panel_colors, panel_keys, panel_texts, panel_lists, panel_follows, panel_by_keyboard, dictionaries, languages, no_language, tracking, flags, updates, installing]


def start_again():
    if read(nuvio.config) != nuvio.settings:
        configure()
    js("panel.open && panel.close(), panel.page = '', closePopup(), closeMenu(), closeList(), 0")
    pause(True)
    seek(14)
    nuvio.hands.move(640, 250)


def release(version):
    """What GitHub knows about a version of Nuvio, or about the newest one."""
    address = "https://api.github.com/repos/NuvioMedia/NuvioDesktop/releases/"
    request = urllib.request.Request(address + (f"tags/{version}" if version else "latest"))
    if token := os.environ.get("GITHUB_TOKEN"):
        request.add_header("Authorization", f"Bearer {token}")
    return json.load(urllib.request.urlopen(request, timeout=30))


def main():
    global nuvio, OUT, HOME, MOD, PICTURES
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--nuvio", default="", metavar="PATH")
    options.add_argument("--version", metavar="0.1.45-beta")
    options.add_argument("--only", nargs="+", choices=[c.__name__ for c in CHECKS], default=[], metavar="CHECK")
    options.add_argument("--part", metavar="1/2")
    options.add_argument("--simulated", action="store_true", help="play the input inside the page, as it is done on Windows and macOS")
    options.add_argument("--keep", action="store_true")
    options.add_argument("--js", metavar="CODE")
    chosen = options.parse_args()
    tests = [c for c in CHECKS if not chosen.only or c.__name__ in chosen.only]
    if chosen.part:
        number, parts = map(int, chosen.part.split("/"))
        tests = tests[number - 1::parts]
        OUT = OUT.with_name(f"{OUT.name}-{number}")
        HOME, MOD, PICTURES = OUT / "home", OUT / "mod", OUT / "pictures"
    if chosen.js:
        request = urllib.request.Request(f"http://127.0.0.1:{(OUT / 'port').read_text()}/run", chosen.js.encode())
        print(urllib.request.urlopen(request, timeout=30).read().decode())
        return
    if not PROGRAM.exists():
        sys.exit("Build it first: agent/build.sh && cargo build")
    path = chosen.nuvio and os.path.abspath(chosen.nuvio)
    wanted = {} if path else release(chosen.version)
    # Everything starts new, except for a Nuvio that was downloaded.
    keep = [MOD / "data", MOD / "data" / "nuvio"]
    for place in (HOME, PICTURES, *MOD.glob("*"), *MOD.glob("data/*"), *MOD.glob("data/nuvio/*")):
        if place not in keep and place.exists() and not (wanted and place.name == wanted["tag_name"]):
            shutil.rmtree(place) if place.is_dir() else place.unlink()
    for folder in (HOME, PICTURES):
        folder.mkdir(parents=True)
    nuvio = Nuvio(path, wanted)
    started = time.time()
    try:
        if not nuvio.wait(chosen.simulated):
            return
        print(f"Nuvio plays after {driver.started_in(time.time() - started)}, with {'real' if nuvio.hands.real else 'simulated'} input", flush=True)
        for test in tests:
            try:
                start_again()
                test()
            except Exception as error:
                check(f"{test.__name__} runs to its end", False, f"{type(error).__name__}: {error}")
        print(f"\n{len(passed)} passed, {len(failed)} failed, {time.time() - started:.0f} seconds. Pictures and logs: {OUT}")
        if chosen.keep:
            print("Nuvio stays open until Ctrl+C.", flush=True)
            signal.pause() if hasattr(signal, "pause") else time.sleep(1e6)
    except KeyboardInterrupt:
        pass
    finally:
        (OUT / "failed.txt").write_text("\n".join([platform.platform(), *failed, *nuvio.raised(), ""]) if failed else "", encoding="utf-8")
        nuvio.close()
        sys.stdout.flush()
        # The threads of the servers do not end by themselves.
        os._exit(1 if failed or not passed else 0)


if __name__ == "__main__":
    main()
