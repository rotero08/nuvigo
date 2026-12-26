"""Servers that stand in for Anki and for a word audio site, and the line into the player page."""
import base64
import json
import queue
import re
import socketserver
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

import files

FIELDS = {
    "Mining": ["Word", "Reading", "Sentence", "Audio", "SentenceAudio", "Picture", "Video", "Selection", "Glossary", "Frequency", "Pitch", "Translation"],
    "Kanji": ["Front", "Back"],
}


class Server(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, data, kind="application/json"):
        data = data if isinstance(data, bytes) else json.dumps(data).encode()
        part = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or "")
        first, last = (int(part[1]), min(int(part[2] or len(data)), len(data) - 1)) if part else (0, len(data) - 1)
        self.send_response(206 if part else 200)
        if part:
            self.send_header("Content-Range", f"bytes {first}-{last}/{len(data)}")
        data = data[first:last + 1]
        for name, value in {"Content-Type": kind, "Content-Length": len(data), "Accept-Ranges": "bytes", "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "*"}.items():
            self.send_header(name, str(value))
        self.end_headers()
        self.wfile.write(data)

    def body(self):
        return self.rfile.read(int(self.headers["Content-Length"])).decode()

    def do_OPTIONS(self):
        self.answer(b"")


class Local(ThreadingHTTPServer):
    def server_bind(self):
        # The usual one asks the network for a name, and macOS asks the user whether it may.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address


def serve(handler):
    server = Local(("127.0.0.1", 0), handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server.server_port


class Anki:
    """Speaks like AnkiConnect and keeps what it gets."""

    def __init__(self):
        self.notes, self.media, self.browsed = [], {}, []
        outer = self

        class Handler(Server):
            def do_POST(self):
                request = json.loads(self.body())
                try:
                    self.answer({"result": outer.do(request["action"], request.get("params") or {}), "error": None})
                except Exception as error:
                    self.answer({"result": None, "error": str(error)})

        self.port = serve(Handler)

    def problem(self, note):
        name = FIELDS[note["modelName"]][0]
        word = note["fields"].get(name, "")
        if not word:
            return "cannot create note because it is empty"
        known = any(n["modelName"] == note["modelName"] and n["fields"].get(name) == word for n in self.notes)
        if known and not note.get("options", {}).get("allowDuplicate"):
            return "cannot create note because it is a duplicate"
        return None

    def do(self, action, params):
        if action == "version":
            return 6
        if action == "deckNames":
            return ["Default", "Mining"]
        if action == "getTags":
            return ["shows", "shows::Test_video"]
        if action == "modelNames":
            return list(FIELDS)
        if action == "modelFieldNames":
            return FIELDS[params["modelName"]]
        if action == "canAddNotes":
            return [self.problem(note) is None for note in params["notes"]]
        if action == "storeMediaFile":
            self.media[params["filename"]] = base64.b64decode(params["data"])
            return params["filename"]
        if action == "addNote":
            if problem := self.problem(params["note"]):
                raise ValueError(problem)
            self.notes.append(params["note"])
            return 1000 + len(self.notes)
        if action == "guiBrowse":
            self.browsed.append(params["query"])
            return []
        raise ValueError(f"unsupported action {action}")


class Trackers:
    """NihongoTracker, AniList and the two services that know which episode is which. It keeps what it gets."""

    KEY, TOKEN = "test-key", "test-token"
    NAMES = "tester", "lister"

    def __init__(self):
        # The logs by the name that each came with, and the user's list on AniList.
        self.logs, self.list, self.down, self.sent = {}, {}, False, []
        outer = self

        class Handler(Server):
            def say(self, status, data):
                text = json.dumps(data).encode()
                self.send_response(status)
                for name, value in {"Content-Type": "application/json", "Content-Length": len(text), "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "*"}.items():
                    self.send_header(name, str(value))
                self.end_headers()
                self.wfile.write(text)

            def do_GET(self):
                path, asked = urlparse(self.path).path, parse_qs(urlparse(self.path).query)
                if path == "/nihongotracker/users/me":
                    good = self.headers["X-API-Key"] == outer.KEY
                    return self.say(200 if good else 401, {"username": outer.NAMES[0]} if good else {"message": "no"})
                if path.startswith("/nihongotracker/media/movie/m129"):
                    return self.say(200, {"contentId": "m129", "title": {"contentTitleNative": "映画", "contentTitleEnglish": "Film"}, "runtime": 125})
                if path == "/arm/imdb":
                    # A series of two seasons, and nothing else is anime.
                    return self.say(200, [{"anilist": n, "media": "TV", "thetvdb-season": n - 100} for n in (101, 102)] if asked["id"] == ["tt0000001"] else [])
                if path == "/arm/themoviedb":
                    return self.say(200, [])
                if path == "/anizip/mappings":
                    number = int(asked["anilist_id"][0])
                    return self.say(200, {"episodes": {str(n): {"seasonNumber": number - 100, "episodeNumber": n} for n in range(1, 13)}})
                self.say(404, {})

            def do_POST(self):
                request = json.loads(self.body())
                if self.path == "/nihongotracker/logs":
                    name = self.headers["Idempotency-Key"]
                    outer.sent.append(name)
                    if self.headers["X-API-Key"] != outer.KEY:
                        return self.say(401, {"message": "no"})
                    if outer.down:
                        return self.say(503, {})
                    return self.say(201, outer.logs.setdefault(name, request))
                query, about = request["query"], request["variables"]
                if ("mediaListEntry" in query or "mutation" in query or "Viewer" in query) and self.headers["Authorization"] != f"Bearer {outer.TOKEN}":
                    return self.say(400, {"errors": [{"message": "Invalid token"}], "data": None})
                if "Viewer" in query:
                    return self.say(200, {"data": {"Viewer": {"name": outer.NAMES[1]}}})
                if query.startswith("mutation"):
                    outer.list.setdefault(about["mediaId"], {"progress": 0, "repeat": 0}).update({k: v for k, v in about.items() if k != "mediaId"})
                    return self.say(200, {"data": {"SaveMediaListEntry": {"progress": about["progress"]}}})
                number = about["id"]
                entry = {
                    "id": number, "episodes": 12, "duration": 24, "format": "TV", "status": "FINISHED", "title": {"native": f"作品{number - 100}", "romaji": f"Series {number - 100}", "english": None},
                    "coverImage": {"large": "http://127.0.0.1/cover.jpg"}, "relations": {"edges": []}, "mediaListEntry": outer.list.get(number),
                }
                self.say(200, {"data": {"Media": entry}})

        self.port = serve(Handler)


class Site:
    """The video, two recordings of every word, a subtitle file like the ones addons offer, and GitHub's lists of versions."""

    def __init__(self):
        self.asked, self.releases = [], []
        # A new version of nuvigo: the file, and the list with it. And what the checks on GitHub said.
        self.newer, self.own, self.checked = None, [], {}
        outer = self

        class Handler(Server):
            def do_GET(self):
                outer.asked.append(self.path)
                path = urlparse(self.path).path
                if path == "/list":
                    names = {"Voice A": "a.mp3", "Voice B": "b.mp3"}
                    # Every word has its own address, because a recording is only loaded once.
                    sources = [{"name": name, "url": f"http://127.0.0.1:{outer.port}/{file}?{urlparse(self.path).query}"} for name, file in names.items()]
                    self.answer({"type": "audioSourceList", "audioSources": sources})
                elif path == "/silent":
                    time.sleep(10)
                elif path == "/test.mkv":
                    self.answer(files.VIDEO.read_bytes(), "video/x-matroska")
                elif path == "/newer":
                    self.answer(outer.newer.read_bytes(), "application/octet-stream")
                elif path == "/checked":
                    self.answer(outer.checked)
                elif path.endswith("/nuvigo/releases"):
                    self.answer(outer.own)
                elif path.endswith("/releases"):
                    self.answer(outer.releases)
                elif path == "/third.srt":
                    self.answer(files.srt(files.THIRD).encode(), "text/plain")
                else:
                    self.answer((files.HERE / "word.mp3").read_bytes(), "audio/mpeg")

        self.port = serve(Handler)


class Page:
    """Runs code in the player page: harness.js asks for it here. POST /run is for people."""

    def __init__(self):
        self.jobs, self.results, self.changed, self.count = queue.Queue(), {}, threading.Condition(), 0
        outer = self

        class Handler(Server):
            def do_GET(self):
                while True:
                    try:
                        job = outer.jobs.get(timeout=0.5)
                    except queue.Empty:
                        continue
                    try:
                        return self.answer(job)
                    except OSError:
                        return outer.jobs.put(job)

            def do_POST(self):
                body = self.body()
                if self.path == "/run":
                    return self.answer(outer.run(body, 20).encode(), "text/plain")
                number, result = json.loads(body)
                with outer.changed:
                    outer.results[number] = result
                    outer.changed.notify_all()
                return self.answer(b"")

        self.port = serve(Handler)

    def run(self, code, seconds):
        with self.changed:
            self.count += 1
            number = self.count
        end = time.monotonic() + seconds
        while True:
            self.jobs.put([number, code])
            with self.changed:
                # Asked again now and then: a connection that ends at the wrong moment takes the question with it.
                if self.changed.wait_for(lambda: number in self.results, timeout=min(3, end - time.monotonic())):
                    return self.results.pop(number)
            if time.monotonic() >= end:
                raise TimeoutError(f"no answer from the page to: {code}")

    def js(self, code, seconds=10):
        """The value of an expression, as Python has it."""
        answer = json.loads(self.run(code, seconds))
        if "error" in answer:
            raise RuntimeError(f"{code}: {answer['error']}")
        return answer.get("value")
