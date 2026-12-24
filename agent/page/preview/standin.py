"""Stands in for nuvio-memento: describes made-up settings of every kind and keeps what is changed. Remembers all requests."""
import copy
import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def item(kind, id, title, value=None, note=None, **more):
    made = {"id": id, "kind": kind, "title": title, "note": note, **more}
    if value is not None:
        made |= {"value": value, "default": more.get("default", value)}
    return made


def choices(*pairs):
    return [{"value": p[0], "title": p[1], **({"note": p[2]} if len(p) > 2 else {})} for p in pairs]


def dictionary(name, note, on=True):
    return {
        "id": name, "title": name, "note": note, "on": f"dictionaries.{name}.enabled", "removable": True,
        "confirm": f"Remove {name}? Its file stays where it is.",
        "items": [
            item("switch", f"dictionaries.{name}.enabled", "Use this dictionary", on),
            item("text", f"dictionaries.{name}.alias", "Name in the popup", "", placeholder=name),
            item("number", f"dictionaries.{name}.collapse", "Fold after", 6, "Longer entries are folded.", min=0, max=50, step=1, unit="lines"),
        ],
    }


def source(number, name, kind):
    return {
        "id": str(number), "title": name, "note": kind, "removable": True, "items": [
            item("text", f"audio.{number}.name", "Name", name),
            item("choice", f"audio.{number}.type", "Kind", "json", choices=choices(("json", "Yomitan server"), ("url", "Address of a file"))),
            item("text", f"audio.{number}.url", "Address", "http://localhost:5050/?term={term}&reading={reading}", code=True),
        ],
    }


