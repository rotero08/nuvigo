"""Makes the pictures for the TV from what make.py has made: the icon, and the animation at the start as WebP.

    python3 assets/brand/tv.py NUVIO_TV CHROMIUM LOTTIE

NUVIO_TV is a clone of github.com/NuvioMedia/NuvioTVSmart: the way the picture is cut and moves comes from
its animation. CHROMIUM is a chrome-headless-shell, LOTTIE is lottie.min.js of github.com/airbnb/lottie-web (MIT).
Needs rsvg-convert, Pillow and Node.js.
"""

import io
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops

import make

HERE = Path(__file__).resolve().parent
BACK = (13, 13, 13)
SIZE = (512, 352)
SQUARE = 512  # how large the whole animation is drawn before it is cut

DRAW = """
import { spawn } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
const [chromium, lottie, animation, out, profile, camera] = process.argv.slice(2);
const views = JSON.parse(camera);
const [width, height] = views.size;
const child = spawn(chromium, ["--remote-debugging-port=0", "--user-data-dir=" + profile, "--force-device-scale-factor=1", "about:blank"]);
const address = await new Promise((done) => child.stderr.on("data", (d) => /ws:\\S+/.test(d) && done(String(d).match(/ws:\\S+/)[0])));
const page = (await (await fetch(address.replace("ws:", "http:").replace(/devtools.*/, "json"))).json()).find((t) => t.type === "page");
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((done) => (socket.onopen = done));
const waiting = new Map();
socket.onmessage = ({ data }) => { const m = JSON.parse(data); waiting.get(m.id)?.(m.result ?? m); };
let id = 0;
const send = (method, params = {}) => new Promise((done) => { waiting.set(++id, done); socket.send(JSON.stringify({ id, method, params })); });
const run = (expression) => send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
await run("document.body.style = 'margin:0;overflow:hidden'; document.body.innerHTML = '<div id=a style=\\"position:absolute;transform-origin:0 0;width:" + views.square + "px;height:" + views.square + "px\\"></div>'");
await run(readFileSync(lottie, "utf8"));
await run("globalThis.film = lottie.loadAnimation({ container: a, renderer: 'svg', autoplay: false, loop: false, animationData: " + readFileSync(animation, "utf8") + " }); 0");
const frames = (await run("film.totalFrames")).result.value;
for (let i = 0; i < frames; i++) {
  if (views.moves) await run("a.style.transform = 'translate(" + views.moves[i][0] + "px," + views.moves[i][1] + "px) scale(" + views.moves[i][2] + ")'");
  await run("film.goToAndStop(" + i + ", true); new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))");
  const { data } = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(out + "/" + String(i).padStart(3, "0") + ".png", Buffer.from(data, "base64"));
}
child.kill();
process.exit(0);
"""


def seen(picture):
    """The box around what is drawn."""
    back = Image.new("RGB", picture.size, BACK)
    full = back.copy()
    full.paste(picture, (0, 0), picture)
    return ImageChops.difference(full, back).convert("L").point(lambda d: 255 * (d > 40)).getbbox()


def film(first, frames):
    """An animated WebP like Nuvio's: it starts with the still picture, and every picture replaces the whole one
    before. Nuvio's tests check that, because of the decoders of older TVs."""
    chunk = lambda name, data: name + len(data).to_bytes(4, "little") + data + b"\0" * (len(data) % 2)
    low = lambda *numbers: b"".join(n.to_bytes(3, "little") for n in numbers)
    width, height = (n - 1 for n in SIZE)
    body = chunk(b"VP8X", bytes([0x12, 0, 0, 0]) + low(width, height)) + chunk(b"ANIM", bytes([*reversed(BACK), 255]) + (1).to_bytes(2, "little"))
    for i, still in enumerate([first] + [webp(f, lossless=True) for f in frames]):
        time = round((i + 1) * 1000 / 60) - round(i * 1000 / 60) if i else 68
        body += chunk(b"ANMF", low(0, 0, width, height, time) + bytes([0b10]) + still[12:])
    return b"RIFF" + (len(body) + 4).to_bytes(4, "little") + b"WEBP" + body


