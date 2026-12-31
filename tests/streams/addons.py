"""A server that stands in for two stream addons. They know one series and one film, and every stream is the test video."""
import json
import re
import struct
import threading
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import files

SERIES, FILM, OTHER = "Checked Series", "Checked Film", "Second Series"
EPISODES = 4


def picture(width=200, height=300):
    """A plain poster, as a PNG file."""
    part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + bytes((40, 60 + row // 3, 120)) * width for row in range(height))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b"")


def stream(site, addon, video, quality, group):
    """What an addon says about one file. Not every addon has groups, which is how Nuvio knows streams of the same kind."""
    hints = {"filename": f"{re.sub('[^a-z0-9]+', '.', video)}.{quality}.mkv"} | ({"bingeGroup": f"{addon}-{quality}"} if group else {})
    return {"name": f"{addon} {quality}", "title": f"{video} {quality}\n1.2 GB", "url": f"{site}/play/{addon}/{video}/{quality}.mkv", "behaviorHints": hints}


class Addons:
    def __init__(self):
        self.asked = []
        # Seconds until each kind of answer.
        self.slow = {"stream": 0.0, "meta": 0.0, "play": 0.0}
        outer = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def answer(self, body, kind="application/json", status=200, more=()):
                body = body if isinstance(body, bytes) else json.dumps(body).encode()
                self.send_response(status)
                for name, value in (("Content-Type", kind), ("Content-Length", str(len(body))), ("Access-Control-Allow-Origin", "*"), *more):
                    self.send_header(name, value)
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(body)

            def do_HEAD(self):
                self.do_GET()

            def do_GET(self):
                path = self.path.split("?")[0].replace("%3A", ":")
                outer.asked.append((time.monotonic(), path))
                parts = path.strip("/").split("/")
                kind = parts[1] if len(parts) > 1 and parts[0] in ("Alpha", "Beta") else parts[0]
                time.sleep(outer.slow.get(kind, 0))
                try:
                    if kind == "play":
                        self.video()
                    elif path.endswith(".png"):
                        self.answer(picture(), "image/png")
                    else:
                        self.answer(outer.tell(parts[0], kind, parts[1:]))
                except (BrokenPipeError, ConnectionResetError):
                    pass

            def video(self):
                """Players ask for parts of a file."""
                data = files.VIDEO.read_bytes()
                wanted = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
                if not wanted:
                    return self.answer(data, "video/x-matroska", more=[("Accept-Ranges", "bytes")])
                start, end = int(wanted[1]), int(wanted[2] or len(data) - 1)
                self.answer(data[start:end + 1], "video/x-matroska", 206, [("Content-Range", f"bytes {start}-{end}/{len(data)}"), ("Accept-Ranges", "bytes")])

        class Server(ThreadingHTTPServer):
            def handle_error(self, *_):
                """A player closes its connection whenever it has enough."""

        self.server = Server(("127.0.0.1", 0), Handler)
        self.server.daemon_threads = True
        self.site = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def tell(self, addon, kind, parts):
        site = self.site
        title = lambda number, kind, name: {"id": f"ck{number}", "type": kind, "name": name, "poster": f"{site}/{number}.png", "description": f"About {name}"}
        all_series, film = [title(1, "series", SERIES), title(3, "series", OTHER)], title(2, "movie", FILM)
        if parts == ["manifest.json"]:
            alpha = {"resources": ["catalog", "meta", "stream"], "catalogs": [{"type": t, "id": "top", "name": "Checked"} for t in ("series", "movie")]}
            return {"id": f"org.check.{addon.lower()}", "name": addon, "version": "1.0.0", "description": addon, "types": ["movie", "series"], "idPrefixes": ["ck"]} | (
                alpha if addon == "Alpha" else {"resources": ["stream"], "catalogs": []})
        if kind == "catalog":
            return {"metas": all_series if parts[1] == "series" else [film]}
        if kind == "meta":
            found = next(m for m in [*all_series, film] if m["id"] == parts[2].removesuffix(".json"))
            episode = lambda n: {"id": f"{found['id']}:1:{n}", "title": f"Part {n}", "season": 1, "episode": n, "released": f"2020-01-0{n}T00:00:00.000Z", "overview": f"What happens in part {n}"}
            return {"meta": found | {"language": "en" if found["name"] == OTHER else "ja"} | ({"videos": [episode(n) for n in range(1, EPISODES + 1)]} if found["type"] == "series" else {})}
        if kind == "stream":
            video = parts[2].removesuffix(".json")
            return {"streams": [stream(site, addon, video, quality, addon == "Alpha") for quality in ("1080p", "720p")]}
        return {}

    def since(self, start, kind):
        """When something was asked for, in seconds after a moment."""
        return [(round(when - start, 3), path) for when, path in self.asked if when >= start and kind in path.split("/")]
