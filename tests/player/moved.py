#!/usr/bin/env python3
"""Installs version 0.2.1, which was called nuvio-memento, and lets this build take its place the way an update does.

    python3 tests/player/moved.py            in a home of its own. On Windows that is only possible on a computer that nobody uses
"""
import os
import platform
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target" / "moved-check"
WINDOWS, LINUX = os.name == "nt", sys.platform.startswith("linux")
EXE = ".exe" if WINDOWS else ""
SYSTEM = "windows-x86_64.exe" if WINDOWS else "linux-x86_64" if LINUX else f"macos-{platform.machine()}"
RELEASE = f"https://github.com/rotero08/nuvio-memento/releases/download/v0.2.1/nuvio-memento-{SYSTEM}"
failed = []


def check(what, value, seen=""):
    failed.extend([] if value else [what])
    print(f"{'pass' if value else 'FAIL'}  {what}{'' if value else f'  (saw: {seen})'}", flush=True)


def main():
    if WINDOWS and "CI" not in os.environ:
        sys.exit("Windows does not let a program have another home folder.")
    kept = OUT / "nuvio-memento-0.2.1"
    if not kept.exists():
        OUT.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(RELEASE, timeout=60) as answer:
            kept.write_bytes(answer.read())
    home = OUT / "home"
    shutil.rmtree(home, ignore_errors=True)
    old_file = home / f"downloaded{EXE}"
    home.mkdir()
    shutil.copy(kept, old_file)
    old_file.chmod(0o755)
    environment = {name: value for name, value in os.environ.items() if not name.startswith(("XDG_", "STUDY_TOOLS_", "NUVIO_"))}
    if not WINDOWS:
        environment["HOME"] = str(home)
    if LINUX:
        # Nothing of this reaches the desktop, and one menu entry of Nuvio is there.
        environment |= {"DBUS_SESSION_BUS_ADDRESS": "disabled:", "XDG_RUNTIME_DIR": str(home / "run"), "XDG_DATA_DIRS": str(home / "system")}
        entry = home / "system" / "applications" / "nuvio-desktop.desktop"
        for folder in (entry.parent, home / "run"):
            folder.mkdir(parents=True)
        entry.write_text("[Desktop Entry]\nType=Application\nName=Nuvio\nExec=/opt/nuvio/bin/Nuvio %u\nMimeType=x-scheme-handler/nuvio;\n")
    if WINDOWS:
        config, data = Path(os.environ["APPDATA"]), Path(os.environ["LOCALAPPDATA"])
        menu = config / "Microsoft" / "Windows" / "Start Menu" / "Programs"
        old, new = (data / "Programs" / name / f"{name}.exe" for name in ("nuvio-memento", "nuvigo"))
        entries = menu / "Nuvio Memento.lnk", menu / "Nuvigo.lnk"
    elif LINUX:
        config, data = home / ".config", home / ".local" / "share"
        old, new = (home / ".local" / "bin" / name for name in ("nuvio-memento", "nuvigo"))
        entries = data / "applications" / "nuvio-desktop.desktop", data / "applications" / "nuvigo.desktop"
    else:
        config = data = home / "Library" / "Application Support"
        old, new = (home / "Applications" / f"{app}.app" / "Contents" / "MacOS" / name for app, name in (("Nuvio Memento", "nuvio-memento"), ("Nuvigo", "nuvigo")))
        entries = old.parents[1] / "Info.plist", new.parents[1] / "Info.plist"

    def run(program, *arguments):
        done = subprocess.run([program, *arguments], env=environment, stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", timeout=60, check=False)
        return (done.stdout + done.stderr).strip()

    # Something that looks like Nuvio, so that none is downloaded.
    nuvio = home / "nuvio" / ("Nuvio.exe" if WINDOWS else "bin/Nuvio")
    nuvio.parent.mkdir(parents=True)
    nuvio.write_text(f'#!/bin/sh\necho "$@" > "{home}/started"\n')
    nuvio.chmod(0o755)
    settings = config / "nuvio-memento" / "config.toml"
    settings.parent.mkdir(parents=True, exist_ok=True)
    settings.write_text(f"# nuvio-memento settings\n[nuvio]\npath = '{home / 'nuvio'}'\n", encoding="utf-8")
    said = run(old_file, "install")
    check("the old one is installed", old.exists() and entries[0].exists() and "0.2.1" in run(old, "--version"), said)
    word = data / "nuvio-memento" / "dictionaries" / "one"
    word.mkdir(parents=True, exist_ok=True)

    shutil.copy(ROOT / "target" / "debug" / f"nuvigo{EXE}", old)
    said = run(old, "config", "path")
    check("the new one goes on with what the old one was asked", said == str(config / "nuvigo" / "config.toml"), said)
    check("it has moved to its own place", new.exists() and entries[1].exists(), [str(p) for p in (new, entries[1]) if not p.exists()])
    text = (config / "nuvigo" / "config.toml").read_text(encoding="utf-8")
    check("with the settings", text.startswith("# Nuvigo settings\n") and str(home / "nuvio") in text, text)
    check("and the dictionaries", (data / "nuvigo" / "dictionaries" / "one").exists())
    for _ in range(100):
        if not old.exists():
            break
        time.sleep(0.2)
    check("nothing is left of the old one", not any(p.exists() for p in (old, entries[0], config / "nuvio-memento", data / "nuvio-memento")), [str(p) for p in (old, entries[0], data / "nuvio-memento") if p.exists()])
    if not WINDOWS:
        run(new, "run", "nuvio://something")
        started = home / "started"
        check("the installed one starts Nuvio", started.exists() and started.read_text() == "nuvio://something\n", list(home.iterdir()))
    downloaded = data / "nuvigo" / "nuvio" / "0.1.0"
    downloaded.mkdir(parents=True)
    said = run(new, "uninstall")
    for _ in range(100):
        if not new.exists():
            break
        time.sleep(0.2)
    check("it can be removed", not new.exists() and not entries[1].exists() and not downloaded.exists(), said)
    check("without the settings and dictionaries", (config / "nuvigo" / "config.toml").exists() and (data / "nuvigo" / "dictionaries" / "one").exists())
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
