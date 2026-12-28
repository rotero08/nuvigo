"""Runs the real Nuvigo behind the preview, with a home, an Anki, dictionaries and versions of its own.

A small script stands where Nuvio's program is. It writes down where Nuvigo listens, and waits."""
import json
import os
import shutil
import subprocess
import time
import tomllib
import urllib.request
from pathlib import Path

import driver
import files
import standins

ROOT = Path(__file__).resolve().parents[2]
PROGRAM = ROOT / "target/debug/nuvigo"
OWN = {
    "enabled = false\nurl = \"http://127.0.0.1:8765\"": "enabled = true\nurl = \"http://127.0.0.1:{anki}\"",
    'deck = "Default"\nmodel = "Basic"\n\n[anki.profiles.default.term.fields]': 'deck = "Mining"\nmodel = "Mining"\n\n[anki.profiles.default.term.fields]',
    'nuvio = "auto" ': 'nuvio = "off" ', 'self = "auto" ': 'self = "off" ', 'path = ""': "path = '{nuvio}'",
}


class Program:
    def __init__(self, nuvio, home):
        """`home` is emptied. `nuvio` is an unpacked Nuvio, which is only looked at."""
        shutil.rmtree(home, ignore_errors=True)
        self.home, place = home, home / "nuvio"
        for folder in ("config", "home", "bin", "nuvio/bin"):
            (home / folder).mkdir(parents=True)
        (place / "lib").symlink_to(next(Path(nuvio).rglob("lib/app")).parent)
        self.script(place / "bin/Nuvio", f'echo "$STUDY_TOOLS_URL" > "{home}/url.part"; mv "{home}/url.part" "{home}/url"; exec sleep 3600')
        # What would be opened on the desktop is only written down.
        self.script(home / "bin/xdg-open", f'echo "$1" >> "{home}/opened"')
        self.anki, self.site = standins.Anki(), standins.Site()
        text = (ROOT / "assets/default-config.toml").read_text(encoding="utf-8").replace('language = "none"', 'language = "ja"')
        for old, new in OWN.items():
            assert text.count(old) == 1, f"the default file has another {old!r}"
            text = text.replace(old, new.replace("{anki}", str(self.anki.port)).replace("{nuvio}", str(place)))
        self.config = home / "config/config.toml"
        self.config.write_text(text, encoding="utf-8")
        self.environment = {
            **os.environ, "PATH": f"{home}/bin:{os.environ['PATH']}", "HOME": str(home / "home"), "STUDY_TOOLS_HOME": str(home), "STUDY_TOOLS_ALONE": "1",
            "STUDY_TOOLS_GITHUB": f"http://127.0.0.1:{self.site.port}", "DBUS_SESSION_BUS_ADDRESS": "disabled:",
            "STUDY_TOOLS_TRACKERS": f"http://127.0.0.1:{standins.Trackers().port}",
        }
        for name in ("DISPLAY", "WAYLAND_DISPLAY", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            self.environment.pop(name, None)
        for number, title in enumerate(("Made-up words", "Made-up names", "Made-up verbs")):
            files.dictionary(home / f"{title}.zip", title, files.WORDS[number * 4:number * 4 + 4])
            self.run("dict", "add", home / f"{title}.zip")
        self.log = open(home / "program.txt", "wb")
        self.process = subprocess.Popen([PROGRAM, "run"], env=self.environment, stdout=self.log, stderr=self.log, start_new_session=True, cwd=home)
        until = time.time() + 20
        while not (home / "url").exists():
            if self.process.poll() is not None or time.time() > until:
                self.close()
                raise SystemExit(f"nuvigo did not start, see {home}/program.txt")
            time.sleep(0.05)
        self.url = (home / "url").read_text().strip()

    @staticmethod
    def script(file, text):
        file.write_text(f"#!/bin/sh\n{text}\n")
        file.chmod(0o755)

    def run(self, *arguments):
        done = subprocess.run([PROGRAM, *map(str, arguments)], env=self.environment, capture_output=True, text=True, timeout=60)
        assert done.returncode == 0, done.stderr
        return done.stdout

    def ask(self, **request):
        line = urllib.request.Request(f"{self.url}/agent/settings", json.dumps(request).encode(), {"Content-Type": "application/json"})
        with urllib.request.urlopen(line, timeout=30) as answer:
            return json.load(answer)

    @property
    def pages(self):
        return self.ask(do="get")["settings"]["pages"]

    def saved(self, *place):
        """A value in the config file."""
        value = tomllib.loads(self.config.read_text(encoding="utf-8"))
        for name in place:
            value = value[name] if isinstance(value, list) or name in value else None
            if value is None:
                break
        return value

    def close(self):
        driver.end(self.process)
        self.log.close()
