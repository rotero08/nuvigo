#!/usr/bin/env python3
"""Builds agent.jar: the agent in Java, and in Kotlin our pages in Nuvio's settings, the search for streams, and recommendations.

    agent/build.sh                          with a JDK 24 or newer: JAVA_HOME, one unpacked in .toolchain/jdk, or the one on the path
    agent/build.sh --version 0.1.46-beta    the pages are compiled against another Nuvio than NUVIO below, for a repair
    agent/build.sh --nuvio PATH             or against an unpacked one

The Kotlin compiler and that Nuvio are downloaded into .toolchain when they are not there, about 300 MB. The jar has
nothing of them in it. Our Kotlin uses what the Nuvio brings that is running, and needs*.txt in the jar say what that is.
"""
import argparse
import hashlib
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

# The compiler has to be the version that Nuvio was built with, see kotlin-stdlib in its files.
KOTLIN = "2.4.20"
KOTLIN_SHA256 = "59e9ca74c7904ef2c122b12114937673ccce68de820a663f0ed66ccf8799e0b7"
NUVIO = "0.1.45-beta"

HERE = Path(__file__).resolve().parent
TOOLS = HERE.parent / ".toolchain"
CLASSES = HERE / "build" / "classes"
PROBE = HERE.parent / "tests" / "settings"


def run(*command, **more):
    if subprocess.run(list(map(str, command)), check=False, **more).returncode:
        sys.exit(f"{Path(command[0]).name} failed")


def fetch(address, folder, wanted):
    """Downloads a file into a folder, and compares it with its SHA-256."""
    file, digest = folder / address.rsplit("/", 1)[1], hashlib.sha256()
    with urllib.request.urlopen(address, timeout=60) as source, open(file, "wb") as out:
        print(f"Downloading {file.name}, {int(source.headers['Content-Length']) // 1_000_000} MB", flush=True)
        while part := source.read(1 << 20):
            digest.update(part)
            out.write(part)
    if digest.hexdigest() != wanted:
        sys.exit(f"{file.name} is not what it should be: its SHA-256 is {digest.hexdigest()} and not {wanted}")
    return file


def keep(name, make):
    """A folder in .toolchain. `make` fills a new one, which takes its place only when it is complete."""
    place = TOOLS / name
    if not place.exists():
        TOOLS.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=TOOLS, prefix=".new-") as work:
            made = make(Path(work))
            if not place.exists():
                made.rename(place)
    return place


def jdk():
    path = shutil.which("javac")
    for home in filter(None, (os.environ.get("JAVA_HOME"), TOOLS / "jdk", path and Path(path).resolve().parents[1])):
        about = Path(home, "release")
        version = about.exists() and re.search(r'JAVA_VERSION="(\d+)', about.read_text())
        if version and int(version[1]) >= 24:
            return Path(home).resolve()
    return sys.exit("This needs a JDK 24 or newer. Set JAVA_HOME, or unpack one in .toolchain/jdk")


def kotlin(work):
    file = fetch(f"https://github.com/JetBrains/kotlin/releases/download/v{KOTLIN}/kotlin-compiler-{KOTLIN}.zip", work, KOTLIN_SHA256)
    zipfile.ZipFile(file).extractall(work)
    return work / "kotlinc"


def nuvio(version, work):
    """The program files of a Nuvio, from its package for this system."""
    release = f"https://github.com/NuvioMedia/NuvioDesktop/releases/download/{version}"
    package = {"Windows": f"Nuvio-Windows-x64-{version}.msi", "Darwin": f"Nuvio-macOS-arm64-{version}.dmg"}.get(platform.system(), f"Nuvio-Linux-x86_64-{version}.AppImage")
    sums = urllib.request.urlopen(f"{release}/SHA256SUMS.txt", timeout=60).read().decode()
    wanted = next((line.split()[0] for line in sums.splitlines() if line.endswith(package)), None) or sys.exit(f"Nuvio {version} has no {package}")
    file, files = fetch(f"{release}/{package}", work, wanted), work / "files"
    files.mkdir()
    if file.suffix == ".msi":
        run("msiexec", "/a", file, "/qn", f"TARGETDIR={files}")
    elif file.suffix == ".dmg":
        run("hdiutil", "attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", files, file, stdout=subprocess.DEVNULL)
    else:
        file.chmod(0o755)
        run(file, "--appimage-extract", "lib/app/*.jar", cwd=files, stdout=subprocess.DEVNULL)
    jars = work / "jars"
    jars.mkdir()
    try:
        for jar in program(files):
            shutil.copy(jar, jars)
    finally:
        if file.suffix == ".dmg":
            run("hdiutil", "detach", "-force", files, stdout=subprocess.DEVNULL)
    return jars


