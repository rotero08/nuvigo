#!/usr/bin/env python3
"""Nuvigo for Android: puts the study tools of the Samsung version together for a page inside of Nuvio's apps.

    python3 android/build.py page FOLDER      the page with everything that it loads
"""
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "tv"))
import build as tv  # noqa: E402


def page(folder):
    folder.parent.mkdir(parents=True, exist_ok=True)
    tv.study(folder)
    for file in ["index.html", "stage.js", "stage.css"]:
        shutil.copy(HERE / "app" / file, folder / file)


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] != "page":
        sys.exit(__doc__)
    page(Path(sys.argv[2]).resolve())
