#!/usr/bin/env python3
"""Starts the real Nuvio with this build of Nuvigo and uses the study tools in Nuvio's own settings.

    agent/build.sh && cargo build
    python3 tests/settings/check.py                          the newest Nuvio that the player check has downloaded
    python3 tests/settings/check.py --version 0.1.44-beta    another one of those
    python3 tests/settings/check.py --nuvio PATH             your own copy, as an unpacked folder
    python3 tests/settings/check.py --part 1/3               a third of it, while other terminals run --part 2/3 and 3/3
    python3 tests/settings/check.py --keep                   leaves it open afterwards
    python3 tests/settings/check.py --ask screen             what is on the screen of the one that was left open

Nuvio runs without an account, with a home and a display of its own. First everything is used as a person would. Then
some of our pages throw exceptions, and there is a Nuvio in which something has another name. In the end it starts with
prepared classes, which is quicker. Pictures and logs are in target/settings-check, or in target/settings-check-1 for
the first part.
"""
import argparse
import json
import os
import platform
import re
import shutil
import signal
import socket
import subprocess
import sys
import time
import tomllib
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "player"))
import driver  # noqa: E402
import standins  # noqa: E402
from driver import read, until  # noqa: E402

OUT = ROOT / "target" / "settings-check"
WINDOWS, LINUX = os.name == "nt", sys.platform.startswith("linux")
PROGRAM = ROOT / "target" / "debug" / ("nuvigo.exe" if WINDOWS else "nuvigo")
PROBE = ROOT / "agent" / "build" / "probe.jar"
NAME, OURS, WIDE, NARROW = "Nuvigo", "Study tools", (1280, 720), (900, 720)
# A page of ours, a row that is only there, and a switch.
PAGE, ON_PAGE, SWITCH = "Popup", "Width", "popup.show-conjugation"
CATEGORIES = ["You", "Look", "Media", "Services", "System"]

SOMEBODY = "11111111-2222-3333-4444-555555555555"
PROFILE = {"userId": SOMEBODY, "activeProfileIndex": 1, "hasEverSelectedProfile": True, "rememberLastProfileEnabled": True, "profiles": [{"profile_index": 1, "name": "Check"}]}
# What Nuvio keeps in its folder. Without an account it stays on this computer, and its crash reports are off.
KEPT = {
    "nuvio_auth": f"anonymous_user_id={SOMEBODY}",
    "nuvio_profiles": f"profiles={json.dumps(PROFILE)}",
    "nuvio_sentry_settings": "enabled=false",
    "nuvio_window_state": "was_maximized=false\nwas_fullscreen=false\nwindow_x=0\nwindow_y=0\nwindow_width={}\nwindow_height={}".format(*WIDE),
}


class Played(driver.Played):
    """The probe plays the input inside Nuvio's window."""

    NAMES = {"Return": "ENTER"}

    def __init__(self, ask):
        self.ask = ask

    def move(self, x, y):
        self.ask(f"move {x - 3} {y}")
        self.ask(f"move {x} {y}")

    def click(self, button=1, times=1):
        if button in (4, 5):
            self.ask(f"wheel {1 if button == 5 else -1}")
        else:
            self.ask(f"press {button}")
            self.ask(f"release {button}")

    def key(self, name):
        self.ask(f"key {self.NAMES.get(name, name)}")

    def type(self, text):
        for letter in text:
            self.key(letter)


