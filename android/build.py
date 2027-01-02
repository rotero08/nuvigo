#!/usr/bin/env python3
"""Nuvigo for Android: the study tools of the Samsung version, as a page inside of Nuvio's own apps.

    python3 android/build.py page FOLDER              the page with everything that it loads
    python3 android/build.py tv FOLDER                Nuvio's Android TV app with our part, ready for gradle
    python3 android/build.py tv FOLDER --check        the same with the entry for tests/android/tv.mjs

What gradle makes of it: ./gradlew :app:assembleFullRelease, and :app:assembleFullBenchmark for the check, which is
shrunk like the release.
"""
import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT / "tv"))
import build as tv  # noqa: E402

NUVIO_TV = "https://github.com/NuvioMedia/NuvioTV.git"
WRITTEN_FOR = "1.2.0"  # the release that android/tv/patches were made with


def page(folder):
    folder.parent.mkdir(parents=True, exist_ok=True)
    tv.study(folder)
    for file in ["index.html", "stage.js", "stage.css", "second.js", "anki.js"]:
        shutil.copy(HERE / "app" / file, folder / file)
    shutil.copy(ROOT / "tv/app/advice.js", folder / "advice.js")  # for StudyScript.kt, which has no page


def source(folder, address, tag, patches, written_for=WRITTEN_FOR):
    if not (folder / ".git").exists():
        folder.mkdir(parents=True, exist_ok=True)
        tv.run("git", "init", "-q", cwd=folder)
        tv.run("git", "remote", "add", "origin", address, cwd=folder)
    for wanted in {tag, written_for}:
        tv.run("git", "fetch", "-q", "--depth", "1", "origin", f"+refs/tags/{wanted}:refs/tags/{wanted}", cwd=folder)
    subprocess.run(["git", "am", "--abort"], cwd=folder, capture_output=True)
    files = sorted(patches.glob("*.patch"))
    if tag != written_for:  # see tv/build.py
        tv.run("git", "checkout", "-qf", "--detach", f"refs/tags/{written_for}", cwd=folder)
        tv.run("git", *tv.NOBODY, "am", "--3way", "--quiet", *files, cwd=folder)
    tv.run("git", "checkout", "-qf", "--detach", f"refs/tags/{tag}", cwd=folder)
    tv.run("git", "clean", "-fdq", cwd=folder)
    for patch in files:
        done = subprocess.run(["git", *tv.NOBODY, "am", "--3way", "--quiet", str(patch)], cwd=folder, text=True, capture_output=True)
        if done.returncode:
            raise tv.Problem(f"{patch.name} does not fit Nuvio {tag}:\n{done.stdout}{done.stderr}")


def keys(folder):
    """Nuvio's own keys, from its official package for Samsung TVs, which has them in a readable file."""
    text = tv.official_keys(tv.release(None)["tag_name"])
    found = dict(re.findall(r'"([A-Z][A-Z0-9_]+)":\s*"([^"\n]*)"', text))
    lines = "".join(f"{name}={value}\n" for name, value in sorted(found.items()) if value and "\\" not in value)
    for file in ["local.properties", "local.dev.properties"]:
        (folder / file).write_text(lines)


def pictures(res):
    from PIL import Image

    brand = ROOT / "assets/brand"
    icon, word = Image.open(brand / "icon.png").convert("RGBA"), Image.open(brand / "wordmark.png").convert("RGBA")
    for place in [*res.glob("mipmap-*/ic_launcher*.png"), *res.glob("drawable*/ic_launcher.png")]:
        icon.resize(Image.open(place).size, Image.LANCZOS).save(place)
    for place in res.glob("mipmap-*/banner*.png"):
        wide, high = Image.open(place).size
        banner = Image.new("RGBA", (wide, high), (13, 13, 13, 255))
        logo = word.resize((round(wide * 0.8), round(wide * 0.8 * word.height / word.width)), Image.LANCZOS)
        banner.alpha_composite(logo, ((wide - logo.width) // 2, (high - logo.height) // 2))
        banner.save(place)
    for place in res.glob("drawable-nodpi/app_logo_wordmark*.png"):
        shutil.copy(brand / "wordmark.png", place)
    # The start: Android shows a still picture, and Nuvio goes on from there with its animation.
    films = list(res.glob("raw/splash*.json"))
    if not films:
        raise tv.Problem("Nuvio has no raw/splash.json any more, so its start would show its own name")
    for place in films:
        shutil.copy(brand / "splash.json", place)
    for place in res.glob("drawable-nodpi/ic_splash_logo*.webp"):
        opening(place, Image.open(brand / "launch.png").convert("RGBA"))


def opening(place, first):
    """The first picture of the animation, in the room that Android's own start wants around it."""
    from PIL import Image

    room = Image.new("RGBA", Image.open(place).size, (0, 0, 0, 0))
    room.alpha_composite(first, tuple((all - part) // 2 for all, part in zip(room.size, first.size)))
    room.save(place, "WEBP", lossless=True)


def name(folder):
    for file in folder.glob("app/src/*/res/values*/strings.xml"):
        text = file.read_text()
        new = re.sub(r'(<string name="app_name"[^>]*>)[^<]*', r"\1Nuvigo", text)
        if new != text:
            file.write_text(new)


def number(folder, tag, count):
    """1.1.1 and our second one become 1.1.102, as for the Samsung version."""
    file = folder / "app/build.gradle.kts"
    text, version = file.read_text(), tv.version(tag, count)
    text, one = re.subn(r"versionCode = (\d+)", lambda m: f"versionCode = {int(m[1]) * 100 + count}", text)
    text, two = re.subn(r'versionName = "[^"]+"', f'versionName = "{version}"', text)
    if (one, two) != (1, 1):
        raise tv.Problem("Nuvio's version is not where it was in app/build.gradle.kts")
    file.write_text(text)
    return version


def android_tv(folder, tag, count, check):
    source(folder, NUVIO_TV, tag, HERE / "tv/patches")
    main = folder / "app/src/main"
    shutil.copytree(HERE / "tv/kotlin", main / "java/com/nuvio/tv/nuvigo")
    page(main / "assets/nuvigo")
    shutil.copy(ROOT / "tv/app/anilist.svg", main / "res/raw/anilist.svg")
    pictures(main / "res")
    name(folder)
    keys(folder)
    version = number(folder, tag, count)
    if check:
        test = folder / "app/src/benchmark"
        (test / "java/com/nuvio/tv/nuvigo").mkdir(parents=True, exist_ok=True)
        shutil.copy(HERE / "tv/check/StudyCheckActivity.kt", test / "java/com/nuvio/tv/nuvigo")
        shutil.copy(HERE / "tv/check/AndroidManifest.xml", test)
    print(f"Nuvio {tag} becomes Nuvigo {version} for Android TV, in {folder}")


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("what", choices=["page", "tv"])
    ask.add_argument("folder", type=lambda text: Path(text).resolve())
    ask.add_argument("--nuvio", metavar="TAG", default=WRITTEN_FOR)
    ask.add_argument("--release", type=int, metavar="N", default=1, help="the Nth of ours with this Nuvio")
    ask.add_argument("--check", action="store_true")
    options = ask.parse_args()
    if options.what == "page":
        page(options.folder)
    else:
        android_tv(options.folder, options.nuvio, options.release, options.check)


if __name__ == "__main__":
    try:
        main()
    except tv.Problem as problem:
        sys.exit(f"\n{problem}")
