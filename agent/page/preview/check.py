#!/usr/bin/env python3
"""Uses the settings page with a real mouse and keyboard on a hidden display, and looks at what is saved.

    python3 agent/page/preview/check.py --nuvio DIR                     with this build of nuvio-memento and its config file
    python3 agent/page/preview/check.py --nuvio DIR --only keys colours
    python3 agent/page/preview/check.py --nuvio DIR --built             does not compile the page again

DIR is an unpacked Nuvio. Fails with an exit code."""
import argparse
import os
import sys
import time

import preview
from preview import OUT, Preview
from program import Program

CHECKS, failed = [], []


def check(function):
    CHECKS.append(function)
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
    page.click("Go on afterwards")
    report("a dimmed switch cannot be used", not until(lambda: page.program.saved("search", "resume-after-hover") is not True, 0.8))
    page.click("Pause at the subtitle")
    time.sleep(0.8)
    page.click("Go on afterwards")
    page.saved("it wakes up with what it needs", "search.resume-after-hover", False)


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
    page.click("Languages")
    page.clear()
    page.write("es")
    page.hands.key("Return")
    page.write("en")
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
    page.click("{expression}", last=True)
    page.write("</b>")
    page.shows("a marker is put where the cursor is", "<b>{expression}</b>")
    page.click("Save")
    page.saved("a field of a card", "anki.profiles.default.term.fields.Front", "<b>{expression}</b>")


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


def main():
    options = argparse.ArgumentParser(usage=__doc__)
    options.add_argument("--nuvio", required=True)
    options.add_argument("--built", action="store_true")
    options.add_argument("--only", nargs="+")
    chosen = options.parse_args()
    preview.tidy()
    if not chosen.built:
        preview.build(chosen.nuvio)
    program = Program(chosen.nuvio, OUT / f"check-{os.getpid()}")
    page = None
    try:
        page = Page(chosen.nuvio, program)
        for one in CHECKS:
            if chosen.only and one.__name__ not in chosen.only:
                continue
            print(f"\n{one.__name__}")
            known = len(failed)
            try:
                one(page)
            except Exception as problem:  # the next check can still work
                report(one.__name__, False, repr(problem)[:600])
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