class Nuvio:
    """The complete Nuvio, open at its first page. `kept` is more of what it has in its folder, `settings` more of ours,
    and `java` more options for its Java."""

    def __init__(self, path, name, simulated=False, kept=(), settings="", environment=(), java=""):
        self.out = OUT / name
        self.mod, home = self.out / "mod", self.out / "home"
        self.kept = home / "Nuvio" if WINDOWS else home / "Library/Application Support/Nuvio" if sys.platform == "darwin" else home / ".config/nuvio"
        for folder in (self.kept, self.mod / "config"):
            folder.mkdir(parents=True, exist_ok=True)
        for file, content in (KEPT | dict(kept)).items():
            (self.kept / f"{file}.properties").write_text(content + "\n", encoding="utf-8")
        self.config = self.mod / "config" / "config.toml"
        # Nuvio's own dialog for updates stays away while updates come from here, and there is nothing to ask at this address.
        self.config.write_text(f"[nuvio]\npath = '{path}'\n[updates]\nnuvio = \"notify\"\nself = \"off\"\n{settings}", encoding="utf-8")
        with socket.socket() as line:
            line.bind(("127.0.0.1", 0))
            self.port = line.getsockname()[1]
        (OUT / "port").write_text(str(self.port))
        # A log for each start.
        self.said_in = self.out / f"nuvio-{len(list(self.out.glob('nuvio-*.txt'))) + 1}.txt"
        self.log = open(self.said_in, "wb")
        left_out = ("WAYLAND_DISPLAY", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_BIN_HOME", "XDG_CURRENT_DESKTOP") if LINUX else ()
        environment = {name: value for name, value in os.environ.items() if name not in left_out} | {
            "HOME": str(home),
            "STUDY_TOOLS_HOME": str(self.mod),
            "STUDY_TOOLS_DEBUG": "1",
            "STUDY_TOOLS_ALONE": "1",
            "STUDY_TOOLS_GITHUB": "http://127.0.0.1:9",
            "STUDY_TOOLS_TRACKERS": f"http://127.0.0.1:{trackers.port}",
            "JAVA_TOOL_OPTIONS": f'"-Duser.home={home}" "-javaagent:{PROBE}={self.port}" {java}',
        } | dict(environment)
        if WINDOWS:
            environment |= {"APPDATA": str(home), "LOCALAPPDATA": str(home)}
        self.display, command = None, []
        if LINUX:
            # In the place of a browser: it only writes down what it was asked to open.
            opener = self.out / "bin" / "xdg-open"
            opener.parent.mkdir(exist_ok=True)
            opener.write_text(f'#!/bin/sh\necho "$1" >> "{self.out}/opened.txt"\n')
            opener.chmod(0o755)
            environment["PATH"] = f"{opener.parent}:{environment['PATH']}"
            self.display = driver.Display(self.log)
            environment |= {"DISPLAY": self.display.name, "XDG_RUNTIME_DIR": self.display.folder, "GDK_BACKEND": "x11", "PULSE_SERVER": "none", "DBUS_SESSION_BUS_ADDRESS": "disabled:"}
            if shutil.which("dbus-run-session"):
                command = ["dbus-run-session", "--"]
        self.process = subprocess.Popen([*command, PROGRAM, "run"], env=environment, stdout=self.log, stderr=self.log, start_new_session=True, cwd=self.out)
        self.wide = True
        self.hands = driver.Real(self.display.name) if LINUX else Played(self.ask)
        self.real = self.hands
        if LINUX and simulated:
            self.hands = Played(self.ask)
            self.hands.fill, self.hands.picture = self.real.fill, self.real.picture

    def ask(self, line):
        with socket.create_connection(("127.0.0.1", self.port), timeout=10) as caller:
            caller.sendall(line.encode() + b"\n")
            return b"".join(iter(lambda: caller.recv(65536), b"")).decode()

    def screen(self):
        try:
            return json.loads(self.ask("screen") or "[]")
        except OSError:
            return []

    def find(self, text, seconds=4.0):
        """Something on the screen by its text or the first line of it, when it has stopped moving."""
        places = [None]

        def found():
            shown = self.screen()
            node = next((n for n in shown if text in (n["text"], n["label"])), None) or next((n for n in shown if text == n["text"].split("\n")[0]), None)
            places.append(node and node["box"])
            return node if places[-1] == places[-2] else None
        return until(found, seconds)

    def switch(self):
        """The row of SWITCH, with its state. The switch itself is a part of its own, without a text."""
        title, shown = self.described()["title"], self.screen()
        inside = lambda n, row: row["box"][1] <= n["box"][1] and n["box"][3] <= row["box"][3]
        return next(({**row, "on": n["on"]} for row in shown if row["text"].split("\n")[0] == title for n in shown if n["on"] is not None and inside(n, row)), None)

    def tab(self, name):
        """Clicks on the bar at the left."""
        left, top, right, bottom = next(n["box"] for n in self.screen() if name in (n["text"], n["label"]) and n["box"][0] < 20)
        self.press(left, top, right, bottom)

    def press(self, left, top, right, bottom):
        self.hands.move(int(left + right) // 2, int(top + bottom) // 2)
        self.hands.click()

    def shows(self, *texts):
        shown = {line for n in self.screen() for line in (n["label"], n["text"], n["text"].split("\n")[0])}
        return all(text in shown for text in texts)

    def click(self, text):
        node = self.find(text)
        assert node, f"{text!r} is not on the screen, only {[n['text'] or n['label'] for n in self.screen()]}"
        self.press(*node["box"])

    def wheel(self, up=False):
        width, height = self.size()
        self.hands.move(int(width * 0.6), int(height * 0.55))
        self.hands.click(4 if up else 5, *[3] * self.hands.real)
        time.sleep(0.15)

    def scroll(self, text):
        """Turns the wheel until something is on the screen as a whole. A slow computer needs its time for that."""
        end = time.monotonic() + 40
        while time.monotonic() < end:
            node = self.find(text, 0.3)
            if node and node["box"][3] < self.size()[1] - 20:
                return
            self.wheel()

    def start(self):
        """Leads to the start of the settings, and sees which layout there is room for."""
        self.tab("Settings")
        until(lambda: self.shows(CATEGORIES[-1]) or self.shows("About") or self.shows("Search settings..."))
        self.wide = self.shows(CATEGORIES[-1])
        if self.wide:
            self.click("Look")
        for _ in range(3):
            # In the narrow layout the first click closes a page, and the next one leads to the top of the list.
            if until(lambda: self.shows("Search settings...") and not self.shows("Back"), 0.7):
                break
            self.tab("Settings")

    def ours(self):
        """Opens our list, which is a category in the wide layout and a row in the narrow one."""
        if not self.wide:
            self.scroll(OURS)
        self.click(OURS)

    def tracking(self):
        """Opens Nuvio's own page for tracking."""
        self.click("Services") if self.wide else self.scroll("Tracking")
        self.click("Tracking")
        until(lambda: self.shows("Back", "Connect Trakt"))
        time.sleep(0.4)

    def our_page(self):
        self.ours()
        self.click(PAGE)
        opened = until(lambda: self.shows(ON_PAGE))
        # It is still coming in, and nobody is that quick.
        time.sleep(0.4)
        return opened

    def offers_ours(self):
        if not self.wide:
            before = None
            while before != (before := [n["box"] for n in self.screen()]):
                self.wheel()
        return self.shows(OURS)

    def focused(self):
        return next((n["text"] or n["label"] for n in self.screen() if n["focused"]), "")

    def size(self):
        return json.loads(self.ask("size"))

    def resize(self, size):
        self.ask("size {} {}".format(*size))
        until(lambda: self.shows(CATEGORIES[-1]) == (size == WIDE), 2)
        self.wide = self.shows(CATEGORIES[-1])

    def described(self):
        """What the program tells every page about SWITCH."""
        request = urllib.request.Request(f"{self.ask('address')}/agent/settings", b'{"do": "get"}', {"Content-Type": "application/json"})
        pages = json.load(urllib.request.urlopen(request, timeout=10))["settings"]["pages"]
        return next(i for p in pages for g in p["groups"] for i in g["items"] if i["id"] == SWITCH)

    def flags(self):
        state = self.mod / "data" / "state.json"
        kept = json.loads(state.read_text(encoding="utf-8"))["flags"] if state.exists() else {}
        return [f"{flag['name']}: {flag['found']}" for flags in kept.values() for flag in flags]

    def said(self, text):
        return text in self.said_in.read_text(encoding="utf-8", errors="replace")

    def quit(self):
        """Closes the window, as a person does. Says whether everything ended well."""
        self.ask("quit")
        try:
            return self.process.wait(150) == 0
        except subprocess.TimeoutExpired:
            return False

    def close(self):
        if WINDOWS:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.process.pid)], capture_output=True, check=False)
        else:
            driver.end(self.process)
        if self.display:
            self.display.close()
        self.log.close()


