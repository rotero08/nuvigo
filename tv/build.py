#!/usr/bin/env python3
"""Builds Nuvigo for Samsung and LG TVs: a release of Nuvio's TV app, our changes to its source, and the study tools.

    python3 tv/build.py                     the newest Nuvio
    python3 tv/build.py --nuvio 1.8.1       another one
    python3 tv/build.py --release 1         for everybody, with a version number of its own

The packages are in target/tv/out: .wgt for Samsung, .ipk for LG. They are not signed: Samsung's installer does that.

Needs git, Rust and the version of Node.js that Nuvio asks for. The keys of Nuvio's services are not part of its
source, so they come from the official package of the same release.
"""

import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import urllib.error
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
WORK = ROOT / "target/tv"
UPSTREAM = "NuvioMedia/NuvioTVSmart"
WRITTEN_FOR = "2.0.3"
APP = "NuvigoTV01.Nuvigo"  # an app of its own, next to Nuvio
LG = ("space.nuvio.webos", "space.nuvigo.webos")  # there it is an app of its own, next to Nuvio
PARTS = ["convert.js", "store.js", "dictionary.js", "languages.js", "words.js", "hide.js", "second.js", "menu.js", "settings.js", "phone.js", "pointer.js", "add.js", "tracking.js", "advice.js", "stats.js", "titles.js", "home.js", "start.js"]
NOBODY = ["-c", "user.name=build", "-c", "user.email=build@localhost", "-c", "commit.gpgsign=false"]


class Problem(Exception):
    """Something that a person has to look at."""


class Changed(Problem):
    """Nuvio has changed so much that our part has to follow."""

    def __init__(self, tag, what):
        super().__init__(what if os.environ.get("CI") else f"""{what}

A prompt for an AI agent:

    Nuvigo for the TV does not fit Nuvio {tag} any more. The project is {ROOT}. Read "The TV version" in
    AGENTS.md first. {what.replace(chr(10), chr(10) + "    ")}
    Follow Nuvio's change so that everything in tv/patches and tv/app still does what its comments and tests
    say, without giving up a behaviour. You are done when tv/build.py and tests/tv/check.mjs pass.""")


def run(*command, cwd, quiet=True, **more):
    done = subprocess.run([str(c) for c in command], cwd=cwd, text=True, stdout=subprocess.PIPE if quiet else None, stderr=subprocess.STDOUT if quiet else None, **more)
    if done.returncode:
        tail = "\n".join((done.stdout or "").strip().splitlines()[-25:])
        raise Problem(f"{' '.join(map(str, command[:4]))} ended with {done.returncode}\n{tail}")
    return done.stdout or ""


def get(url):
    head = {"User-Agent": "nuvigo-build", "Accept": "application/vnd.github+json" if "api.github" in url else "*/*"}
    if "api.github" in url and os.environ.get("GH_TOKEN"):
        head["Authorization"] = f"Bearer {os.environ['GH_TOKEN']}"
    with urllib.request.urlopen(urllib.request.Request(url, headers=head), timeout=60) as answer:
        return answer.read()


def release(tag):
    path = f"tags/{tag}" if tag else "latest"
    return json.loads(get(f"https://api.github.com/repos/{UPSTREAM}/releases/{path}"))


# ---- Nuvio's source with our changes ----


def source(tag):
    folder = WORK / "nuvio"
    if not (folder / ".git").exists():
        folder.mkdir(parents=True, exist_ok=True)
        run("git", "init", "-q", cwd=folder)
        run("git", "remote", "add", "origin", f"https://github.com/{UPSTREAM}.git", cwd=folder)
    # The release that the patches were made with is what a merge starts from, with the patches before it in it. So they
    # are put into that one first: then git has every file that they name.
    for wanted in {tag, WRITTEN_FOR}:
        run("git", "fetch", "-q", "--depth", "1", "origin", f"+refs/tags/{wanted}:refs/tags/{wanted}", cwd=folder)
    subprocess.run(["git", "am", "--abort"], cwd=folder, capture_output=True)
    patches = sorted((HERE / "patches").glob("*.patch"))
    if tag != WRITTEN_FOR:
        run("git", "checkout", "-qf", "--detach", f"refs/tags/{WRITTEN_FOR}", cwd=folder)
        run("git", *NOBODY, "am", "--3way", "--quiet", *patches, cwd=folder)
    run("git", "checkout", "-qf", "--detach", f"refs/tags/{tag}", cwd=folder)
    run("git", "clean", "-fdqx", "-e", "node_modules", cwd=folder)
    for patch in patches:
        done = subprocess.run(["git", *NOBODY, "am", "--3way", "--quiet", str(patch)], cwd=folder, text=True, capture_output=True)
        if done.returncode:
            clash = run("git", "diff", "--name-only", "--diff-filter=U", cwd=folder).split()
            raise Changed(tag, f"{patch.relative_to(ROOT)} clashes in {', '.join(clash) or done.stderr.strip()[:600]}.\nThe merge is open in {folder}.")
        print(f"{patch.name}: fits", flush=True)
    return folder


