#!/usr/bin/env python3
"""Uses the settings page with a real mouse and keyboard on a hidden display, and looks at what is saved.

    python3 tests/page/check.py --nuvio DIR                     with this build of Nuvigo and its config file
    python3 tests/page/check.py --nuvio DIR --standin           what a program can do wrong, played by standin.py
    python3 tests/page/check.py --nuvio DIR --only keys colours
    python3 tests/page/check.py --nuvio DIR --built             does not compile the page again

DIR is an unpacked Nuvio. Fails with an exit code."""
import argparse
import os
import sys
import time
from pathlib import Path

import preview
from preview import OUT, Preview
from program import Program
from standin import StandIn, item

CHECKS, failed = [], []


def check(function):
    CHECKS.append((function, False))
    return function


def check_standin(function):
    CHECKS.append((function, True))
    return function


def until(condition, seconds=4.0):
    end = time.time() + seconds
    while time.time() < end:
        if condition():
            return True
        time.sleep(0.1)
    return False


def report(name, passed, found=""):
    print(f"{'ok  ' if passed else 'FAIL'}  {name}{'' if passed else f': {found}'}", flush=True)
    if not passed:
        failed.append(name)


class Page(Preview):
    """The page and what it saves."""

    def __init__(self, nuvio, program, *options):
        super().__init__(nuvio, program.url, options)
        self.program = program

    def saved(self, name, place, value):
        """Something ends up in the config file."""
        report(name, until(lambda: self.program.saved(*place.split(".")) == value), self.program.saved(*place.split(".")))

    def shows(self, name, text, exact=True, gone=False):
        passed = until(lambda: bool(self.find(text, exact, wait=0)) != gone)
        report(name, passed, [n["text"] for n in self.tree() if "text" in n])

    def start(self, page=None):
        """Back to the list of pages, and to one of them."""
        for _ in range(5):
            if self.find("Search study tools", wait=0) and not self.find("Back", wait=0):
                break
            self.hands.key("Escape")
            time.sleep(0.2)
        if page:
            self.click(page, last=True)
            self.find("Back")

    @property
    def focus(self):
        """What has it, in the dialog if one is open."""
        return ([n["focused"] for n in self.tree() if "focused" in n] or [""])[-1]

    def slider(self, title):
        return next(n for n in self.tree() if n.get("text") == title and "range" in n)

    def drag(self, slider, share):
        """Pulls the thumb of a slider to a part of its way, from 0 to 1."""
        width = slider["right"] - slider["left"] - 20
        now = next(n for n in self.tree() if n.get("text") == slider["text"] and "range" in n)
        self.hands.move(now["left"] + 10 + int(width * share) - 90, now["y"])
        self.hands.button(1, True)
        self.hands.move(now["left"] + 10 + round(width * share), now["y"])
        self.hands.button(1, False)

    def pull(self, start, end):
        """Drags with the mouse, slowly enough for a list to follow."""
        self.hands.move(*start)
        self.hands.button(1, True)
        time.sleep(0.3)
        for step in range(1, 13):
            self.hands.move(start[0] + (end[0] - start[0]) * step // 12, start[1] + (end[1] - start[1]) * step // 12)
            time.sleep(0.03)
        time.sleep(0.4)
        self.hands.button(1, False)
        time.sleep(0.4)

    def clear(self):
        self.ready()
        self.hands.key("Ctrl+a")
        self.hands.key("BackSpace")


@check
def switches(page):
    page.start("Looking words up")
    page.click("Middle mouse button")
    page.saved("a click on a switch saves it", "search.middle-click", True)
    page.hands.key("space")
    page.saved("the space bar turns it back", "search.middle-click", False)
    page.hands.key("Return")
    page.saved("so does Enter", "search.middle-click", True)
    page.click("Never pause")
    page.saved("one switch can make another one useless", "search.keep-playing", True)
    time.sleep(0.8)
    page.click("Pause at the subtitle")
    report("a dimmed switch cannot be used", not until(lambda: page.program.saved("search", "pause-on-hover") is not False, 0.8))
    page.click("Never pause")
    time.sleep(0.8)
    page.click("Pause at the subtitle")
    page.saved("it wakes up with what it needs", "search.pause-on-hover", True)


@check
def choices(page):
    page.start("Popup")
    page.click("Theme")
    page.shows("a choice opens a list", "Done")
    page.click("Light")
    page.saved("the chosen one is saved", "popup.theme", "light")
    page.shows("and the list closes", "Done", gone=True)
    page.click("Theme")
    page.hands.key("Escape")
    page.shows("Escape closes a list", "Done", gone=True)
    page.shows("and stays on the page", "Accent color")
    page.saved("without changing anything", "popup.theme", "light")


@check
def fonts(page):
    page.start("Popup")
    page.click("Single kanji")
    page.shows("a font can be typed", "Search, or type something else")
    page.write("My Font 5")
    page.shows("it is offered as it is", "My Font 5")
    page.hands.key("Return")
    page.saved("Enter takes it", "popup.kanji-font", "My Font 5")


@check
def numbers(page):
    page.start("Popup")
    page.drag(page.slider("Width"), 0.5)
    page.saved("a slider saves where it is let go", "popup.width", 820)
    page.shows("the number follows", "820 px")
    page.click("Width")
    page.shows("the dialog tells the limits", "From 240 px to 1400 px. Default 500 px")
    page.write("9999")
    page.hands.key("Return")
    page.shows("a number that is too large is explained", "From 240 px to 1400 px.")
    page.clear()
    page.write("640")
    page.hands.key("Return")
    page.saved("a typed number is saved", "popup.width", 640)
    page.click("Width")
    page.click("Use default")
    page.saved("the default comes back", "popup.width", 500)
    page.start("First subtitle")
    page.click("Size")
    page.write("6,2")
    page.hands.key("Return")
    page.saved("a share is typed in percent, with a comma too", "subtitle.primary.size", 0.062)


@check
def texts(page):
    page.start("Popup")
    page.click("CSS file")
    page.write("~/my style.css")
    page.shows("a space in a field stays in the field", "~/my style.css")
    page.hands.key("Return")
    page.saved("a text is saved", "popup.custom-css", "~/my style.css")
    page.click("CSS file")
    page.write("other")
    page.click("Cancel")
    page.saved("Cancel keeps the old one", "popup.custom-css", "~/my style.css")
    page.start("Cards")
    page.click("API key")
    page.write("word7")
    page.shows("a secret is hidden", "word7", gone=True)
    page.hands.key("Return")
    page.saved("and saved", "anki.api-key", "word7")
    page.shows("also on the page", "word7", exact=False, gone=True)


@check
def lines(page):
    page.start("Second subtitle")
    page.click("Translation")
    page.clear()
    page.write("es")
    page.hands.key("Return")
    page.write("en")
    page.hands.key("Tab")
    report("Tab leads on to the buttons", until(lambda: page.focus == "Cancel"), page.focus)
    page.hands.key("Shift+Tab")
    report("and back", until(lambda: page.focus == "es\nen"), page.focus)
    page.hands.key("Ctrl+Return")
    page.saved("a list has one entry on each line", "subtitle.secondary.languages", ["es", "en"])


@check
def colours(page):
    page.start("First subtitle")
    page.click("Background color")
    page.click("#00000000", last=True)
    page.clear()
    page.write("#112233")
    page.drag(page.slider("Opacity"), 0.5)
    page.click("Save")
    page.saved("a colour with half of its opacity", "subtitle.primary.background", "#11223380")
    page.click("Text color")
    page.click("#FFFFFF", last=True)
    page.clear()
    page.write("red")
    page.hands.key("Return")
    page.shows("what is not a colour is explained", "Write it like", exact=False)
    page.click("Cancel")
    page.saved("and not saved", "subtitle.primary.color", "#FFFFFF")
    page.start("Second subtitle")
    page.click("Background color")
    page.drag(page.slider("Hue"), 0.5)
    page.drag(page.slider("Saturation"), 1)
    page.drag(page.slider("Brightness"), 1)
    page.click("Save")
    colour = lambda: page.program.saved("subtitle", "secondary", "background")
    report("a colour picked for something invisible can be seen", until(lambda: colour() not in ("#00000000",) and len(colour()) == 7), colour())


@check
def keys(page):
    page.start("Keys")
    page.click("Make a card")
    page.click("Ctrl + D", last=True)
    page.shows("keys are recorded", "Press the keys")
    page.hands.key("Ctrl+k")
    page.shows("also ones that Nuvio uses itself", "Ctrl + K")
    page.click("Add keys")
    page.hands.key("Alt+Shift+F5")
    page.click("Add keys")
    page.hands.key("Escape")
    page.shows("Escape only ends the recording", "Add keys")
    page.click("Save")
    page.saved("two combinations for one thing", "keys.add-card", ["Ctrl+K", "Alt+Shift+F5"])
    page.click("Search for a word")
    page.click("Remove")
    page.click("Save")
    page.saved("no keys at all", "keys.search", "")
    page.click("Next word")
    page.click("Ctrl + Down", last=True)
    page.hands.key("comma")
    page.click("Save")
    page.saved("signs have names", "keys.next-word", "Comma")


@check
def templates(page):
    page.start("Cards")
    page.click("Front")
    page.clear()
    page.write("<b>")
    page.click("Insert a marker")
    page.write("without furigana")
    page.shows("markers can be searched", "Nothing has this name")
    page.clear()
    page.write("expression")
    page.hands.key("Return")
    report("the field has the focus again", until(lambda: page.focus == "<b>{expression}"), page.focus)
    page.write("</b>")
    page.shows("a marker is put where the cursor is", "<b>{expression}</b>")
    page.click("Save")
    page.saved("a field of a card", "anki.profiles.default.term.fields.Front", "<b>{expression}</b>")


@check
def records(page):
    """The dictionaries, which go by their names."""
    page.start("Dictionaries")
    names = lambda: page.program.saved("dictionaries", "order")
    place = lambda name: page.reach(name)["y"]
    report("they are sorted by name at first", place("Made-up names") < place("Made-up verbs") < place("Made-up words"))
    page.pull((1196, place("Made-up names") + 10), (1196, place("Made-up verbs") + 24))
    report("a record can be dragged to another place", until(lambda: names() == ["Made-up verbs", "Made-up names", "Made-up words"]), names())
    report("and stands there", until(lambda: place("Made-up verbs") < place("Made-up names")))
    switch = next(n for n in page.tree() if "on" in n and abs(n["y"] - page.reach("Made-up words")["y"]) < 30)
    page.hands.move(switch["x"], switch["y"])
    page.hands.click()
    page.saved("its switch works in the list", "dictionaries.disabled", ["Made-up words"])
    page.click("Made-up words")
    page.shows("a record opens", "On cards")
    page.click("Move up")
    report("and moves up", until(lambda: names() == ["Made-up verbs", "Made-up words", "Made-up names"]), names())
    page.shows("it tells its place", "Place 2 of 3")
    page.hands.key("Return")
    report("Enter moves it on", until(lambda: names() == ["Made-up words", "Made-up verbs", "Made-up names"]), names())
    report("at the top the focus goes to the other way", until(lambda: page.focus == "Move down"), page.focus)
    page.click("Remove")
    page.shows("removing asks first", "Cancel")
    page.hands.key("Escape")
    page.shows("Escape keeps it", "On cards")
    page.click("Remove")
    page.click("Remove", last=True)
    page.shows("a removed one leads back to the list", "Made-up words", gone=True)
    page.shows("where the others are", "Made-up names")
    file = page.program.home / "Made-up words.zip"
    page.click("Add a dictionary")
    page.write("/nothing/here.zip")
    page.hands.key("Return")
    page.shows("a mistake is explained in the dialog", "here.zip", exact=False)
    page.clear()
    page.write(str(file))
    page.hands.key("Return")
    page.shows("a dictionary is added from its file", "Made-up words")


@check
def sources(page):
    """They go by their numbers, which change when they move."""
    page.start("Word audio")
    names = lambda: [s["name"] for s in page.program.saved("audio", "sources")]
    before = names()
    page.click("Add a source")
    page.write("http://127.0.0.1:1/{term}.mp3")
    page.hands.key("Return")
    report("a source is added", until(lambda: len(names()) == len(before) + 1), names())
    page.shows("and opens, to be filled in", "Not a recording")
    page.click("Name")
    page.write("Mine")
    page.hands.key("Return")
    report("its name can be changed", until(lambda: names()[-1] == "Mine"), names())
    page.click("Move up")
    report("it moves", until(lambda: names()[-2:] == ["Mine", before[-1]]), names())
    page.shows("and the page stays with it", "http://127.0.0.1:1/{term}.mp3")
    page.click("Remove")
    page.click("Remove", last=True)
    report("it is removed, and nothing else", until(lambda: names() == before), names())
    page.shows("the list is shown again", "Add a source")


@check
def commands(page):
    """Keys for commands of mpv, a list that is empty at first."""
    page.start("Keys")
    none, add = page.reach("Nothing here yet"), page.reach("Add a command")
    report("an empty list fills its card", none["right"] - none["left"] > 800, none)
    gap = page.hands.share((none["left"] - 6, none["y"], none["left"] - 4, add["y"]), (13, 13, 13), away=4)
    report("which is in one piece", gap == 0, gap)
    page.click("Add a command")
    page.write("screenshot")
    page.hands.key("Return")
    page.shows("the list makes room", "Add a command", gone=True)
    page.shows("for the new command", "Remove")
    page.picture("command")
    report("and saved without a key", until(lambda: page.program.saved("keys", "mpv") == {"": "screenshot"}), page.program.saved("keys", "mpv"))


@check
def files(page):
    """Paths are chosen with the dialog of the system, which gets the keyboard here because nothing else would give it."""
    first, second = page.program.home / "first.lua", page.program.home / "second.lua"
    for file in first, second:
        file.write_text("-- made up\n")
    page.start("Dictionaries")
    page.click("Add a dictionary")
    page.click("Browse")
    report("the dialog of the system opens", page.hands.front())
    report("the page goes on behind it", bool(page.tree()))
    page.hands.key("Escape")
    report("Escape closes it", until(lambda: not page.hands.front(wait=0)))
    page.shows("and nothing was chosen", "JMdict_english.zip", exact=False)
    page.click("Cancel")
    page.start("Player")
    page.click("Scripts")
    for file, now in (first, str(first)), (second, f"{first}\n{second}"):
        page.click("Browse")
        page.hands.front()
        page.write(str(file))
        page.hands.key("Return")
        report("a chosen file is in the field, as one more line", until(lambda: not page.hands.front(wait=0) and page.focus == now), page.focus)
        page.write("x")
        report("which has the keyboard again", until(lambda: page.focus == now + "x"), page.focus)
        page.hands.key("BackSpace")
    report("and nothing is saved yet", not page.program.saved("mpv", "scripts"))
    page.click("Save")
    page.saved("until it is", "mpv.scripts", [str(first), str(second)])


@check
def profiles(page):
    """Actions that ask for a text or for a confirmation first."""
    page.start("Cards")
    page.click("New profile")
    page.write("Reading")
    page.hands.key("Return")
    page.saved("an action gets the text it asks for", "anki.profile", "Reading")
    page.click("This profile")
    page.shows("another one asks whether it is meant", "Cancel")
    report("with the focus on the button that does it", until(lambda: page.focus not in ("", "Cancel")), page.focus)
    page.hands.key("Return")
    page.saved("and does it", "anki.profile", "default")


@check
def actions(page):
    page.start("Updates and files")
    page.click("Open")
    opened = page.program.home / "opened"
    report("the settings file can be opened", until(opened.exists) and opened.read_text().strip() == str(page.program.config), opened.exists() and opened.read_text())


@check
def outside(page):
    """The file is changed by hand while the page is open."""
    page.start("Looking words up")
    page.reach("Longest text to search")
    text = page.program.config.read_text(encoding="utf-8")
    page.program.config.write_text(text.replace("max-length = 24", "max-length = 31"), encoding="utf-8")
    page.shows("a change in the file shows up", "31 characters")
    page.click("Longest text to search")
    page.write("40")
    text = page.program.config.read_text(encoding="utf-8")
    page.program.config.write_text(text.replace("max-results = 20", "max-results = 7"), encoding="utf-8")
    page.shows("also behind a dialog", "7 words")
    page.shows("what is being typed stays", "40")
    page.hands.key("Return")
    page.saved("and is saved", "search.max-length", 40)
    report("the comments of the file stay", all(l in page.program.config.read_text(encoding="utf-8") for l in ["# ", "[search]"]) and text.count("#") > 100, text.count("#"))


@check
def keyboard(page):
    """No mouse at all."""
    page.start()
    page.click("Search study tools")
    page.hands.key("Down")
    page.hands.key("Down")
    report("arrows go down the list of pages", until(lambda: page.focus.startswith("Popup")), page.focus)
    page.hands.key("Return")
    page.shows("Enter opens a page", "Accent color")
    seen = []
    for _ in range(40):
        page.hands.key("Down")
        time.sleep(0.03)
        seen.append(page.focus.split("\n")[0])
    report("arrows reach the last row", "CSS file" in seen, seen)
    page.hands.key("Escape")
    page.shows("Escape leads back", "Looking words up")
    report("to the row one came from", until(lambda: page.focus.startswith("Popup")), page.focus)
    page.hands.key("Return")
    time.sleep(0.4)
    for _ in range(40):
        if page.focus.startswith("Theme"):
            break
        page.hands.key("Down")
        time.sleep(0.03)
    before = page.program.saved("popup", "theme")
    page.hands.key("Return")
    page.shows("Enter opens a list", "Done")
    report("with the focus on the chosen one", until(lambda: page.focus.lower().startswith(before)), page.focus)
    page.hands.key("Up" if before == "light" else "Down")
    page.hands.key("Return")
    report("an arrow and Enter choose", until(lambda: page.program.saved("popup", "theme") != before), before)
    report("the row has the focus again", until(lambda: page.focus.startswith("Theme")), page.focus)
    first, second = (page.program.saved("dictionaries", "order") or ["Made-up names", "Made-up verbs"])[:2]
    off = lambda: first in (page.program.saved("dictionaries", "disabled") or [])
    before = off()
    page.start("Dictionaries")
    report("an opened page has the focus on its first row", until(lambda: page.focus.startswith(first + "\n")), page.focus)
    page.hands.key("Tab")
    report("Tab goes to the switch in it", until(lambda: page.focus == first), page.focus)
    page.picture("switch")
    page.hands.key("space")
    report("Space presses it", until(lambda: off() != before))
    page.hands.key("space")
    report("and presses it again", until(lambda: off() == before))
    page.hands.key("Tab")
    report("the next stop is the next row", until(lambda: page.focus.startswith(second + "\n")), page.focus)

@check
def searching(page):
    page.start()
    page.click("Search study tools")
    page.write("kanji details")
    page.shows("the search finds a setting", "Kanji details")
    page.click("Kanji details", last=True)
    page.saved("which can be changed right there", "search.kanji", False)
    page.hands.key("Ctrl+a")
    page.click("Clear")
    page.shows("and an empty search shows the pages again", "Looking words up")


@check_standin
def mistakes(page):
    """The program refuses a change."""
    page.program.fail = {"search.pause": "The settings file cannot be written.", "popup.width": "This is too wide for the screen."}
    page.start("Looking words up")
    page.click("Pause while the popup is open")
    page.shows("the reason stands next to the setting", "The settings file cannot be written.")
    switch = next(n for n in page.tree() if n.get("on") and abs(n["y"] - page.reach("Pause while the popup is open")["y"]) < 40)
    report("which shows what is saved", switch["on"] == "On", switch)
    page.program.fail = {"popup.width": "This is too wide for the screen."}
    page.click("Pause while the popup is open")
    page.shows("the reason goes away when it works", "The settings file cannot be written.", gone=True)
    page.start("Popup")
    page.click("Width")
    page.write("900")
    page.hands.key("Return")
    page.shows("a dialog stays open with the reason", "This is too wide for the screen.")
    page.shows("and with what was typed", "900")
    page.program.fail = {}
    page.hands.key("Return")
    page.shows("and closes when it works", "Cancel", gone=True)
    page.shows("the new number is there", "900 px")


@check_standin
def single(page):
    """A setting that takes only one combination."""
    value = lambda: page.program.find("keys.command")["value"]
    page.start("Keys")
    page.click("Make a screenshot")
    page.click("F8", last=True)
    page.hands.key("Ctrl+j")
    page.shows("one combination takes the place of the other", "Ctrl + J")
    page.shows("another one is not offered", "Add keys", gone=True)
    page.click("Save")
    report("only the new one is saved", until(lambda: value() == ["Ctrl+J"]), value())
    page.click("Make a screenshot")
    page.click("Remove")
    page.shows("it can be without any", "Off. Choose this to set keys")
    page.click("Off. Choose this to set keys")
    page.hands.key("F9")
    page.shows("and get one again", "Choose it to press other keys")
    page.shows("still only one", "Add keys", gone=True)
    page.click("Save")
    report("which is saved", until(lambda: value() == ["F9"]), value())


@check_standin
def tidings(page):
    page.program.notices = [{"level": "error", "text": "Line 12 of the settings file cannot be read."}, {"level": "info", "text": "JMdict was added."}, {"text": "Without a level."}, {"level": 7}]
    page.program.jobs = [{"id": "a", "title": "Adding JMdict", "progress": 0.4}, {"id": "b", "title": "Downloading", "progress": None}]
    page.program.news()
    page.start()
    page.hands.click(4, 20)  # the list of pages stays where it was, and they are at its top
    page.shows("notices are on top", "Line 12 of the settings file cannot be read.")
    page.shows("jobs too, with how far they are", "40%")
    page.picture("tidings")
    page.program.jobs[0]["progress"] = 0.9
    page.program.news()
    page.shows("and they move on", "90%")
    page.click("Close")
    page.shows("good news can be closed", "JMdict was added.", gone=True)
    page.shows("what is wrong stays", "Line 12 of the settings file cannot be read.")
    page.program.notices, page.program.jobs = [], []
    page.program.news()
    page.shows("until they are done", "Downloading", gone=True)


@check_standin
def staying(page):
    """News arrive while somebody is in the middle of the page."""
    page.program.pages[1]["groups"][1]["items"] += [item("switch", f"more.{n}", f"One more, number {n}", False) for n in range(20)]
    page.program.news()
    page.start("Popup")
    page.click("One more, number 15")
    time.sleep(0.4)
    before = page.find("One more, number 15")["y"]
    for _ in range(3):
        page.program.news()
        time.sleep(0.3)
    report("the page stays where it was scrolled to", page.find("One more, number 15")["y"] == before, (before, page.find("One more, number 15")))
    report("and the focus stays", page.focus.startswith("One more, number 15"), page.focus)
    page.program.requests.clear()
    node = page.find("One more, number 15")
    page.hands.move(node["x"], node["y"])
    page.hands.click(times=5)
    report("five quick clicks are five changes", until(lambda: len(page.program.requests) == 5), page.program.requests)
    time.sleep(0.4)
    switch = next(n for n in page.tree() if n.get("on") and abs(n["y"] - node["y"]) < 30)
    report("and the last one counts", (switch["on"] == "On") == page.program.find("more.15")["value"], switch)


@check_standin
def waiting(page):
    page.start("Updates and files")
    page.program.requests.clear()
    page.program.slow = 1.5
    node = page.reach("Look now")
    page.hands.move(node["x"], node["y"])
    page.hands.click(times=3)
    time.sleep(0.6)
    report("an action that is under way does not start again", len(page.program.requests) == 1, page.program.requests)
    page.shows("its message shows up", "Done")
    page.program.slow = 0.2
    page.click("Bring settings from Memento")
    page.shows("a question comes first", "This replaces the settings here", exact=False)
    page.click("Cancel")
    page.click("Bring settings from Memento")
    page.click("Import", last=True)
    report("then it is done, once", until(lambda: page.program.requests[1:] == [{"do": "import"}]), page.program.requests)


@check_standin
def silence(page):
    page.start("Looking words up")
    page.program.close()
    page.shows("the page says that nobody answers", "The study tools do not answer")
    page.picture("silence")
    page.click("Kanji only")
    page.shows("a change that is lost says so", "Nuvigo does not answer", exact=False)
    page.program.start()
    page.click("Try again")
    page.shows("it comes back", "The study tools do not answer", gone=True)
    page.click("Kanji only")
    report("and works again", until(lambda: page.program.find("search.kanji-only")["value"] is True), page.program.find("search.kanji-only"))


@check_standin
def nonsense(page):
    """Nothing that arrives may close Nuvio."""
    twice = [{"id": "same", "title": "One"}, {"id": "same", "title": "Two", "items": None, "on": "nothing"}, {"title": 5}, None, {}]
    odd = [
        {}, None, 7, {"kind": "switch"}, item("switch", "odd.1", "Not a switch", "yes"), item("number", "odd.2", "No number", "many", min="a", max=None, step=0, slider=True),
        item("number", "odd.3", "Upside down", 5, min=10, max=1, step=-3, slider=True, decimals=99, scale=0), item("number", "odd.4", "Huge", 1e300, min=-1e300, max=1e300, step=1e-300, slider=True),
        item("choice", "odd.5", "Nothing to choose", "x", choices=None), item("choice", "odd.6", "Odd choices", 3, choices=[None, {}, {"value": 1}, {"value": 1}], fonts=True, free=True),
        item("color", "odd.7", "No colour", "blue"), item("key", "odd.8", "Keys", "Ctrl+"), item("key", "odd.8", "Keys again", [None, "", "A+B+C", "+"]), item("template", "odd.9", "Markers", None, markers="none"),
        item("text", "odd.10", "Long " * 60, "word " * 300, note="note " * 200), item("text", "odd.11", "", "", long="maybe"), item("lines", "odd.12", "Lines", "one"),
        item("action", "odd.13", "Without a request", ask="what", confirm=True), item("dance", "odd.14", "Unknown kind", {"a": 1}), item("info", "odd.15", "Line", "a\nb\nc" * 40, state="purple"),
        {**item("records", "odd.16", "Records"), "movable": True, "records": twice, "add": {}}, {**item("records", "odd.16", "Again"), "records": twice, "add": []}, {**item("records", "odd.17", "None"), "records": None},
    ]
    page.program.pages.insert(0, {"id": "odd", "title": "Odd", "note": 5, "icon": None, "groups": [{"items": odd}, {"id": "x", "title": None, "items": None}, None, {}, {"title": "Records", "items": [odd[-3]]}]})
    page.program.pages.insert(1, {"id": "odd", "title": "Odd again", "groups": "none"})
    page.program.pages += [None, {}, 5]
    page.program.news()
    page.start("Odd")
    page.shows("an odd page is drawn", "Not a switch")
    for title in ["Upside down", "Huge", "No number"]:
        page.click(title)
        page.shows(f"“{title}” opens", "Cancel")
        page.hands.key("Escape")
    for title in ["Nothing to choose", "Odd choices"]:
        page.click(title)
        page.shows(f"“{title}” opens", "Done")
        page.hands.key("Escape")
    for title in ["No colour", "Keys again", "Markers", "Lines"]:
        page.click(title)
        page.shows(f"“{title}” opens", "Save")
        page.click("Cancel")
    page.click("Without a request")
    page.hands.key("Escape")
    page.reach("Unknown kind")
    page.click("Two", last=True)
    page.shows("so does one of two records with the same name", "Place 1 of 4")
    page.start()
    page.program.pages = []
    page.program.news()
    page.shows("no pages at all", "Odd again", gone=True)
    report("the window is still there", page.process.poll() is None)


def main():
    options = argparse.ArgumentParser(usage=__doc__)
    options.add_argument("--nuvio", required=True, type=lambda path: Path(path).resolve())
    options.add_argument("--built", action="store_true")
    options.add_argument("--standin", action="store_true")
    options.add_argument("--only", nargs="+")
    chosen = options.parse_args()
    preview.tidy()
    if not chosen.built:
        preview.build(chosen.nuvio)
    program = StandIn() if chosen.standin else Program(chosen.nuvio, OUT / f"check-{os.getpid()}")
    page = None
    try:
        page = Page(chosen.nuvio, program)
        said = (OUT / "preview.txt").read_text(encoding="utf-8", errors="replace")
        for one, standin in CHECKS:
            if standin != chosen.standin or chosen.only and one.__name__ not in chosen.only:
                continue
            print(f"\n{one.__name__}")
            known = len(failed)
            try:
                one(page)
            except Exception as problem:  # the next check can still work
                report(one.__name__, False, repr(problem)[:600])
            page.log.flush()
            heard, said = said, (OUT / "preview.txt").read_text(encoding="utf-8", errors="replace")
            wrong = [line for line in said[len(heard):].split("\n") if "Exception" in line]
            if wrong:
                report("nothing goes wrong inside", False, wrong[0][:300])
            if len(failed) > known:
                page.picture(f"failed-{one.__name__}")
    finally:
        if page:
            page.close()
        program.close()
    print(f"\n{len(failed)} failed" if failed else "\nEverything works.")
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()