# ---- Words for the checks ----

nuvio: Nuvio
trackers = standins.Trackers()
passed, failed, raised = [], [], []


def check(what, value, seen=None):
    (passed if value else failed).append(what)
    seen = seen() if callable(seen) and not value else seen
    print(f"{'pass' if value else 'FAIL'}  {what}{'' if value or seen is None else f'  (saw: {seen})'}", flush=True)
    if not value:
        picture(f"failed-{len(failed)}")


def picture(name):
    time.sleep(0.4)
    nuvio.hands.picture(OUT / "pictures" / f"{name}.png")


def seen():
    return [n["text"] or n["label"] for n in nuvio.screen()]


def works():
    """One of Nuvio's own pages opens and closes."""
    page, part = ("Playback", "Player") if nuvio.wide else ("About", "Privacy Policy")
    nuvio.click("Media") if nuvio.wide else nuvio.scroll(page)
    nuvio.click(page)
    opened = until(lambda: nuvio.shows("Back", part))
    # The page is still coming in, and nobody is that quick.
    time.sleep(0.4)
    nuvio.hands.key("Escape")
    return opened and until(lambda: not nuvio.shows("Back"))


# ---- The checks ----


def entry():
    place, above = nuvio.find(OURS), nuvio.find(CATEGORIES[-1])
    check("the study tools are the last category", place and above and above["box"][3] <= place["box"][1] < above["box"][3] + 20, seen)
    nuvio.click(OURS)
    check("they open", until(lambda: nuvio.shows("Search study tools", PAGE)), seen)
    picture("wide")
    if nuvio.hands.real:
        boxes = {name: nuvio.find(name)["box"] for name in [*CATEGORIES, OURS]}
        data = nuvio.hands.grab()
        colours = {name: data[(p := (int(box[1] + 8) * driver.SIZE[0] + int(box[2]) - 30) * 4):p + 3] for name, box in boxes.items()}
        others = {colours[name] for name in CATEGORIES}
        check("only they look selected", len(others) == 1 and colours[OURS] not in others, colours)
    nuvio.click("Media")
    check("another category takes their place", until(lambda: nuvio.shows("Playback") and not nuvio.shows(PAGE)), seen)
    check("and its pages open", works(), seen)