def program(folder):
    """The jars of an unpacked Nuvio, with its own one first."""
    own = next(Path(folder).rglob("composeApp*.jar"), None) or sys.exit(f"There is no Nuvio in {folder}")
    return [own, *sorted(j for j in own.parent.glob("*.jar") if j != own)]


def pack(java, name, manifest, folder, *parts):
    jar = HERE / "build" / name
    run(java / "jar", "--create", "--file", jar, "--manifest", manifest, "--date", "2026-01-01T00:00:00Z", "-C", folder, *parts)
    print(f"{jar}, {jar.stat().st_size // 1000} kB")


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--version", default=NUVIO)
    options.add_argument("--nuvio", metavar="PATH")
    chosen = options.parse_args()
    java = jdk() / "bin"
    compiler = TOOLS / "kotlinc"
    if compiler.exists() and (compiler / "build.txt").read_text().strip() != KOTLIN:
        shutil.rmtree(compiler)
    keep(compiler.name, kotlin)
    own, *others = program(chosen.nuvio or keep(f"nuvio-{chosen.version}", lambda work: nuvio(chosen.version, work)))
    path = os.pathsep.join(map(str, [own, *others]))
    shutil.rmtree(HERE / "build", ignore_errors=True)
    CLASSES.mkdir(parents=True)
    javac = [java / "javac", "--release", "24", "-Xlint:all,-options,-restricted", "-Werror"]
    run(*javac, "-d", CLASSES, *sorted(HERE.glob("src/**/*.java")))
    # Android TV and phones find a title at Jiten in the same way, and the home of phones and the page of a title start in the same way, as the list of streams does.
    shared = []
    for file, package in (("android/tv/kotlin/StudyTitles.kt", "study.advice"), ("mobile/kotlin/common/StudyOrder.kt", "study.advice"), ("mobile/kotlin/common/StudyLast.kt", "study.streams"), ("android/tv/kotlin/StudyChoice.kt", "study.streams"), ("mobile/kotlin/common/StudyStart.kt", "study.home"), ("mobile/kotlin/common/StudySeen.kt", "study.title")):
        text = (HERE.parent / file).read_text(encoding="utf-8")
        shared.append(HERE / "build" / Path(file).name)
        shared[-1].write_text('@file:Suppress("INVISIBLE_MEMBER", "INVISIBLE_REFERENCE")\n\n' + re.sub(r"(?m)^package .*", f"package {package}", text, count=1), encoding="utf-8")
    plugin = "plugin:androidx.compose.compiler.plugins.kotlin"
    run(
        # It is over before Java's second compiler would pay off.
        java / "java", "-Xmx768m", "-XX:TieredStopAtLevel=1", "--enable-native-access=ALL-UNNAMED", "--sun-misc-unsafe-memory-access=allow",
        "-cp", compiler / "lib/kotlin-preloader.jar", "org.jetbrains.kotlin.preloading.Preloader",
        "-cp", compiler / "lib/kotlin-compiler.jar", "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler",
        "-no-stdlib", "-Xjdk-release=24", "-nowarn", "-cp", f"{path}{os.pathsep}{CLASSES}", "-d", CLASSES,
        # What Nuvio keeps internal is open to its friends.
        f"-Xfriend-paths={own}",
        f"-Xplugin={compiler / 'lib/compose-compiler-plugin.jar'}", "-P", f"{plugin}:sourceInformation=false", "-P", f"{plugin}:traceMarkersEnabled=false",
        *(file for part in ("door", "page", "streams", "advice", "home", "title") for file in sorted(HERE.glob(f"{part}/*.kt"))), *shared,
    )
    brand = CLASSES / "study" / "brand"
    brand.mkdir()
    for name in ("icon.png", "icon.ico", "wordmark.png", "launch.png", "splash.json"):
        shutil.copy(HERE.parent / "assets" / "brand" / name, brand)
    run(*javac, "-cp", CLASSES, "-d", HERE / "build/tools", *sorted(HERE.glob("tools/**/*.java")))
    run(java / "java", "-cp", os.pathsep.join(map(str, (HERE / "build/tools", CLASSES, path))), "study.agent.Collect", CLASSES)
    pack(java, "agent.jar", HERE / "manifest.mf", CLASSES, "study")
    # Only for tests/settings/check.py.
    run(*javac, "-cp", path, "-d", HERE / "build/probe", PROBE / "Probe.java")
    pack(java, "probe.jar", PROBE / "manifest.mf", HERE / "build/probe", ".")


if __name__ == "__main__":
    main()
