#!/usr/bin/env python3
"""Starts the real Nuvio with this build of nuvio-memento and uses the study tools in Nuvio's own settings.

    agent/build.sh && cargo build
    python3 tests/settings/check.py                          the newest Nuvio that the player check has downloaded
    python3 tests/settings/check.py --version 0.1.44-beta    another one of those
    python3 tests/settings/check.py --nuvio PATH             your own copy, as an unpacked folder
    python3 tests/settings/check.py --keep                   leaves it open afterwards
    python3 tests/settings/check.py --ask screen             what is on the screen of the one that was left open

Nuvio runs without an account, with a home and a display of its own. First everything is used as a person would. Then
some of our pages throw exceptions, and in the end there is a Nuvio in which something has another name.
Pictures and logs are in target/settings-check.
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

OUT = ROOT / "target" / "settings-check"
WINDOWS, LINUX = os.name == "nt", sys.platform.startswith("linux")
PROGRAM = ROOT / "target" / "debug" / ("nuvio-memento.exe" if WINDOWS else "nuvio-memento")
PROBE = ROOT / "agent" / "build" / "probe.jar"
OURS, WIDE, NARROW = "Study tools", (1280, 720), (900, 720)
# A page of ours, and a switch on it.
PAGE, SWITCH = "Popup", "popup.show-conjugation"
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
    """The complete Nuvio, open at its first page."""

    def __init__(self, path, name, simulated=False):
        self.out = OUT / name
        self.mod, home = self.out / "mod", self.out / "home"
        kept = home / "Nuvio" if WINDOWS else home / "Library/Application Support/Nuvio" if sys.platform == "darwin" else home / ".config/nuvio"
        for folder in (kept, self.mod / "config"):
            folder.mkdir(parents=True, exist_ok=True)
        for file, content in KEPT.items():
            (kept / f"{file}.properties").write_text(content + "\n", encoding="utf-8")
        self.config = self.mod / "config" / "config.toml"
        # Nuvio's own dialog for updates stays away while updates come from here, and there is nothing to ask at this address.
        self.config.write_text(f"[nuvio]\npath = '{path}'\n[updates]\nnuvio = \"notify\"\nself = \"off\"\n", encoding="utf-8")
        with socket.socket() as line:
            line.bind(("127.0.0.1", 0))
            self.port = line.getsockname()[1]
        (OUT / "port").write_text(str(self.port))
        self.log = open(self.out / "nuvio.txt", "wb")
        left_out = ("WAYLAND_DISPLAY", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_BIN_HOME", "XDG_CURRENT_DESKTOP") if LINUX else ()
        environment = {name: value for name, value in os.environ.items() if name not in left_out} | {
            "HOME": str(home),
            "NUVIO_MEMENTO_HOME": str(self.mod),
            "NUVIO_MEMENTO_DEBUG": "1",
            "NUVIO_MEMENTO_ALONE": "1",
            "NUVIO_MEMENTO_GITHUB": "http://127.0.0.1:9",
            "JAVA_TOOL_OPTIONS": f'"-Duser.home={home}" "-javaagent:{PROBE}={self.port}"',
        }
        if WINDOWS:
            environment |= {"APPDATA": str(home), "LOCALAPPDATA": str(home)}
        self.display, command = None, []
        if LINUX:
            self.display = driver.Display(self.log)
            environment |= {"DISPLAY": self.display.name, "XDG_RUNTIME_DIR": self.display.folder, "GDK_BACKEND": "x11", "PULSE_SERVER": "none", "DBUS_SESSION_BUS_ADDRESS": "disabled:"}
            if shutil.which("dbus-run-session"):
                command = ["dbus-run-session", "--"]
        self.process = subprocess.Popen([*command, PROGRAM, "run"], env=environment, stdout=self.log, stderr=self.log, start_new_session=True, cwd=self.out)
        self.hands = driver.Real(self.display.name) if LINUX else Played(self.ask)
        if LINUX and simulated:
            self.hands, real = Played(self.ask), self.hands
            self.hands.fill, self.hands.picture = real.fill, real.picture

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

    def scroll(self, text, times=30):
        """Turns the wheel until something is on the screen as a whole."""
        for _ in range(times):
            node = self.find(text, 0.1)
            if node and node["box"][3] < WIDE[1] - 20:
                return
            self.hands.move(600, 400)
            self.hands.click(5, 3) if self.hands.real else self.hands.click(5)
            time.sleep(0.15)

    def focused(self):
        return next((n["text"] or n["label"] for n in self.screen() if n["focused"]), "")

    def resize(self, size):
        self.ask("size {} {}".format(*size))

    def described(self):
        """What the program tells every page about SWITCH."""
        request = urllib.request.Request(f"{self.ask('address')}/agent/settings", b'{"do": "get"}', {"Content-Type": "application/json"})
        pages = json.load(urllib.request.urlopen(request, timeout=10))["settings"]["pages"]
        return next(i for p in pages for g in p["groups"] for i in g["items"] if i["id"] == SWITCH)

    def flags(self):
        state = self.mod / "data" / "state.json"
        flags = json.loads(state.read_text(encoding="utf-8"))["flags"] if state.exists() else {}
        return [f"{flag['name']}: {flag['found']}" for raised in flags.values() for flag in raised]

    def said(self, text):
        return text in (self.out / "nuvio.txt").read_text(encoding="utf-8", errors="replace")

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
passed, failed = [], []


def until(test, seconds=4.0):
    """Waits for something to become true, and gives the last answer."""
    end = time.time() + seconds
    while not (value := test()) and time.time() < end:
        time.sleep(0.07)
    return value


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


def works(page, part):
    """One of Nuvio's own pages opens and closes."""
    nuvio.click(page)
    opened = until(lambda: nuvio.shows("Back", part))
    # The page is still coming in, and nobody is that quick.
    time.sleep(0.4)
    nuvio.hands.key("Escape")
    return opened and until(lambda: not nuvio.shows("Back"))