def brand():
    """An app with a name and a logo of its own, also for the system. Nuvio may be installed next to it."""
    title, icon = json.loads(nuvio.ask("brand"))
    check("the window has our name", title == NAME, title)
    check("and our icon", icon)
    if LINUX:
        check("a task bar knows it from Nuvio", nuvio.real.class_of_window() == NAME.lower(), nuvio.real.class_of_window)
    if sys.platform == "darwin":
        names = lambda: re.findall(r'\) "(.*?)"', subprocess.run(["lsappinfo", "list"], capture_output=True, text=True, check=False).stdout)
        check("the menu bar and the Dock say our name", until(lambda: NAME in names()), names)
    version = about(nuvio.wide)
    check("nobody else is said to have made it", version and not any("Tapframe" in text for text in seen()), seen)
    if nuvio.hands.real:
        left, top, right, _ = map(int, version)
        logo = (left - 40, top - 70, right + 40, top - 15)
        check("Nuvio shows our logo", until(lambda: nuvio.hands.share(logo, (255, 84, 104), 40) > 0.004), lambda: nuvio.hands.share(logo, (255, 84, 104), 40))
    nuvio.start()
    nuvio.click("Appearance") if nuvio.wide else (nuvio.scroll("Appearance"), nuvio.click("Appearance"))
    until(lambda: nuvio.shows("Back", "AMOLED Black"))
    # It would change the shortcuts of Nuvio.
    check("no other icon can be chosen", not nuvio.shows("App Icon") and not nuvio.shows("APP ICON"), seen)


def about(wide):
    """Opens what Nuvio says about itself, and finds the line with the version. In a small window that is a page of its own."""
    if wide:
        nuvio.click("System")
    else:
        nuvio.scroll("About")
        nuvio.click("About")
    return until(lambda: next((n["box"] for n in nuvio.screen() if n["text"].startswith("Version ")), None))


def a_setting():
    """A switch on one of our pages, with the file behind it."""
    before, title = nuvio.described()["value"], nuvio.described()["title"]
    row = lambda: (nuvio.switch() or {}).get("on")

    def saved():
        value = tomllib.loads(read(nuvio.config))
        for part in SWITCH.split("."):
            value = value.get(part, {})
        return value

    check("one of our pages opens", nuvio.our_page(), seen)
    nuvio.scroll(title)
    check("a switch shows its setting", row() == before, nuvio.switch)
    nuvio.press(*nuvio.switch()["box"])
    check("a click changes the file", until(lambda: saved() == (not before)), saved)
    check("and the switch", until(lambda: row() == (not before)), nuvio.switch)
    key, text = SWITCH.split(".")[1], read(nuvio.config)
    nuvio.config.write_text(re.sub(rf"(?m)^{key} = .*$", f"{key} = {str(before).lower()}", text), encoding="utf-8")
    check("a change in the file shows up", until(lambda: row() == before), nuvio.switch)
    nuvio.hands.key("Escape")
    check("Escape goes back to the list", until(lambda: nuvio.shows("Search study tools")), seen)
    if nuvio.hands.real:
        nuvio.our_page()
        nuvio.hands.click(8)
        check("so does the button of the mouse", until(lambda: nuvio.shows("Search study tools")), seen)


def keyboard():
    nuvio.click(CATEGORIES[-1])
    until(lambda: nuvio.focused() == CATEGORIES[-1])
    nuvio.hands.key("Down")
    check("the arrow keys reach the study tools", until(lambda: nuvio.focused() == OURS), nuvio.focused)
    nuvio.hands.key("Return")
    until(lambda: nuvio.shows(PAGE))
    nuvio.hands.key("Right")
    check("and lead into the page", until(lambda: nuvio.focused() not in (OURS, "")), nuvio.focused)


