#!/usr/bin/env python3
"""Nuvigo for phones and tablets: the study tools of the TVs, for fingers, inside of Nuvio's own mobile app.

    python3 mobile/build.py page FOLDER              the page with everything that it loads
    python3 mobile/build.py app FOLDER               Nuvio's mobile app with our part, ready for gradle and for Xcode
    python3 mobile/build.py app FOLDER --check       the same with the entry for tests/mobile/phone.mjs

What gradle makes of it: ./gradlew :androidApp:assembleFullRelease, and :androidApp:assembleFullBenchmark for the check,
which is shrunk like the release. On a Mac, scripts/build-ios-ipa.sh makes the app for iPhones.
"""
import argparse
import importlib.util
import json
import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def script(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / name / "build.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


android = script("android")
tv = android.tv

NUVIO = "https://github.com/NuvioMedia/NuvioMobile.git"
WRITTEN_FOR = "1.1.0"  # the release that mobile/patches were made with
SHARED, ANDROID, IOS, BOTH = (f"composeApp/src/{part}/kotlin/com/nuvio/app/nuvigo" for part in ["commonMain", "androidMain", "iosMain", "fullCommonMain"])


def page(folder):
    folder.parent.mkdir(parents=True, exist_ok=True)
    tv.study(folder)
    for file in ["stage.js", "stage.css", "second.js", "anki.js"]:
        shutil.copy(ROOT / "android/app" / file, folder / file)
    for file in ["index.html", "kind.js", "ankimobile.js", "sound.js", "popup.js", "popup.css", "touch.js", "touch.css", "card.js"]:
        shutil.copy(HERE / "app" / file, folder / file)
    shutil.copy(ROOT / "tv/app/advice.js", folder / "advice.js")  # for StudyScript.kt, which has no page


def change(file, *pairs):
    text = file.read_text()
    for old, new in pairs:
        text, count = re.subn(old, new, text)
        if not count:
            raise tv.Problem(f"{file.name} of Nuvio has no {old} any more")
    file.write_text(text)


def kotlin(folder):
    shutil.copytree(HERE / "kotlin/common", folder / SHARED)
    shutil.copytree(HERE / "kotlin/android", folder / ANDROID)
    shutil.copytree(HERE / "kotlin/ios", folder / IOS)
    drawing = re.search(r' d="([^"]+)"', (ROOT / "tv/app/anilist.svg").read_text())[1]
    change(folder / SHARED / "StudyTrackers.kt", ("@ANILIST@", drawing))
    # These are the ones of Android TV.
    def theirs(file, place, *pairs):
        (folder / place).mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / "android/tv/kotlin" / file, folder / place)
        change(folder / place / file, (r"package com\.nuvio\.tv\.nuvigo", "package com.nuvio.app.nuvigo"), *pairs)

    theirs("StudyAnki.kt", ANDROID)
    theirs("StudyBuffer.kt", ANDROID)
    theirs("StudyAdvice.kt", SHARED)
    theirs("StudyTitles.kt", SHARED)
    theirs("StudyChoice.kt", SHARED)
    # Nuvio has the engine for its plugins only in the folder that both systems share.
    theirs("StudyScript.kt", BOTH, (r"internal suspend fun studyScript", "internal actual suspend fun studyScript"))
    theirs(
        "StudyLines.kt",
        SHARED,
        (r"(package .*\n)", r"\1\nimport kotlin.jvm.JvmStatic\nimport kotlinx.atomicfu.locks.SynchronizedObject\nimport kotlinx.atomicfu.locks.synchronized\n"),
        (r"synchronized\(tracks\)", "synchronized(lock)"),
        (r"(    private val tracks = )", r"    private val lock = SynchronizedObject()\n\1"),
    )