PAGES = [
    ("lookup", "Looking words up", "How a word is picked, and what is searched", "search", [
        ("pointer", "Pointer", None, [
            item("choice", "search.method", "Look up with", "hover", choices=choices(("hover", "The pointer on a word"), ("modifier", "The pointer and a key", "Only while the key is held"), ("click", "A click"))),
            item("choice", "search.modifier", "Key to hold", "shift", "Only for looking up with a key.", enabled=False, choices=choices(("shift", "Shift"), ("ctrl", "Ctrl"), ("alt", "Alt"))),
            item("number", "search.delay", "Delay", 150, "How long the pointer rests on a word before it is looked up.", min=0, max=2000, step=10, unit="ms", slider=True),
            item("switch", "search.pause", "Pause while the popup is open", True, "The video goes on when the popup closes."),
        ]),
        ("matching", "Matching", "What counts as the same word.", [
            item("number", "search.length", "Longest word", 16, min=1, max=40, step=1, unit="characters"),
            item("switch", "search.kanji-only", "Kanji only", False),
            item("lines", "search.ignore", "Characters to skip", ["・", "~"], "These are left out before a word is looked up.", placeholder="・"),
        ]),
    ]),
    ("popup", "Popup", "Its size, colours and text", "popup", [
        ("look", "Look", None, [
            item("choice", "popup.theme", "Theme", "dark", choices=choices(("dark", "Dark"), ("light", "Light"), ("nuvio", "Like Nuvio"))),
            item("color", "popup.accent", "Accent colour", "#8AB4F8"),
            item("choice", "popup.font", "Font", "Noto Sans CJK JP", free=True, fonts=True, choices=choices(
                ("", "Automatic"), ("Noto Sans CJK JP", "Noto Sans CJK JP"), ("Noto Serif CJK JP", "Noto Serif CJK JP"), ("Noto Sans", "Noto Sans"), ("DejaVu Sans Mono", "DejaVu Sans Mono"), *((f"Font {n}", f"Font {n}") for n in range(1, 30)))),
            item("number", "popup.glossary-size", "Size of the definitions", 15, min=8, max=40, step=1, unit="px", slider=True),
        ]),
        ("size", "Size", None, [
            item("number", "popup.width", "Width", 480, min=240, max=1200, step=10, unit="px", slider=True),
            item("number", "popup.height", "Height", 0.4, "A part of the height of the video.", min=0.1, max=0.9, step=0.05, scale=100, unit="%", slider=True),
            item("text", "custom-css", "Own CSS", ".entry {\n  padding: 8px;\n}", "Added to the popup's own.", long=True, code=True),
        ]),
    ]),
    ("primary", "First subtitle", "The language you are learning", "subtitles", [
        ("text", "Text", None, [
            item("color", "subtitle.primary.color", "Text colour", "#FFFFFF"),
            item("color", "subtitle.primary.background", "Background", "#00000080", "Behind every line.", alpha=True),
            item("number", "subtitle.primary.size", "Size", 0.055, "A part of the height of the video.", min=0.01, max=0.2, step=0.005, scale=100, decimals=1, unit="%", slider=True),
            item("switch", "subtitle.primary.bold", "Bold", False),
        ]),
    ]),
    ("dictionaries", "Dictionaries", "Yomitan dictionaries and their order", "book", [
        ("list", "Dictionaries", "The first one is shown first.", [
            {**item("records", "dictionaries", ""), "movable": True, "records": [
                dictionary("JMdict", "312,000 words"), dictionary("KANJIDIC", "13,108 kanji"), dictionary("Made-up names", "20 names", on=False), dictionary("Made-up frequency", "9 frequencies"),
            ], "add": item("action", "dictionaries.add", "Add dictionaries", note="Files of the kind that Yomitan reads, .zip", request={"do": "add", "id": "dictionaries"})},
        ]),
        ("more", "Folder", None, [item("info", "dictionaries.folder", "Kept in", "/home/somebody/.local/share/nuvio-memento/dictionaries"), item("action", "dictionaries.open", "Folder of the dictionaries", button="Open", request={"do": "open", "what": "dictionaries"})]),
    ]),
    ("anki", "Cards", "Anki, and what goes on a card", "cards", [
        ("connection", "Connection", None, [
            item("info", "anki.state", "Anki", "Connected", state="ok"),
            item("text", "anki.address", "Address", "http://127.0.0.1:8765", "Where AnkiConnect listens.", placeholder="http://127.0.0.1:8765"),
            item("text", "anki.key", "Key", "secret words", "Only if AnkiConnect asks for one.", secret=True),
        ]),
        ("word", "Word cards", "Every field of the note and what goes in it.", [
            item("choice", "anki.deck", "Deck", "Mining", choices=choices(("Mining", "Mining"), ("Kanji", "Kanji"))),
            item("template", "anki.fields.Word", "Word", "{expression}", markers="word"),
            item("template", "anki.fields.Sentence", "Sentence", "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", markers="word"),
            item("template", "anki.fields.Picture", "Picture", "", markers="word", warning="This field is new in Anki. Fill it in, or leave it empty."),
            item("lines", "anki.tags", "Tags", ["nuvio", "mining"], placeholder="nuvio"),
        ]),
    ]),
    ("audio", "Word audio", "Where recordings of words come from", "speaker", [
        ("sound", "Sound", None, [item("number", "audio.volume", "Volume", 100, min=0, max=100, step=1, unit="%", slider=True)]),
        ("sources", "Sources", "The first one that has the word is used.", [
            {**item("records", "audio.sources", ""), "movable": True, "records": [source(0, "Local audio", "Yomitan server"), source(1, "Another one", "Address of a file")],
             "add": item("action", "audio.sources.add", "Add a source", request={"do": "add", "id": "audio.sources"})},
        ]),
    ]),
    ("keys", "Keys", "Shortcuts during a video", "keyboard", [
        ("words", "Words and cards", None, [
            item("key", "keys.add-card", "Make a card", ["Ctrl+D"]),
            item("key", "keys.next-word", "Next word", ["Ctrl+Down", "Alt+N"]),
            item("key", "keys.search", "Search for a word", []),
            item("key", "keys.command", "Make a screenshot", ["F8"], single=True),
        ]),
    ]),
    ("updates", "Updates and files", "Versions, the config file, and Memento's data", "update", [
        ("versions", "Versions", None, [
            item("info", "versions.nuvio", "Nuvio", "0.1.45-beta"),
            item("info", "versions.study", "Study tools", "0.2.0", note="Up to date", state="ok"),
            item("action", "updates.check", "Look for updates", note="Nuvio and the study tools are updated from GitHub.", button="Look now", request={"do": "check-updates"}),
        ]),
        ("files", "Files", None, [
            item("action", "file.open", "Settings file", note="Everything here is saved in it.", button="Open", request={"do": "open", "what": "config"}),
            item("action", "memento.import", "Bring settings from Memento", note="Dictionaries, cards and looks.", button="Import", confirm="This replaces the settings here with those of Memento. The old file is kept next to the new one.", request={"do": "import"}),
            item("action", "profile.add", "New profile", button="Add", ask={"title": "Name of the profile", "value": "", "placeholder": "Reading"}, request={"do": "add-profile"}),
        ]),
    ]),
]
WORD = choices(
    ("{expression}", "The word"), ("{reading}", "Its reading"), ("{furigana}", "The word with furigana"), ("{sentence}", "The whole line"), ("{cloze-prefix}", "The line before the word"),
    ("{cloze-body}", "The word in the line"), ("{cloze-suffix}", "The line after the word"), ("{glossary}", "All definitions"), ("{audio-media}", "Sound of the line"), ("{screenshot}", "Picture"),
)