def search():
    nuvio.click("Search settings...")
    nuvio.hands.type("study")
    result = until(lambda: next((n["text"] for n in nuvio.screen() if n["text"].startswith(f"{OURS}\n")), None))
    check("Nuvio's search finds the study tools", result, seen)
    nuvio.click(result)
    check("and opens them", until(lambda: nuvio.shows(PAGE, "Back")), seen)
    nuvio.hands.key("Escape")
    check("back leads to the results", until(lambda: any(n["typed"] == "study" for n in nuvio.screen())), seen)
    nuvio.hands.key("Escape")
    until(lambda: nuvio.shows("Appearance"))


def nuvios_tracking():
    """Nuvio's page for tracking has AniList as one of the services, and the trackers of the study tools below them."""
    nuvio.tracking()
    nuvio.scroll("Connect AniList")
    place, above = nuvio.find("AniList"), nuvio.find("Connect MDBList")
    check("AniList is one of Nuvio's services", place and (not above or above["box"][3] < place["box"][1]), seen)
    picture("anilist")
    if LINUX:
        nuvio.click("Connect AniList")
        opened = nuvio.out / "opened.txt"
        way = r"https://delfostdev\.github\.io/nuvigo/anilist/#to=(127\.0\.0\.1:\d+/anilist/[0-9a-f]{32})"
        found = until(lambda: opened.exists() and re.search(way, opened.read_text()))
        check("the browser opens at once", found, lambda: opened.exists() and opened.read_text())
        check("and the card waits for it", until(lambda: nuvio.shows("Allow Nuvigo in your browser. It connects by itself then.", "Cancel")), seen)
        picture("anilist-waiting")
        text = "Allow Nuvigo in your browser. It connects by itself then."
        for _ in range(8):
            nuvio.wheel()
        check("the card can leave the screen", until(lambda: not nuvio.shows(text), 3), seen)
        for _ in range(8):
            nuvio.wheel(up=True)
        check("and still waits when it comes back", until(lambda: nuvio.shows(text) or nuvio.wheel(), 5), seen)
        # What the browser does when AniList has led it back.
        back = f"http://{found[1]}"
        with urllib.request.urlopen(back, timeout=10) as answer:
            check("the browser has a page to come back to", b"AniList is connected" in answer.read())
        asked = urllib.request.Request(back, data=trackers.TOKEN.encode(), headers={"Content-Type": "text/plain"})
        with urllib.request.urlopen(asked, timeout=10) as answer:
            check("Nuvigo takes the answer from there", answer.status == 204, answer.status)
        try:
            urllib.request.urlopen(asked, timeout=10)
            check("and only once", False)
        except urllib.error.HTTPError as error:
            check("and only once", error.code == 404, error.code)
    else:
        nuvio.config.write_text(read(nuvio.config) + f'\n[tracking.anilist]\ntoken = "{trackers.TOKEN}"\n', encoding="utf-8")
    check("then it says whose list it is", until(lambda: nuvio.shows("Connected as lister"), 8), seen)
    picture("anilist-connected")
    nuvio.scroll("Disconnect")
    nuvio.click("Disconnect")
    until(lambda: nuvio.shows("Disconnect AniList?"))
    time.sleep(0.4)
    boxes = [n["box"] for n in nuvio.screen() if "Disconnect" in (n["text"], n["label"])]
    nuvio.press(*max(boxes, key=lambda box: box[0]))
    check("it can be disconnected", until(lambda: nuvio.shows("Connect AniList") and 'token = ""' in read(nuvio.config)), seen)
    nuvio.scroll("Log in NihongoTracker")
    check("the trackers of the study tools are below", nuvio.shows("Log in NihongoTracker") and any(n["text"].lower() == "study tool trackers" for n in nuvio.screen()), seen)
    picture("study-trackers")
    nuvio.scroll("Library source" if nuvio.shows("Library source") else "Button in the player")
    check("with when a video counts", nuvio.shows("Button in the player"), seen)
    picture("study-trackers-2")
    nuvio.hands.key("Escape")
    until(lambda: not nuvio.shows("Back"))
    nuvio.start()
    nuvio.ours()
    nuvio.scroll("Tracking")
    check("the study tools have only their own", nuvio.shows("Tracking") and not nuvio.shows("AniList"), seen)
    nuvio.start()
    nuvio.click("Search settings...")
    nuvio.hands.type("anilist")
    result = until(lambda: next((n["text"] for n in nuvio.screen() if n["text"].startswith("AniList\n")), None))
    check("Nuvio's search finds it", result, seen)
    nuvio.click(result)
    # Nuvio shows its pages where they were scrolled to.
    check("and opens the page", until(lambda: nuvio.shows("Connect AniList") or nuvio.shows("Button in the player")), seen)
    nuvio.hands.key("Escape")
    nuvio.hands.key("Escape")
    until(lambda: nuvio.shows("Appearance"))