def pictures(folder):
    from PIL import Image, ImageChops, ImageDraw, ImageOps

    brand = ROOT / "assets/brand"
    mark, word = (Image.open(brand / file).convert("RGBA") for file in ["icon-large.png", "wordmark.png"])
    # The seaweed with its letter keeps its colours: SEAWEED of assets/brand/make.py, within the view of icon.svg.
    seaweed = [round((part + edge) / 349.4 * 1024) for part, edge in zip((-132, -62, 18, 62), (150.2, 174.7) * 2)]
    shape = Image.new("L", mark.size)
    ImageDraw.Draw(shape).rounded_rectangle(seaweed, 76, fill=255, corners=(False, True, True, False))

    def shades(theirs):
        """The dark, the middle and the light colour of one of theirs."""
        found = theirs.convert("RGB").getcolors(theirs.width * theirs.height)
        seen = sorted((sum(c), c) for n, c in found for _ in range(n) if max(c) - min(c) > 60 or min(c) > 200 or max(c) > 90)
        return [seen[int(len(seen) * at)][1] for at in (0.05, 0.5, 0.95)]

    def like(colours):
        """Our mark in those colours."""
        dark, middle, light = colours
        new = ImageOps.colorize(ImageOps.autocontrast(mark.convert("L")), dark, light, middle).convert("RGBA")
        new.paste(mark, mask=shape)
        new.putalpha(mark.getchannel("A"))
        return new

    def first(colours):
        """What the animation at the start begins with. Its white stays white."""
        old = Image.open(brand / "launch.png").convert("RGBA")
        if not colours:
            return old
        dark, middle, light = colours
        white = old.convert("RGB").getchannel("G").point(lambda v: 255 * (v > 235))
        grey = ImageOps.autocontrast(old.convert("L"), mask=ImageChops.subtract(old.getchannel("A"), white).point(lambda v: 255 * (v > 250)))
        new = ImageOps.colorize(grey, dark, light, middle).convert("RGBA")
        new.paste(old, mask=white)
        new.putalpha(old.getchannel("A"))
        return new

    def film(place, colours):
        """The animation itself. The seaweed, the letters and what is white keep their colours."""
        new = json.loads((brand / "splash.json").read_text())
        paints = [part for one in new["layers"] for part in one.get("shapes", []) if part["ty"] == "gf" and part["nm"] != "seaweed"]
        stops = [(k, at) for k in (paint["g"]["k"]["k"] for paint in paints) for at in range(1, len(k), 4)]
        grey = lambda k, at: 0.299 * k[at] + 0.587 * k[at + 1] + 0.114 * k[at + 2]
        low, high = (edge(grey(*stop) for stop in stops) for edge in (min, max))
        for k, at in stops if colours else []:
            way = (grey(k, at) - low) / (high - low) * 2
            start, end = colours[int(way > 1) :][:2]
            k[at : at + 3] = [round((a + (b - a) * (way - (way > 1))) / 255, 4) for a, b in zip(start, end)]
        place.write_text(json.dumps(new, separators=(",", ":")))

    def draw(place, colours=None):
        old = Image.open(place)
        kind, old = old.format, old.convert("RGBA")
        solid = old.getchannel("A").getextrema()[0] == 255
        around = place.stem.endswith("_round")
        # Where their mark is: what is not transparent, or not black.
        on = old.convert("RGB").convert("L").point(lambda v: 255 * (v > 40)) if solid or around else old.getchannel("A").point(lambda v: 255 * (v > 40))
        left, top, right, bottom = on.getbbox()
        size = round((bottom - top) * 1024 / 1008)  # ours is as high as theirs, and its file is a square
        new = Image.new("RGBA", old.size, (0, 0, 0, 255 if solid else 0))
        if around:
            new = Image.merge("RGBA", (*Image.new("RGB", old.size).split(), old.getchannel("A")))
        ours = (colours or mark).resize((size, size), Image.LANCZOS)
        if "monochrome" in place.stem:
            # One colour: the letter is a hole in the mark.
            grey = ours.convert("L")
            letter = Image.new("L", ours.size)
            box = [round(part * size / 1024) for part in seaweed]
            letter.paste(grey.crop(box).point(lambda v: 255 if v > 150 else 0), box[:2])
            ours = Image.merge("RGBA", (*Image.new("RGB", ours.size, "white").split(), ImageChops.subtract(ours.getchannel("A"), letter)))
        new.alpha_composite(ours, (round((left + right - size * 0.9) / 2 - size * 0.05), round((top + bottom - size) / 2)))
        new.convert("RGB" if solid else "RGBA").save(place, kind, **({"lossless": True} if kind == "WEBP" else {}))

    res, drawable, apple = folder / "composeApp/src/androidMain/res", folder / "composeApp/src/commonMain/composeResources/drawable", folder / "iosApp/iosApp/Assets.xcassets"
    icons = drawable.glob("app_icon_*.png")
    colours = {place.stem.removeprefix("app_icon_"): shades(Image.open(place)) for place in icons if place.stem != "app_icon_original"}
    marks = {colour: like(found) for colour, found in colours.items()}
    # The longest name first, as there is "gold" and "rose_gold".
    find = lambda name, among: next((among[colour] for colour in sorted(among, key=len, reverse=True) if colour.replace("_", "") in name.lower().replace("_", "")), None)
    for place in [*drawable.glob("app_icon_*.png"), *res.glob("mipmap-*/ic_launcher*.webp")]:
        draw(place, find(place.stem, marks))
    for place in apple.glob("AppIcon*.appiconset/*.png"):
        draw(place, find(place.parent.name, marks))
    # The start: Android shows a still picture, and Nuvio goes on from there with its animation.
    films = list((drawable.parent / "files").glob("splash*.json"))
    if not films:
        raise tv.Problem("Nuvio has no files/splash.json any more, so its start would show its own name")
    for place in films:
        film(place, find(place.stem, colours))
    for place in res.glob("drawable-nodpi/ic_splash_logo*.webp"):
        android.opening(place, first(find(place.stem, colours)))
    shutil.copy(brand / "launch.png", drawable / "launch_symbol.png")
    for place in drawable.glob("app_logo_wordmark*.png"):
        word.save(place)