# ---- The checks ----


def entry():
    nuvio.tab("Settings")
    place = nuvio.find(OURS)
    above = nuvio.find(CATEGORIES[-1])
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
    check("and its pages open", works("Playback", "Player"), seen)


def a_setting():
    """A switch on one of our pages, with the file behind it."""
    before = nuvio.described()["value"]
    row = lambda: (nuvio.switch() or {}).get("on")

    def saved():
        value = tomllib.loads(nuvio.config.read_text(encoding="utf-8"))
        for part in SWITCH.split("."):
            value = value.get(part, {})
        return value

    nuvio.click(OURS)
    nuvio.click(PAGE)
    check("one of our pages opens", until(lambda: nuvio.shows("Back") and nuvio.switch()), seen)
    check("a switch shows its setting", row() == before, nuvio.switch)
    nuvio.press(*nuvio.switch()["box"])
    check("a click changes the file", until(lambda: saved() == (not before)), saved)
    check("and the switch", until(lambda: row() == (not before)), nuvio.switch)
    text = nuvio.config.read_text(encoding="utf-8")
    nuvio.config.write_text(re.sub(rf"(?m)^{SWITCH.split('.')[1]} = .*$", f"{SWITCH.split('.')[1]} = {str(before).lower()}", text), encoding="utf-8")
    check("a change in the file shows up", until(lambda: row() == before), nuvio.switch)
    nuvio.hands.key("Escape")
    check("Escape goes back to the list", until(lambda: nuvio.shows("Search study tools")), seen)
    if nuvio.hands.real:
        nuvio.click(PAGE)
        until(lambda: nuvio.shows("Back"))
        time.sleep(0.4)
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
    nuvio.click("Look")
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


def another_tab():
    nuvio.click(OURS)
    nuvio.click(PAGE)
    until(lambda: nuvio.shows("Back"))
    nuvio.tab("Home")
    until(lambda: not nuvio.shows(PAGE))
    nuvio.tab("Settings")
    check("the page is still open after a look at another tab", until(lambda: nuvio.shows("Back", PAGE)), seen)
    nuvio.tab("Settings")
    check("a second click on the tab leads to its start", until(lambda: nuvio.shows("Search study tools") and not nuvio.shows("Back")), seen)


def narrow():
    nuvio.click("Look")
    nuvio.resize(NARROW)
    until(lambda: not nuvio.shows("System"))
    nuvio.scroll(OURS)
    picture("narrow-list")
    nuvio.click(OURS)
    check("they open in a narrow window", until(lambda: nuvio.shows(PAGE, "Back")), seen)
    picture("narrow")
    nuvio.hands.key("Escape")
    check("back leads to the place in the list", until(lambda: nuvio.shows("About", OURS) and not nuvio.shows(PAGE)), seen)
    check("Nuvio's pages open there too", works("About", "Privacy Policy") if nuvio.find("About") else False, seen)
    nuvio.resize(WIDE)
    until(lambda: nuvio.shows("System"))