def another_tab():
    nuvio.our_page()
    nuvio.tab("Home")
    until(lambda: not nuvio.shows(ON_PAGE), 15)
    # That is for the tab that is open.
    nuvio.hands.key("Escape")
    time.sleep(0.4)
    nuvio.tab("Settings")
    check("the page is still open after a look at another tab", until(lambda: nuvio.shows(ON_PAGE)), seen)
    nuvio.tab("Settings")
    # That is our list next to the categories, and else Nuvio's list, where it was left.
    start = "Search study tools" if nuvio.wide else OURS
    check("a second click on the tab closes it", until(lambda: nuvio.shows(start) and not nuvio.shows("Back")), seen)


def narrow():
    nuvio.resize(NARROW)
    nuvio.scroll(OURS)
    picture("narrow-list")
    nuvio.click(OURS)
    check("they open in a narrow window", until(lambda: nuvio.shows(PAGE, "Back")), seen)
    picture("narrow")
    nuvio.hands.key("Escape")
    check("back leads to the place in the list", until(lambda: nuvio.shows("About", OURS) and not nuvio.shows(PAGE)), seen)
    check("Nuvio's pages open there too", works(), seen)
    nuvio.start()
    check("and nobody else is said to have made it", about(False) and not any("Tapframe" in text for text in seen()), seen)
    nuvio.start()
    nuvio.resize(WIDE)


def no_flag():
    raised.extend(f"flag {flag}" for flag in nuvio.flags())
    check("nothing is missing", not raised, raised)
    # Nuvio logs some of its own, for example without OpenGL. Ours have our classes in them, or nobody caught them.
    check("no exception was thrown", not nuvio.said("at study.") and not nuvio.said("Exception in thread"), nuvio.said_in)