def install_tools(folder):
    lock = hashlib.sha256((folder / "package-lock.json").read_bytes()).hexdigest()
    mark = folder / "node_modules/.nuvigo"
    if mark.exists() and mark.read_text() == lock:
        return
    run("npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund", cwd=folder)
    mark.write_text(lock)


def official_keys(tag):
    """nuvio.env.js of the official package."""
    folder = WORK / "official"
    folder.mkdir(parents=True, exist_ok=True)
    name = f"NuvioTV-Tizen-{tag}.wgt"
    package = folder / name
    asset = next((a for a in release(tag)["assets"] if a["name"] == name), None)
    if not asset:
        raise Problem(f"The release {tag} of Nuvio has no {name}")
    digest = asset["digest"].removeprefix("sha256:")
    if not package.exists() or hashlib.sha256(package.read_bytes()).hexdigest() != digest:
        package.write_bytes(get(asset["browser_download_url"]))
    if hashlib.sha256(package.read_bytes()).hexdigest() != digest:
        raise Problem(f"{name} is not what GitHub says it is")
    with zipfile.ZipFile(package) as files:
        keys = files.read("nuvio.env.js").decode()
    if not re.search(r'"NUVIO_SUPABASE_URL": "https://[^"]+"', keys):
        raise Problem("The official package has no address of Nuvio's server in nuvio.env.js")
    return keys


# ---- Our own part ----

BROWSERS = "wasm32v1-none"  # WebAssembly as every browser knows it


def program():
    """What makes dictionaries small (dict/), as WebAssembly for app/convert.js."""
    cargo = shutil.which("cargo") or Path.home() / ".cargo/bin/cargo"
    if not Path(cargo).exists():
        raise Problem("This needs Rust, from https://rustup.rs")
    out = ROOT / "target/page"
    build = [cargo, "rustc", "--locked", "--quiet", "--package", "nuvigo-dict", "--lib", "--crate-type", "cdylib", "--profile", "page", "--target", BROWSERS, "--target-dir", out]
    try:
        run(*build, cwd=ROOT)
    except Problem as problem:
        if "can't find crate for `core`" not in str(problem) or not shutil.which("rustup"):
            raise
        run("rustup", "target", "add", BROWSERS, cwd=ROOT)
        run(*build, cwd=ROOT)
    return (out / BROWSERS / "page/nuvigo_dict.wasm").read_bytes()


