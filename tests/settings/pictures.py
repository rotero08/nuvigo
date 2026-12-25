#!/usr/bin/env python3
"""Takes the pictures of the README that show Nuvio's settings, twice as sharp as the window is large. Linux only.

    python3 tests/settings/pictures.py FOLDER --nuvio PATH

They are in FOLDER/pictures. The accounts are only stand-ins, as in the check next to this."""
import argparse
import os
import sys
import time
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check  # noqa: E402
from check import driver, until  # noqa: E402

SCALE = 2


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("folder", type=Path)
    options.add_argument("--nuvio", required=True)
    chosen = options.parse_args()
    check.OUT = chosen.folder.resolve()
    (check.OUT / "pictures").mkdir(parents=True, exist_ok=True)
    driver.SIZE = tuple(SCALE * n for n in check.WIDE)
    os.environ["GDK_SCALE"] = str(SCALE)
    check.trackers.NAMES = "Sintel", "Sintel"
    accounts = f'[tracking]\nbutton = true\n[tracking.nihongotracker]\nkey = "{check.trackers.KEY}"\n[tracking.anilist]\ntoken = "{check.trackers.TOKEN}"\n'
    nuvio = check.nuvio = check.Nuvio(os.path.abspath(chosen.nuvio), "settings", settings=accounts)
    try:
        assert until(lambda: nuvio.shows("Settings"), 60), "Nuvio does not start"
        nuvio.hands.fill()
        time.sleep(1.5)
        nuvio.start()
        nuvio.ours()
        until(lambda: nuvio.shows("Search study tools"))
        nuvio.hands.move(1400, 120)
        check.picture("settings")
        nuvio.start()
        nuvio.tracking()
        nuvio.scroll("API key")
        nuvio.hands.move(1400, 40)
        check.picture("tracking")
    except Exception:
        traceback.print_exc()
        check.picture("failed")
    finally:
        nuvio.close()
        sys.stdout.flush()
        os._exit(0)


if __name__ == "__main__":
    main()