class Quiet(ThreadingHTTPServer):
    daemon_threads = True

    def handle_error(self, *_):
        """The window closes in the middle of a long poll."""


class StandIn:
    def __init__(self):
        self.requests, self.jobs, self.notices, self.revision = [], [], [], 1
        # Answers that are errors, by the id they are about, and how long actions take.
        self.fail, self.slow = {}, 0.5
        self.changed = threading.Condition()
        self.pages = [{"id": p[0], "title": p[1], "note": p[2], "icon": p[3], "groups": [{"id": g[0], "title": g[1], "note": g[2], "items": copy.deepcopy(g[3])} for g in p[4]]} for p in PAGES]
        answer = self.answer

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self):
                body = json.dumps(answer(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))).encode()
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        self.handler, self.port = Handler, 0
        self.start()
        self.url = f"http://127.0.0.1:{self.port}/secret"

    def start(self):
        self.server = Quiet(("127.0.0.1", self.port), self.handler)
        self.port = self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def close(self):
        """Nobody answers any more. `start` brings it back."""
        self.server.shutdown()
        self.server.server_close()
        self.news()

    def settings(self):
        return {"revision": self.revision, "version": "0.2.0", "pages": self.pages, "markers": {"word": WORD, "kanji": WORD[:3]}, "jobs": self.jobs, "notices": self.notices}

    def items(self, within=None):
        for one in within if within is not None else [i for p in self.pages for g in p["groups"] for i in g["items"]]:
            yield one
            yield from self.items([i for r in one.get("records", []) for i in r["items"]])

    def find(self, id):
        return next(i for i in self.items() if i["id"] == id)

    def news(self):
        """Something changed: whoever waits hears it."""
        with self.changed:
            self.revision += 1
            self.changed.notify_all()

    def answer(self, request):
        if request["do"] == "get":
            with self.changed:
                self.changed.wait_for(lambda: self.revision > request.get("after", 0), 20)
            return {"settings": self.settings()} if self.revision > request.get("after", 0) else {}
        self.requests.append(request)
        if wrong := self.fail.get(request.get("id")):
            return {"error": wrong}
        what, id = request["do"], request.get("id")
        if what in ("set", "reset"):
            one = self.find(id)
            one["value"] = request["value"] if what == "set" else one["default"]
            one["changed"] = one["value"] != one["default"]
        elif what in ("remove", "move", "add"):
            records = self.find(id)["records"]
            if what == "add":
                records.append(source(len(records), "New source", "Address of a file") if id == "audio.sources" else dictionary(f"Added {len(records)}", "1 word"))
            else:
                record = next(r for r in records if r["id"] == request["record"])
                records.remove(record)
                if what == "move":
                    records.insert(request["to"], record)
        else:
            time.sleep(self.slow)
            return {"settings": self.settings(), "message": "Done"}
        self.news()
        return {"settings": self.settings()}