def mistakes():
    """Exceptions in our own pages. They must never close Nuvio's window."""
    def theirs():
        return not nuvio.shows("Search study tools") and not nuvio.shows("Back") and (nuvio.shows("Appearance") or nuvio.shows("About"))

    size = WIDE if nuvio.wide else NARROW
    nuvio.resize(NARROW)
    nuvio.our_page()
    nuvio.scroll(nuvio.described()["title"])
    assert nuvio.ask("break study.page.Settings set") == "1", "the page has no method Settings.set any more"
    nuvio.press(*(place := nuvio.switch()["box"]))
    check("a mistake after a click closes the page", until(theirs), seen)
    # Now one of Nuvio's rows is under the mouse. An exception could leave the button down for Compose.
    nuvio.hands.move(int(place[0] + place[2]) // 2, int(place[1] + place[3]) // 2)
    time.sleep(0.7)
    check("and clicks on nothing else", theirs(), seen)
    check("it can be opened again", nuvio.offers_ours() and not nuvio.flags(), nuvio.flags)
    nuvio.resize(size)
    assert nuvio.ask("break study.page.StudyToolsKt Pages") == "1", "the page has no function Pages any more"
    nuvio.ours()
    check("a mistake while drawing raises the flag", until(lambda: any(f.startswith("settings: ") for f in nuvio.flags()), 8), nuvio.flags)
    check("and leaves Nuvio's settings alone", until(theirs) and not nuvio.offers_ours(), seen)
    check("which still work", works(), seen)
    nuvio.tab("Home")
    check("like all of Nuvio", until(lambda: nuvio.shows("No content sources")), seen)
    check("the log has what was thrown", nuvio.said("at study."), nuvio.said_in)


def end_with(method, where):
    assert nuvio.ask(f"break study.page.{method}") == "1", f"the page has no {method} any more"
    nuvio.ours()
    check(f"a mistake {where} raises the flag", until(lambda: nuvio.flags(), 8), nuvio.flags)
    check("and Nuvio goes on without our pages", until(lambda: not nuvio.offers_ours()) and works(), seen)


def a_mistake_at_the_start():
    """The same, but nothing of our pages has been drawn yet."""
    end_with("StudyToolsKt StudyToolsPane", "at the first drawing")


def a_mistake_in_the_background():
    """The same in what keeps our pages up to date, which nobody clicked on or drew."""
    end_with("Settings follow", "in the background")


def a_mistake_in_a_row_that_comes_back():
    """Compose takes up a row again that was on the screen before, which is another way to draw it."""
    nuvio.tracking()
    text = "Study tool trackers"
    check("our trackers are on Nuvio's page", until(lambda: nuvio.shows(text) or nuvio.wheel(), 30), seen)
    # On a Mac a turn of the wheel moves the page much less, so what counts is what is on the screen.
    check("they can leave the screen", until(lambda: nuvio.shows("Connect Trakt") and not nuvio.shows(text) or nuvio.wheel(up=True), 30), seen)
    a_mistake_in_nuvios_page()


def a_mistake_in_nuvios_page():
    """The same in what one of Nuvio's own pages has from us."""
    assert nuvio.ask("break study.page.TrackersKt StudyTrackers") == "1", "there is no StudyTrackers any more"
    if not nuvio.shows("Connect Trakt"):
        nuvio.tracking()
    # It is drawn once it comes into view.
    check("a mistake on one of Nuvio's pages raises the flag", until(lambda: nuvio.flags() or nuvio.wheel(), 30), nuvio.flags)
    nuvio.start()
    check("and Nuvio goes on without our part", until(lambda: not nuvio.offers_ours()) and works(), seen)
    nuvio.start()
    nuvio.tracking()
    check("also on that page", nuvio.shows("Connect MDBList", "Sources") and not nuvio.shows("AniList") and not nuvio.shows("Log in NihongoTracker"), seen)


def the_next_start():
    check("the next start leaves the settings alone", nuvio.flags() and not nuvio.said("settings prepared"), nuvio.flags)
    check("they open without our entry", works() and not nuvio.offers_ours(), seen)


def renamed(path):
    """A copy of Nuvio in which a function of the settings has another name, and Nuvio itself works."""
    copy = OUT / "renamed"
    shutil.copytree(path, copy / "nuvio", copy_function=link, symlinks=True)
    settings = next((copy / "nuvio").rglob("Nuvio.cfg"))
    old, new = b"SettingsSidebarItem", b"SettingsSidebarPart"
    with zipfile.ZipFile(next(settings.parent.glob("composeApp*.jar"))) as jar, zipfile.ZipFile(settings.parent / "renamed.jar", "w") as changed:
        for name in jar.namelist():
            if name.startswith("com/nuvio/app/features/settings/Settings") and old in (data := jar.read(name)):
                changed.writestr(name, data.replace(old, new))
    text = settings.read_text(encoding="utf-8")
    settings.unlink()
    settings.write_text(text.replace("app.classpath=", "app.classpath=$APPDIR/renamed.jar\napp.classpath=", 1), encoding="utf-8")
    return copy / "nuvio"


def link(source, target):
    try:
        os.link(source, target)
    except OSError:
        shutil.copy2(source, target)


def something_missing():
    check("a missing function raises the flag", until(lambda: nuvio.flags(), 12) and all("SettingsSidebarItem" in f for f in nuvio.flags()), nuvio.flags)
    check("Nuvio's settings are as without us", works() and not nuvio.offers_ours(), seen)
    nuvio.start()
    nuvio.resize(NARROW)
    check("in a narrow window as well", works() and not nuvio.offers_ours(), seen)


def prepared():
    """After this run the classes that it used are prepared for the next one."""
    nuvio.our_page()
    since = time.time()
    check("Nuvio ends well", nuvio.quit(), nuvio.said_in)
    made = archive()
    check(f"its classes are prepared ({made and made.stat().st_size >> 20} MB, {time.time() - since:.0f} seconds)", made, nuvio.said_in)


def quickly():
    """The next start uses them, and nothing is missing in it."""
    lines = (nuvio.out / "classes.txt").read_text(encoding="utf-8", errors="replace").splitlines()
    ready = sum("shared objects file" in line for line in lines)
    check(f"the next start uses them ({ready} of {len(lines)} classes)", ready > len(lines) / 2)
    check("with everything of ours", nuvio.our_page() and not nuvio.flags(), nuvio.flags)
    nuvio.ask("hang")
    check("a Nuvio that never ends is ended", nuvio.quit() and nuvio.said("so Nuvigo ended it"), nuvio.said_in)


def damaged():
    """Java does not notice every damage. Then it crashes at the start."""
    check("Nuvio starts without them when they are damaged", not archive() and nuvio.said("does without them"), nuvio.said_in)
    check("with everything of ours", nuvio.our_page() and not nuvio.flags(), nuvio.flags)


def archive():
    return next((OUT / "quick").rglob("*.jsa"), None)


FIRST = [brand, entry, a_setting, keyboard, search, nuvios_tracking, another_tab, narrow, no_flag, mistakes]
# These need the layout with the categories. GitHub's smallest displays have no room for it.
WIDE_ONLY = [entry, keyboard]


def session(path, name, tests, chosen, **more):
    global nuvio
    nuvio = Nuvio(path, name, chosen.simulated, **more)
    started = time.time()
    try:
        if not until(lambda: nuvio.process.poll() is not None or nuvio.shows("Settings"), 90) or not nuvio.shows("Settings"):
            check(f"Nuvio starts ({name})", False, nuvio.flags)
            return
        nuvio.hands.fill()
        print(f"Nuvio is open after {driver.started_in(time.time() - started)} ({name}), with {'real' if nuvio.hands.real else 'played'} input", flush=True)
        nuvio.start()
        if not nuvio.wide:
            check("the window is too small for the categories", nuvio.size()[0] < 1100, nuvio.size)
        for test in tests:
            if test in WIDE_ONLY and not nuvio.wide:
                print(f"----  {test.__name__} is left out", flush=True)
                continue
            try:
                nuvio.start()
                test()
            except Exception as error:
                check(f"{test.__name__} runs to its end", False, f"{type(error).__name__}: {error}")
        if chosen.keep:
            print("Nuvio stays open until Ctrl+C.", flush=True)
            signal.pause() if hasattr(signal, "pause") else time.sleep(1e6)
    finally:
        nuvio.close()


def used(path, chosen):
    session(path, "whole", [t for t in FIRST if not chosen.only or t.__name__ in chosen.only], chosen)
    if not chosen.only and not chosen.keep:
        session(path, "whole", [the_next_start], chosen)


def spoiled(path, chosen):
    session(path, "start", [a_mistake_at_the_start], chosen)
    session(path, "background", [a_mistake_in_the_background], chosen)
    session(path, "tracking", [a_mistake_in_nuvios_page], chosen)
    session(path, "again", [a_mistake_in_a_row_that_comes_back], chosen)
    session(renamed(path), "missing", [something_missing], chosen)


def quick(path, chosen):
    """Three starts one after the other: the first one is as slow as Nuvio's own."""
    session(path, "quick", [prepared], chosen, environment={"STUDY_TOOLS_QUICK": "1"})
    if made := archive():
        session(path, "quick", [quickly], chosen, java="-Xlog:class+load=info:file=classes.txt")
        content = made.read_bytes()
        made.write_bytes(content[:1 << 20] + bytes(255 - byte for byte in content[1 << 20:]))
        session(path, "quick", [damaged], chosen, java="-XX:-CreateCoredumpOnCrash")


def main():
    global OUT
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--nuvio", metavar="PATH")
    options.add_argument("--version", default="*", metavar="0.1.45-beta")
    options.add_argument("--only", nargs="+", choices=[t.__name__ for t in FIRST], default=[], metavar="CHECK", help="some of the checks in the unchanged Nuvio")
    options.add_argument("--part", choices=["1/3", "2/3", "3/3"], help="the unchanged Nuvio, a spoiled one, or the quick start")
    options.add_argument("--simulated", action="store_true", help="play the input inside Nuvio, as it is done on Windows and macOS")
    options.add_argument("--keep", action="store_true")
    options.add_argument("--ask", metavar="LINE")
    chosen = options.parse_args()
    if chosen.ask:
        with socket.create_connection(("127.0.0.1", int((OUT / "port").read_text())), timeout=10) as line:
            line.sendall(chosen.ask.encode() + b"\n")
            print(b"".join(iter(lambda: line.recv(65536), b"")).decode())
        return
    if not PROGRAM.exists() or not PROBE.exists():
        sys.exit("Build it first: agent/build.sh && cargo build")
    downloaded = [f.parent for f in ROOT.glob(f"target/player-check*/mod/data/nuvio/{chosen.version}/complete")]
    path = Path(chosen.nuvio).resolve() if chosen.nuvio else max(downloaded, key=os.path.getmtime, default=None)
    if not path or not path.is_dir():
        sys.exit("There is no such Nuvio. Run tests/player/check.py first, which downloads one, or give an unpacked one with --nuvio PATH.")
    parts = [used] if chosen.only or chosen.keep else [used, spoiled, quick]
    if chosen.part:
        number = int(chosen.part[0])
        parts, OUT = parts[number - 1:number], OUT.with_name(f"{OUT.name}-{number}")
    shutil.rmtree(OUT, ignore_errors=True)
    (OUT / "pictures").mkdir(parents=True)
    started = time.time()
    try:
        for part in parts:
            part(path, chosen)
        print(f"\n{len(passed)} passed, {len(failed)} failed, {time.time() - started:.0f} seconds. Pictures and logs: {OUT}")
    except KeyboardInterrupt:
        pass
    finally:
        (OUT / "failed.txt").write_text("\n".join([platform.platform(), *failed, *raised, ""]) if failed else "", encoding="utf-8")
    sys.exit(1 if failed or not passed else 0)


if __name__ == "__main__":
    main()