def webp(picture, **how):
    out = io.BytesIO()
    picture.save(out, "WEBP", method=4, **how)
    return out.getvalue()


def draw(folder, chromium, lottie, camera):
    out = folder / f"frames-{len(camera)}"
    out.mkdir()
    subprocess.run(["node", folder / "draw.mjs", chromium, lottie, HERE / "splash.json", out, folder / "profile", json.dumps(camera)], check=True)
    return [Image.open(f).convert("RGBA") for f in sorted(out.iterdir())]


def main():
    nuvio, chromium, lottie = sys.argv[1:]
    icon = subprocess.run(["rsvg-convert", "-w", "620", str(HERE / "icon.svg")], stdout=subprocess.PIPE, check=True).stdout
    icon = Image.open(io.BytesIO(icon)).convert("RGBA")
    tile = Image.new("RGB", (1080, 1080), BACK)
    tile.paste(icon, (540 - icon.width // 2, 540 - icon.height // 2), icon)
    tile.save(HERE / "tv-icon.png", optimize=True)
    # LG wants two sizes without transparency, and one picture for the start.
    for size in (80, 130):
        tile.resize((size, size), Image.LANCZOS).save(HERE / f"lg-{size}.png", optimize=True)
    start, word = Image.new("RGB", (1920, 1080), BACK), Image.open(HERE / "wordmark.png").convert("RGBA")
    word = word.resize((760, round(760 * word.height / word.width)), Image.LANCZOS)
    start.paste(word, (580, 540 - word.height // 2), word)
    start.save(HERE / "lg-splash.png", optimize=True)

    theirs = Image.open(Path(nuvio) / "assets/brand/splash.webp")
    assert theirs.size == SIZE
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary)
        (folder / "draw.mjs").write_text(DRAW)
        whole = draw(folder, chromium, lottie, {"size": [SQUARE, SQUARE], "square": SQUARE})
        assert len(whole) == theirs.n_frames
        moves = []
        for i, ours in enumerate(whole):
            theirs.seek(i)
            (left, top, right, bottom), (x, y, _, y2) = seen(theirs.convert("RGBA")), seen(ours)
            scale = (bottom - top) / (y2 - y)
            moves.append([left - x * scale, top - y * scale, scale])
        # Whole pixels make the camera shake a little.
        near = lambda i: moves[max(0, i - 2) : i + 3] if i < 48 else moves[48:]
        moves = [moves[0]] + [[round(sum(m[k] for m in near(i)) / len(near(i)), 3) for k in range(3)] for i in range(1, len(moves))]
        # Our word is wider. While it is written, the camera goes back, so that it ends in the middle and as wide as theirs.
        ours = json.loads((HERE / "splash.json").read_text())
        done = make.pace(next(layer for layer in ours["layers"] if layer["nm"] == "Symbol"))
        middle = [(left + right) / 2, (top + bottom) / 2]
        for i, (x, y, scale) in enumerate(moves):
            zoom = 1 - (1 - (right - left) / (make.SIZE[0] * SQUARE / ours["w"] * moves[-1][2])) * done(i)
            x -= make.NEXT / 2 * SQUARE / ours["w"] * done(i) * scale
            moves[i] = [round(at + (edge - at) * zoom, 3) for at, edge in zip(middle, (x, y))] + [round(scale * zoom, 5)]
        frames = draw(folder, chromium, lottie, {"size": SIZE, "square": SQUARE, "moves": moves})
    first = Image.new("RGB", SIZE, BACK)
    first.paste(frames[0], (0, 0), frames[0])
    first = webp(first, quality=95)
    (HERE / "tv-splash-first.webp").write_bytes(first)
    (HERE / "tv-splash.webp").write_bytes(film(first, frames[1:]))


if __name__ == "__main__":
    main()