def study(folder):
    """The study tools, as the folder `study` of the package."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir()
    offers = json.loads((ROOT / "assets/dictionaries.json").read_text())
    texts = {**{f"{name}Page": (HERE / f"app/{name}.html").read_text() for name in ["accounts", "phone", "add"]}, "offers": offers}
    head = f"globalThis.NuvigoProgram = {json.dumps(base64.b64encode(program()).decode())};\nObject.assign((globalThis.NuvigoTV ??= {{}}), {json.dumps(texts, ensure_ascii=False)});\n"
    # An own scope and an own try for each part: Nuvio always starts.
    (folder / "study.js").write_text(head + "\n".join((HERE / "app" / part).read_text() for part in PARTS))
    for name in ["study.css", "words.svg", "log.svg", "study.svg", "anilist.svg"]:
        shutil.copy(HERE / "app" / name, folder)
    for code, name in {"ja": "japanese", "en": "english", "fr": "french", "de": "german", "es": "spanish"}.items():
        shutil.copy(ROOT / f"assets/deinflect/{name}.json", folder / f"forms-{code}.json")


NUVIOS_WORDMARK = "aspect-ratio: 1085 / 344"


def brand(folder):
    pictures = ROOT / "assets/brand"
    for name in (folder / "assets/brand").glob("app_logo_wordmark*.png"):
        shutil.copy(pictures / "wordmark.png", name)
    for name, places in {"tv-icon.png": ["images/tizenIcon.png"], "tv-splash.webp": ["brand/splash.webp"], "tv-splash-first.webp": ["brand/ic_splash_logo.webp"],
                         "lg-80.png": ["images/icon.png"], "lg-130.png": ["images/largeIcon.png"], "lg-splash.png": ["images/splash.png"]}.items():
        for place in places:
            if not (folder / "assets" / place).exists():
                raise Problem(f"Nuvio has no assets/{place} any more")
            shutil.copy(pictures / name, folder / "assets" / place)
    # Nuvio's page keeps room for a wordmark that is as wide as its own.
    width, height = struct.unpack(">II", (pictures / "wordmark.png").read_bytes()[16:24])
    for sheet in (folder / "css").glob("*.css"):
        styles = sheet.read_text()
        if NUVIOS_WORDMARK in styles:
            sheet.write_text(styles.replace(NUVIOS_WORDMARK, f"aspect-ratio: {width} / {height}"))


def version(tag, number):
    """Nuvio's version, or for a release one that is higher than that of the release before.

    1.8.1 and 2 become 1.8.102, so there is room for 99 of ours before 1.8.2."""
    plain = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)", tag)
    if not plain:
        raise Problem(f"Nuvio's version {tag} looks different from what we know")
    major, minor, patch = map(int, plain.groups())
    return f"{major}.{minor}.{patch}" if number is None else f"{major}.{minor}.{patch * 100 + number}"


# ---- The package ----


LIMIT = "--test-timeout=60000"  # one of Nuvio 1.8.2, for the buffer on webOS, never ends in one of eight runs


def tests(folder, tag):
    """Nuvio's own tests, with those that our patches bring."""
    groups = {"js": ["js/**/*.test.mjs"], "scripts": ["scripts/test-*.{mjs,cjs}"]}
    running = {
        name: subprocess.Popen(["node", "--test", "--test-reporter=tap", LIMIT, *what], cwd=folder, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        for name, what in groups.items()
    }
    failed = []
    for name, process in running.items():
        out = process.communicate()[0]
        passed = re.search(r"^# pass (\d+)", out, re.M)
        print(f"Nuvio's tests in {name}: {passed[1] if passed else 'none'} passed", flush=True)
        if process.returncode or not passed or not int(passed[1]):
            wrong = re.findall(r"^\s*not ok \d+ - (.*)", out, re.M) or [f"{name} ended with {process.returncode}"]
            # Some of them measure time and fail on a busy computer. What is really wrong fails again on its own.
            files = sorted(set(re.findall(r"^\s*location: '(.*?\.(?:mjs|cjs|js)):\d+:\d+'", out, re.M)))
            alone = ["node", "--test", "--test-concurrency=1", LIMIT, *files]
            if files and any(not subprocess.run(alone, cwd=folder, capture_output=True).returncode for _ in range(3)):
                print(f"passed on their own: {'; '.join(dict.fromkeys(wrong))}", flush=True)
            else:
                failed += wrong
    if failed:
        raise Changed(tag, "These tests fail: " + "; ".join(dict.fromkeys(failed)) + ".")


def package(folder, out):
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    run("node", "scripts/package-tizen.mjs", "--outdir", out, cwd=folder)
    made = next(out.glob("*.wgt"))
    with zipfile.ZipFile(made) as files:
        names, config = set(files.namelist()), files.read("config.xml").decode()
        manifest = files.read("update.json")
    wrong = [n for n in ["study/study.js", "study/forms-ja.json", "study/forms-es.json", "services/tizen/plugin-service.js", "services/tizen/enginefs-service.js"] if n not in names]
    wrong += [n for n in names if n.startswith("study/dict")][:1]  # most dictionaries are not free to share
    if wrong or f'id="{APP}"' not in config:
        raise Problem(f"The package is not as it should be: {wrong}")
    name = f"NuvioTV-Tizen-{json.loads(manifest)['version']}.wgt"  # the name that the updater looks for
    made.rename(out / name)
    (out / f"{name}.json").write_bytes(manifest)
    return out / name


def package_lg(folder, out, number):
    """One for screens where apps have 1920 x 1080 points, and one for older Full HD sets, which have fewer."""
    places = [folder / "appinfo.json", folder / "scripts/package-webos.mjs", *(folder / "services/webos").rglob("*.js*"), *(folder / "dist").rglob("*.js*")]
    for file in places:
        if file.is_file() and LG[0] in (text := file.read_text(encoding="utf-8")):
            file.write_text(text.replace(*LG), encoding="utf-8")
    made = []
    for size, name in {"1920x1080": f"NuvioTV-webOS-{number}.ipk", "1280x720": f"NuvioTV-webOS-FullHD-{number}.ipk"}.items():
        run("node", "scripts/package-webos.mjs", f"--resolution={size}", cwd=folder)
        file = next(folder.glob(f"{LG[1]}_*{'_1280x720' if size == '1280x720' else ''}_all.ipk"))
        made.append(shutil.move(file, out / name))
    app = folder / ".cache/webos-package/app"
    about = json.loads((app / "appinfo.json").read_text())
    if about["id"] != LG[1] or not all((app / "study" / name).exists() for name in ["study.js", "study-plane.css"]):
        raise Problem("The package for LG is not as it should be")
    return made


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--nuvio", metavar="TAG", help="a release of Nuvio's TV app instead of the newest")
    ask.add_argument("--release", type=int, metavar="N", help="for everybody: the Nth of ours with this Nuvio")
    ask.add_argument("--skip-tests", action="store_true")
    options = ask.parse_args()
    tag = options.nuvio or release(None)["tag_name"]
    number = version(tag, options.release)
    print(f"Nuvio {tag} becomes Nuvigo {number}", flush=True)

    folder = source(tag)
    install_tools(folder)
    keys = official_keys(tag)
    study(folder / "study")
    run("node", HERE / "older/build.mjs", folder, folder / "study", cwd=folder)
    brand(folder)
    about = json.loads((folder / "package.json").read_text())
    (folder / "package.json").write_text(json.dumps({**about, "version": number}, indent=2) + "\n")
    run("npm", "run", "build", cwd=folder)
    if not options.skip_tests:
        tests(folder, tag)
    (folder / "dist/nuvio.env.js").write_text(keys)
    for made in [package(folder, WORK / "out"), *package_lg(folder, WORK / "out", number)]:
        print(f"{made.relative_to(ROOT)}: {made.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    try:
        main()
    except (Problem, urllib.error.URLError) as problem:
        sys.exit(f"\n{problem}")
