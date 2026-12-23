#!/usr/bin/env python3
"""Shows the settings page in a window on a hidden display and takes pictures of all its pages.

    python3 agent/page/preview/preview.py --nuvio DIR [THEME] [black] [narrow] [nuvio]

DIR is an unpacked Nuvio. THEME is one of Nuvio's, like OCEAN. With `nuvio` the window shows Nuvio's own settings.
Needs .toolchain/jdk and .toolchain/kotlinc. The pictures are in target/page."""
import ctypes
import json
import os
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
OUT = ROOT / "target/page"
sys.path[:0] = [str(ROOT / "tests/player"), str(HERE)]
import driver  # noqa: E402
from standin import StandIn  # noqa: E402


# A window that is not there yet is no reason to end.
CALM = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)(lambda *_: 0)


def jars(nuvio):
    return sorted(next(Path(nuvio).rglob("composeApp-desktop-*.jar")).parent.glob("*.jar"))


def build(nuvio):
    """Compiles the page and its preview against Nuvio's own files, which also opens what Nuvio keeps internal."""
    files = jars(nuvio)
    OUT.mkdir(parents=True, exist_ok=True)
    built = subprocess.run([
        ROOT / ".toolchain/kotlinc/bin/kotlinc", f"-Xplugin={ROOT}/.toolchain/kotlinc/lib/compose-compiler-plugin.jar",
        f"-Xfriend-paths={next(f for f in files if f.name.startswith('composeApp-desktop-'))}", "-cp", ":".join(map(str, files)),
        "-jvm-target", "24", "-no-stdlib", "-nowarn", "-d", OUT / "preview.jar", *sorted((ROOT / "agent/page").glob("*.kt")), HERE / "Preview.kt",
    ], check=False, env={**os.environ, "JAVA_HOME": str(ROOT / ".toolchain/jdk")})
    if built.returncode:
        sys.exit("The page does not compile against this Nuvio.")


class Preview:
    """The window, and hands to use it with."""

    def __init__(self, nuvio, url, options=(), size=(1280, 720)):
        driver.SIZE = size
        files = jars(nuvio)
        home = OUT / f"home-{os.getpid()}"
        home.mkdir(parents=True, exist_ok=True)
        self.log = open(OUT / f"preview-{os.getpid()}.txt", "wb")
        self.display = driver.Display(self.log)
        environment = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME")}
        environment |= {"HOME": str(home), "DISPLAY": self.display.name, "XDG_RUNTIME_DIR": self.display.folder, "GDK_BACKEND": "x11", "DBUS_SESSION_BUS_ADDRESS": "disabled:", "NUVIO_MEMENTO_URL": url}
        library = files[0].parent
        self.process = subprocess.Popen([
            ROOT / ".toolchain/jdk/bin/java", "-Xmx1g", f"-Duser.home={home}", f"-Dskiko.library.path={library}", f"-Dcompose.application.resources.dir={library}/resources",
            "--enable-native-access=ALL-UNNAMED", "--add-opens=java.desktop/java.awt=ALL-UNNAMED", "--add-opens=java.desktop/sun.awt.X11=ALL-UNNAMED",
            "-cp", ":".join([str(OUT / "preview.jar"), *map(str, files)]), "nuviomemento.page.preview.PreviewKt", *options,
        ], env=environment, cwd=home, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, start_new_session=True)
        self.hands = driver.Real(self.display.name)
        self.hands.x11.XSetErrorHandler(CALM)
        for _ in range(60):
            if self.process.poll() is not None:
                break
            window = next((n for n in self.tree() if "width" in n), {})
            if (window.get("width"), window.get("height"), window.get("active")) == (*size, True):
                return
            self.hands.fill()
        self.close()
        sys.exit(f"The window did not open, see {self.log.name}")

    def tree(self):
        """What is on the screen: texts with their places, and what has the focus."""
        try:
            self.process.stdin.write(b"\n")
            self.process.stdin.flush()
        except BrokenPipeError:
            return []
        for line in self.process.stdout:
            if line.startswith(b"tree "):
                return json.loads(line[5:])
        return []

    def find(self, text, exact=True, wait=3.0, last=False):
        until = time.time() + wait
        while True:
            found = [n for n in self.tree() if "text" in n and (text in n["text"].split("\n") if exact else text in n["text"])]
            if found or time.time() > until:
                return found[-1 if last else 0] if found else None
            time.sleep(0.1)

    def click(self, text, exact=True, last=False):
        node = self.find(text, exact, last=last)
        if node is None:
            raise AssertionError(f"{text!r} is not on the screen: {[n.get('text') for n in self.tree()]}")
        self.hands.move(node["x"], node["y"])
        self.hands.click()
        time.sleep(0.35)

    def picture(self, name):
        self.hands.picture(OUT / f"{name}.png")

    def close(self):
        driver.end(self.process)
        self.display.close()
        self.log.close()


def main():
    options = sys.argv[1:]
    nuvio = options.pop(options.index("--nuvio") + 1) if "--nuvio" in options else None
    options = [o for o in options if o != "--nuvio"]
    if not nuvio:
        sys.exit(__doc__)
    if "--built" not in options:
        build(nuvio)
    options = [o for o in options if o != "--built"]
    program = StandIn()
    name = "-".join(options) or "white"
    # High enough to see a whole page at once.
    preview = Preview(nuvio, program.url, options, (820, 1300) if "narrow" in options else (1280, 1300))
    try:
        preview.picture(f"{name}-0")
        if "nuvio" not in options:
            for number, page in enumerate(program.pages, 1):
                preview.click(page["title"], last=True)
                preview.hands.move(5, 5)
                time.sleep(0.4)
                preview.picture(f"{name}-{number}-{page['id']}")
                preview.hands.key("Escape")
                time.sleep(0.6)
    finally:
        preview.close()
    print(f"pictures: {OUT}/{name}-*.png")


if __name__ == "__main__":
    main()
