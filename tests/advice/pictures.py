#!/usr/bin/env python3
"""Takes the pictures of the README that show recommendations and stats, twice as sharp as the window is large. Linux only.

    python3 tests/advice/pictures.py FOLDER --nuvio PATH

They are in FOLDER/pictures. The titles, their posters and the accounts are made up, as in the check next to this."""
import argparse
import json
import os
import subprocess
import sys
import time
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check  # noqa: E402
from check import settings, until  # noqa: E402

SCALE = 2


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("folder", type=Path)
    options.add_argument("--nuvio", required=True)
    chosen = options.parse_args()
    settings.OUT = chosen.folder.resolve()
    (settings.OUT / "pictures").mkdir(parents=True, exist_ok=True)
    settings.driver.SIZE = tuple(SCALE * n for n in settings.WIDE)
    os.environ["GDK_SCALE"] = str(SCALE)
    services = subprocess.Popen(["node", check.ROOT / "tests/tv/trackers.mjs"], stdout=subprocess.PIPE, text=True)
    check.site, check.path = json.loads(services.stdout.readline()), Path(chosen.nuvio).resolve()
    try:
        check.start("pictures", check.KEYS + check.ROWS + check.NUMBERS + check.TITLES)
        nuvio = check.nuvio
        assert until(lambda: nuvio.shows(check.SOME, check.ROW), 20), "there are no recommendations"
        # Its posters should be on the screen as a whole.
        until(lambda: check.row(check.ROW)["box"][1] < 0.45 * nuvio.size()[1] or nuvio.wheel(), 5)
        nuvio.hands.move(700, 8)
        time.sleep(2)
        check.picture("recommended")
        check.first()
        assert until(lambda: any("Season" in text for text in check.seen()) and check.jiten(" · "), 15), "the page does not say it"
        nuvio.hands.move(700, 8)
        time.sleep(2)
        check.picture("title")
    except Exception:
        traceback.print_exc()
        check.picture("failed")
    finally:
        check.nuvio.close()
        services.kill()
        sys.stdout.flush()
        os._exit(0)


if __name__ == "__main__":
    main()