def no_flag():
    check("nothing is missing", not nuvio.flags(), nuvio.flags)
    check("no exception was thrown", not nuvio.said("Exception"), lambda: str(nuvio.out / "nuvio.txt"))


def mistakes():
    """Exceptions in our own pages. They must never close Nuvio's window."""
    nuvio.click(OURS)
    nuvio.click(PAGE)
    until(lambda: nuvio.shows("Back") and nuvio.switch())
    assert nuvio.ask("break nuviomemento.page.Settings set") == "1", "the page has no method Settings.set any more"
    nuvio.press(*nuvio.switch()["box"])
    check("a mistake after a click closes the page", until(lambda: nuvio.shows("Appearance")), seen)
    check("and it can be opened again", not nuvio.flags() and nuvio.shows(OURS), nuvio.flags)
    assert nuvio.ask("break nuviomemento.page.StudyToolsKt Pages") == "1", "the page has no function Pages any more"
    nuvio.click(OURS)
    check("a mistake while drawing raises the flag", until(lambda: any(f.startswith("settings: ") for f in nuvio.flags()), 8), nuvio.flags)
    check("and leaves Nuvio's settings alone", until(lambda: nuvio.shows("Appearance") and not nuvio.shows(OURS)), seen)
    nuvio.click("Media")
    check("which still work", works("Playback", "Player"), seen)
    nuvio.tab("Home")
    check("like all of Nuvio", until(lambda: nuvio.shows("No content sources")), seen)


def the_next_start():
    check("the next start leaves the settings alone", nuvio.flags() and not nuvio.said("settings prepared"), nuvio.flags)
    nuvio.tab("Settings")
    check("they open without our entry", until(lambda: nuvio.shows("Appearance")) and not nuvio.shows(OURS), seen)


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
    nuvio.tab("Settings")
    nuvio.click("Media")
    check("Nuvio's settings are as without us", works("Playback", "Player") and not nuvio.shows(OURS), seen)
    nuvio.resize(NARROW)
    until(lambda: not nuvio.shows("System"))
    nuvio.scroll("About")
    check("in a narrow window as well", nuvio.shows("About") and not nuvio.shows(OURS), seen)


FIRST = [entry, a_setting, keyboard, search, another_tab, narrow, no_flag, mistakes]


def session(path, name, tests, chosen):
    global nuvio
    nuvio = Nuvio(path, name, chosen.simulated)
    started = time.time()
    try:
        if not until(lambda: nuvio.process.poll() is not None or nuvio.shows("Settings"), 90) or not nuvio.shows("Settings"):
            check(f"Nuvio starts ({name})", False, nuvio.flags)
            return
        nuvio.hands.fill()
        print(f"Nuvio is open after {time.time() - started:.0f} seconds ({name}), with {'real' if nuvio.hands.real else 'played'} input", flush=True)
        for test in tests:
            try:
                test()
            except Exception as error:
                check(f"{test.__name__} runs to its end", False, f"{type(error).__name__}: {error}")
        if chosen.keep:
            print("Nuvio stays open until Ctrl+C.", flush=True)
            signal.pause() if hasattr(signal, "pause") else time.sleep(1e6)
    finally:
        nuvio.close()


def main():
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--nuvio", metavar="PATH")
    options.add_argument("--version", default="*", metavar="0.1.45-beta")
    options.add_argument("--only", nargs="+", choices=[t.__name__ for t in FIRST], default=[], metavar="CHECK", help="some of the checks in the unchanged Nuvio")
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
    shutil.rmtree(OUT, ignore_errors=True)
    (OUT / "pictures").mkdir(parents=True)
    started = time.time()
    try:
        session(path, "whole", [t for t in FIRST if not chosen.only or t.__name__ in chosen.only], chosen)
        if not chosen.only and not chosen.keep:
            session(path, "whole", [the_next_start], chosen)
            session(renamed(path), "missing", [something_missing], chosen)
        print(f"\n{len(passed)} passed, {len(failed)} failed, {time.time() - started:.0f} seconds. Pictures and logs: {OUT}")
    except KeyboardInterrupt:
        pass
    finally:
        (OUT / "failed.txt").write_text("\n".join([platform.platform(), *failed, ""]) if failed else "", encoding="utf-8")
    sys.exit(1 if failed or not passed else 0)


if __name__ == "__main__":
    main()