def names(folder):
    for file in [*folder.glob("composeApp/src/androidMain/res/values*/strings.xml"), *folder.glob("androidApp/src/*/res/values*/strings.xml")]:
        text = file.read_text()
        new = re.sub(r'(<string name="app_name"[^>]*>)[^<]*', r"\1Nuvigo", text)
        if new != text:
            file.write_text(new)
    # An app of its own, next to Nuvio.
    change(folder / "androidApp/build.gradle.kts", (r'applicationId = "com\.nuvio\.app"', 'applicationId = "com.nuvigo.app"'), (r"com\.nuviodebug\.com", "com.nuvigo.app.debug"))
    change(folder / "iosApp/iosApp.xcodeproj/project.pbxproj", (r"PRODUCT_BUNDLE_IDENTIFIER = com\.nuvio\.(app|media)\b", "PRODUCT_BUNDLE_IDENTIFIER = com.nuvigo.app"))
    change(folder / "iosApp/iosApp/Info.plist", (r'(<plist version="1.0">\n<dict>\n)', "\\1\t<key>CFBundleDisplayName</key>\n\t<string>Nuvigo</string>\n"))


def number(folder, tag, count):
    """1.0.1 and our second one become 1.0.102, as for the TVs."""
    version = tv.version(tag, count)
    change(
        folder / "iosApp/Configuration/Version.xcconfig",
        (r"CURRENT_PROJECT_VERSION=(\d+)", lambda m: f"CURRENT_PROJECT_VERSION={int(m[1]) * 100 + count}"),
        (r"MARKETING_VERSION=\S+", f"MARKETING_VERSION={version}"),
    )
    return version


def app(folder, tag, count, check):
    android.source(folder, NUVIO, tag, HERE / "patches", WRITTEN_FOR)
    kotlin(folder)
    page(folder / "composeApp/src/commonMain/composeResources/files/nuvigo")
    pictures(folder)
    names(folder)
    android.keys(folder)
    version = number(folder, tag, count)
    if check:
        test = folder / "androidApp/src/benchmark"
        shutil.copy(HERE / "check/StudyCheckActivity.kt", folder / ANDROID)
        shutil.copy(HERE / "check/AndroidManifest.xml", test)
    print(f"Nuvio {tag} becomes Nuvigo {version} for phones, in {folder}")


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("what", choices=["page", "app"])
    ask.add_argument("folder", type=lambda text: Path(text).resolve())
    ask.add_argument("--nuvio", metavar="TAG", default=WRITTEN_FOR)
    ask.add_argument("--release", type=int, metavar="N", default=1, help="the Nth of ours with this Nuvio")
    ask.add_argument("--check", action="store_true")
    options = ask.parse_args()
    if options.what == "page":
        page(options.folder)
    else:
        app(options.folder, options.nuvio, options.release, options.check)


if __name__ == "__main__":
    try:
        main()
    except tv.Problem as problem:
        sys.exit(f"\n{problem}")
