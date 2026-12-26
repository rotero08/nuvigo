"""Makes every picture of the brand from the shapes in this file: the icons, the wordmark, the
logo for GitHub and the animation at the start.

    python3 assets/brand/make.py NUVIO_SOURCE FONTS

NUVIO_SOURCE is a clone of github.com/NuvioMedia/NuvioDesktop: the outline of the triangle, the
letters and the start animation come from there (GPL-3.0). FONTS is a folder with
MPLUSRounded1c-Black.ttf (OFL-1.1). Needs rsvg-convert, Pillow and fontTools. The results are
part of the repository, so nobody needs this to build the program.
"""

import io
import json
import re
import struct
import subprocess
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image

HERE = Path(__file__).resolve().parent
GITHUB = HERE.parent.parent / ".github/assets"

# ---- The mark: Nuvio's play triangle as a rice ball on its side, with あ on the seaweed ----

# x from -132 to 181, y from -172 to 172, like in Nuvio's animation.
BODY = "M-132 -112.86C-132 -159 -84 -187.2 -43.83 -164L151.63 -51.14C191.2 -28.3 191.2 28.3 151.63 51.14L-43.83 164C-84 187.2 -132 159 -132 112.86Z"
LEFT = "M-132 -112.86C-98 -116 6 -121 49.5 -40.13C20 -34 -10 -22 -40 0C-86 33 -108 80 -112 157C-124.5 146.5 -132 130.9 -132 112.86Z"
FOLD = "M-114.87 154.65C-116.08 135.41 -115.82 106.36 -108.46 75.92C-104 57 -96 38 -84 20L-52 20C-88 76 -79.18 138.34 -71.9 171.92C-87.79 172.32 -103.36 165.88 -114.87 154.65Z"
SHADE = (
    "M-121.67 -145.99C-115.26 -145.63 -107.09 -144.92 -97.84 -143.56C-80.64 -140.89 -59.95 -136.56 -39.37 -128.94C-9.47 -117.9 19.76 -99.41 36.81 -68.41"
    "C42.43 -59.44 45.5 -49.5 49.5 -40.13C14.15 -120.81 -100.22 -115.74 -132 -112.86C-132 -125.13 -128.14 -136.88 -121.67 -145.99Z"
)
LIGHT = (
    "M-121.67 -145.99C-105.29 -170.47 -72.13 -180.34 -43.83 -164C21.32 -126.38 86.47 -88.76 151.63 -51.14C155.35 -48.99 158.47 -46.74 161.37 -44.12"
    "C144.54 -45.56 128.72 -46.13 114.12 -46.02C90.95 -45.96 69.11 -43.96 49.5 -40.13C45.5 -49.5 42.43 -59.44 36.81 -68.41C19.76 -99.41 -9.47 -117.9 -39.37 -128.94"
    "C-59.95 -136.56 -80.64 -140.89 -97.84 -143.56C-107.09 -144.92 -115.26 -145.63 -121.67 -145.99Z"
)
SEAWEED = (-132, -62, 18, 62, 26)  # left, top, right, bottom, and the roundness on the right
LETTER = (92, -56, 0)  # how high, and where its middle is
# Icons of up to 32 pixels get a larger letter.
SMALL = ((-132, -76, 44, 76, 30), (118, -43, 0))

# From where to where each colour runs, and its stops.
COLORS = {
    "body": ((-60, -60), (110, 110), ["#e0357f", "#ff5468", "#ff9a5c"]),
    "left": ((-130, -110), (10, 10), ["#7a2bd6", "#dc3a8f"]),
    "fold": ((-100, 170), (-40, 20), ["#5b1fae", "#a42a9c"]),
    "shade": ((-53, 28), (55, -29), ["#8f35d9", "#f062a6"]),
    "light": ((-21, 12), (133, -79), ["#ff8db4", "#ffd9e4"]),
    "seaweed": ((-132, -62), (20, 62), ["#2b1150", "#150726"]),
    "go": ((395, -96), (707, 72), ["#ff6fa8", "#ff5468", "#ff9a5c"]),
}


def number(value):
    return f"{value:.2f}".rstrip("0").rstrip(".")


def seaweed(left, top, right, bottom, r):
    return f"M{left} {top}H{right - r}Q{right} {top} {right} {top + r}V{bottom - r}Q{right} {bottom} {right - r} {bottom}H{left}Z"


def letter(font, character, height, cx, cy):
    """The outline of a character, by the size and the middle of what is seen of it."""
    glyphs = font.getGlyphSet()
    glyph = glyphs[font.getBestCmap()[ord(character)]]
    bounds = BoundsPen(glyphs)
    glyph.draw(bounds)
    x0, y0, x1, y1 = bounds.bounds
    k = height / max(x1 - x0, y1 - y0)
    pen = SVGPathPen(glyphs, ntos=number)
    glyph.draw(TransformPen(pen, (k, 0, 0, -k, cx - k * (x0 + x1) / 2, cy + k * (y0 + y1) / 2)))
    return pen.getCommands()


def gradients(names):
    out = ""
    for name in names:
        (x1, y1), (x2, y2), colors = COLORS[name]
        stops = "".join(f'<stop offset="{number(i / (len(colors) - 1))}" stop-color="{c}"/>' for i, c in enumerate(colors))
        out += f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{stops}</linearGradient>'
    return out


def mark(font, strip=SEAWEED, character=LETTER):
    shapes = [("body", BODY), ("left", LEFT), ("fold", FOLD), ("shade", SHADE), ("light", LIGHT), ("seaweed", seaweed(*strip))]
    drawn = "".join(f'<path fill="url(#{name})" d="{path}"/>' for name, path in shapes)
    return drawn + f'<path fill="#fff" d="{letter(font, "あ", *character)}"/>'


def svg(box, inside):
    used = [name for name in COLORS if f"url(#{name})" in inside]
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}"><defs>{gradients(used)}</defs>{inside}</svg>\n'


def picture(text, width):
    return subprocess.run(["rsvg-convert", "-w", str(width)], input=text.encode(), stdout=subprocess.PIPE, check=True).stdout


# ---- NUVIGO: Nuvio's own letters, and GO in the colours of the mark ----

LETTERS = "NUVI"
# The G is the O of NUVIO, open on the right and with a bar. It stands where the O was.
G = (
    "M508.79 -65.12C507.19 -65.98 505.54 -66.79 503.84 -67.56C491.86 -72.97 478.19 -75.59 462.85 -75.59C447.71 -75.59 434.04 -72.8 422.06 -67.39"
    "C410.07 -61.97 400.61 -54.29 393.88 -44.69C386.95 -35.09 383.58 -24.09 383.58 -11.7C383.58 0.52 386.95 11.35 393.88 20.95"
    "C400.61 30.55 410.07 38.06 422.06 43.47C434.04 48.88 447.5 51.5 462.43 51.5C477.77 51.5 491.65 48.71 503.84 43.29C515.83 37.88 525.29 30.38 532.23 20.77"
    "C538.96 11.17 542.32 0.35 542.32 -12.05C542.32 -13.91 542.24 -15.74 542.09 -17.54C541.7 -20.52 539.45 -22.5 536.45 -22.5L473 -22.5C470 -22.5 468 -20.5 468 -17.5"
    "L468 -2.5C468 0.5 470 2.5 473 2.5L495.28 2.5C496.78 2.5 497.28 3.37 496.54 4.67C496.39 4.92 496.23 5.17 496.07 5.41C492.7 10.47 488.08 14.32 482.19 16.93"
    "C476.3 19.73 469.78 21.12 462.64 21.12C455.49 21.12 448.97 19.73 443.29 16.93C437.62 14.32 432.99 10.47 429.84 5.41C426.47 0.35 424.79 -5.41 424.79 -11.87"
    "C424.79 -18.51 426.47 -24.27 429.84 -29.33C432.99 -34.39 437.62 -38.23 443.29 -41.03C448.97 -43.64 455.49 -45.04 462.85 -45.04C469.99 -45.04 476.51 -43.64 482.4 -41.03"
    "C482.9 -40.78 483.39 -40.53 483.88 -40.27C486.41 -38.67 489.52 -39.02 491.64 -41.14L509.58 -59.08C511.7 -61.2 511.39 -63.62 508.79 -65.12Z"
)
MIDDLE = (462.95, -12.05)  # of the G
NEXT = 176.74  # from the G to the O after it
SIZE = (1262, 344)  # of the wordmark. Nuvio's is 1085 wide


def static(path, right=0):
    """The last form of a path in the animation."""
    keys = path["ks"]["k"]
    return outline(keys[-1]["s"][0] if isinstance(keys, list) else keys, right)


def outline(shape, right=0):
    v, i, o = ([[x + move, y] for x, y in shape[part]] for part, move in (("v", right), ("i", 0), ("o", 0)))
    out = f"M{number(v[0][0])} {number(v[0][1])}"
    for a in range(len(v)):
        b = (a + 1) % len(v)
        points = [v[a][0] + o[a][0], v[a][1] + o[a][1], v[b][0] + i[b][0], v[b][1] + i[b][1], *v[b]]
        out += "C" + " ".join(map(number, points))
    return out + "Z"


def wordmark(font, animation, ink):
    layers = {layer["nm"]: layer for layer in animation["layers"]}
    letters = "".join(f'<path fill="{ink}" d="{static(layers[c]["shapes"][0])}"/>' for c in LETTERS)
    go = f'<path fill="url(#go)" d="{G}{static(layers["O"]["shapes"][0], NEXT)}"/>'
    return f'<g transform="translate(132 172)">{mark(font)}</g><g transform="translate(542.5 172)">{letters}{go}</g>'


# ---- The animation at the start: Nuvio's movement in our colours, and then the rice ball ----

EASE = {"i": {"x": [0.4], "y": [1]}, "o": {"x": [0.3], "y": [0]}}
PARTS = {"Indigo": "left", "Iris": "body", "Aqua": "light", "Lower fold": "fold", "Upper fold": "shade"}


def contours(path):
    """An SVG path with absolute commands in the way Lottie writes it: corners, and the handles from each corner."""
    out, at, tokens = [], (0.0, 0.0), re.findall(r"[MLHVQCZ]|-?[\d.]+", path)
    take = lambda n: [float(tokens.pop(0)) for _ in range(n)]
    command = None
    while tokens:
        if tokens[0].isalpha():
            command = tokens.pop(0)
        if command == "Z":
            continue
        if command == "M":
            at = tuple(take(2))
            out.append({"c": True, "v": [list(at)], "i": [[0, 0]], "o": [[0, 0]]})
            command = "L"
            continue
        a = b = None
        if command == "C":
            a, b = take(2), take(2)
        elif command == "Q":
            q = take(2)
        x = take(1)[0] if command != "V" else at[0]
        y = take(1)[0] if command != "H" else at[1]
        if command == "Q":
            a, b = ([p + 2 / 3 * (c - p) for p, c in zip(end, q)] for end in (at, (x, y)))
        shape = out[-1]
        shape["o"][-1] = [a[0] - at[0], a[1] - at[1]] if a else [0, 0]
        shape["v"].append([x, y])
        shape["i"].append([b[0] - x, b[1] - y] if b else [0, 0])
        shape["o"].append([0, 0])
        at = (x, y)
    for shape in out:
        # The last corner is the first one again.
        if len(shape["v"]) > 1 and max(abs(p - q) for p, q in zip(shape["v"][0], shape["v"][-1])) < 0.01:
            shape["i"][0] = shape["i"].pop()
            shape["v"].pop()
            shape["o"].pop()
        for part in "vio":
            shape[part] = [[round(x, 2), round(y, 2)] for x, y in shape[part]]
    return out


def still(value):
    return {"a": 0, "k": value}


def moving(*keys):
    """From (frame, value) pairs."""
    return {"a": 1, "k": [{"t": t, "s": value, **EASE} for t, value in keys]}


def gradient(name):
    start, end, colors = COLORS[name]
    stops = []
    for i, color in enumerate(colors):
        stops += [round(i / (len(colors) - 1), 4), *(round(int(color[k : k + 2], 16) / 255, 4) for k in (1, 3, 5))]
    return {"ty": "gf", "nm": name, "o": still(100), "r": 1, "t": 1, "s": still(list(start)), "e": still(list(end)), "g": {"p": len(colors), "k": still(stops)}}


def fill(color):
    return {"ty": "fl", "nm": "fill", "o": still(100), "r": 1, "c": still([*(round(int(color[k : k + 2], 16) / 255, 4) for k in (1, 3, 5)), 1])}


def layer(name, number, shapes, paint, opacity, frames, parent=None, position=None, anchor=(0, 0), scale=None):
    paths = [shape if "ks" in shape else {"ty": "sh", "nm": name, "ks": still(shape)} for shape in shapes]
    out = {"ddd": 0, "ty": 4, "nm": name, "ind": number, "sr": 1, "ip": 0, "op": frames, "st": 0, "bm": 0, "shapes": [*paths, paint]}
    out["ks"] = {
        "a": still([*anchor, 0]),
        "o": opacity,
        "r": still(0),
        "s": scale or still([100, 100, 100]),
        "p": position or still([*anchor, 0]),
    }
    return {**out, "parent": parent} if parent else out


def pace(symbol):
    """How far the mark is on its way to the left, from 0 to 1 for a frame."""
    way = [(key["t"], key["s"][0]) for key in symbol["ks"]["p"]["k"]]
    start, end = way[0][1], way[-1][1]

    def done(frame):
        after = next((n for n, (t, _) in enumerate(way) if t >= frame), len(way) - 1)
        (t1, x1), (t2, x2) = way[max(0, after - 1)], way[after]
        x = x2 if t1 == t2 or frame >= t2 else x1 + (x2 - x1) * (frame - t1) / (t2 - t1)
        return min(1, max(0, (start - x) / (start - end)))

    return done


def to_the_left(layers):
    """GO is wider than O. So everything goes a little further to the left than in Nuvio's animation, and ends in the middle."""
    done = pace(layers["Symbol"])
    for name in ("Symbol", *LETTERS, "O"):
        for key in layers[name]["ks"]["p"]["k"]:
            key["s"][0] = round(key["s"][0] - NEXT / 2 * done(key["t"]), 2)


def splash(animation, font):
    frames = animation["op"]
    layers = {one["nm"]: one for one in animation["layers"]}
    symbol = layers["Symbol"]["ind"]
    to_the_left(layers)
    for part, name in PARTS.items():
        # Where the colours run moves with the part, so only the colours are ours.
        paint = next(s for s in layers[part]["shapes"] if s["ty"] == "gf")
        ours = gradient(name)
        stops, colors = paint["g"]["p"], COLORS[name][2]
        steps = [i / (stops - 1) * (len(colors) - 1) for i in range(stops)]
        k = []
        for i, step in enumerate(steps):
            low = min(int(step), len(colors) - 2)
            mix = [int(colors[low][c : c + 2], 16) * (1 - step + low) + int(colors[low + 1][c : c + 2], 16) * (step - low) for c in (1, 3, 5)]
            k += [round(i / (stops - 1), 4), *(round(c / 255, 4) for c in mix)]
        paint["g"]["k"] = still(k)
        paint["nm"] = ours["nm"]
    layers["Play"]["ks"]["o"] = moving((22, [100]), (28, [0]))
    # GO comes when the wave that writes the letters has reached its place, first the G and then the O.
    o, second = layers["O"], static(layers["O"]["shapes"][0], NEXT)
    g = json.loads(json.dumps(o)) | {"nm": "G", "ind": 50}
    animation["layers"].insert(animation["layers"].index(o), g)
    for one, path, right, t in ((g, G, 0, 51), (o, second, NEXT, 54)):
        middle = (round(MIDDLE[0] + right, 2), MIDDLE[1])
        one["shapes"] = [*({"ty": "sh", "nm": one["nm"], "ks": still(part)} for part in contours(path)), gradient("go")]
        for key in one["ks"]["p"]["k"]:
            key["s"] = [round(key["s"][0] + middle[0], 2), round(key["s"][1] + middle[1], 2), 0]
        grow = moving((t, [55, 55, 100]), (t + 10, [106, 106, 100]), (t + 15, [100, 100, 100]))
        one["ks"] |= {"a": still([*middle, 0]), "o": moving((t, [0]), (t + 6, [100])), "s": grow}
    # When the parts have come together, the whole shape covers them: it has no hole in the middle.
    whole = moving((22, [0]), (28, [100]))
    left, top, right, bottom, r = SEAWEED
    strip = {"ty": "sh", "nm": "seaweed", "ks": {"a": 1, "k": []}}
    for t, edge in [(24, left + 2 * r), (34, right)]:
        strip["ks"]["k"].append({"t": t, "s": contours(seaweed(left, top, edge, bottom, r)), **EASE})
    character = letter(font, "あ", *LETTER)
    middle = LETTER[1:]
    grow = moving((29, [40, 40, 100]), (36, [108, 108, 100]), (40, [100, 100, 100]))
    top_first = [
        layer("Letter", 40, contours(character), fill("#ffffff"), moving((29, [0]), (33, [100])), frames, symbol, None, middle, grow),
        layer("Seaweed", 41, [strip], gradient("seaweed"), moving((24, [0]), (27, [100])), frames, symbol),
        *(
            layer(name.title(), 42 + i, contours(path), gradient(name), whole, frames, symbol)
            for i, (name, path) in enumerate([("light", LIGHT), ("shade", SHADE), ("fold", FOLD), ("left", LEFT), ("body", BODY)])
        ),
    ]
    animation["layers"] = top_first + animation["layers"]
    return animation


def first_frame(animation):
    """What the animation starts with. Nuvio shows it as a picture until the animation is loaded."""
    layers = {one["nm"]: one for one in animation["layers"]}
    first = lambda value: value["k"][0]["s"] if isinstance(value["k"], list) and isinstance(value["k"][0], dict) else value["k"]
    x, y, scale = *first(layers["Symbol"]["ks"]["p"])[:2], first(layers["Symbol"]["ks"]["s"])[0] / 100
    colors, drawn = "", ""
    for part, name in [*PARTS.items(), ("Play", None)]:
        shape = next(s for s in layers[part]["shapes"] if s["ty"] == "sh")["ks"]["k"]
        shape = shape[0]["s"][0] if isinstance(shape, list) else shape
        if name:
            paint = next(s for s in layers[part]["shapes"] if s["ty"] == "gf")
            (x1, y1), (x2, y2) = first(paint["s"])[:2], first(paint["e"])[:2]
            stops = "".join(f'<stop offset="{number(i / (len(COLORS[name][2]) - 1))}" stop-color="{c}"/>' for i, c in enumerate(COLORS[name][2]))
            colors += f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{stops}</linearGradient>'
        drawn += f'<path fill="{f"url(#{name})" if name else "#fff"}" d="{outline(shape)}"/>'
    size = animation["w"]
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}"><defs>{colors}</defs><g transform="translate({x} {y}) scale({scale})">{drawn}</g></svg>'


# ---- Files with several sizes ----


def ico(text, small, sizes):
    pictures = [picture(small if size <= 32 else text, size) for size in sizes]
    head, at = struct.pack("<HHH", 0, 1, len(sizes)), 6 + 16 * len(sizes)
    for size, data in zip(sizes, pictures):
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    return head + b"".join(pictures)


def icns(text, small):
    kinds = [(b"icp4", 16), (b"icp5", 32), (b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256), (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024)]
    parts = b""
    for kind, size in kinds:
        data = picture(small if size <= 32 else text, size)
        parts += kind + struct.pack(">I", len(data) + 8) + data
    return b"icns" + struct.pack(">I", len(parts) + 8) + parts


def main():
    source, font = Path(sys.argv[1]), TTFont(Path(sys.argv[2]) / "MPLUSRounded1c-Black.ttf")
    animation = json.loads((source / "composeApp/src/commonMain/composeResources/files/splash.json").read_text())
    # As much of the square as Nuvio's own icon fills.
    icon, small = (svg("-150.2 -174.7 349.4 349.4", mark(font, *how)) for how in ((), SMALL))
    (HERE / "icon.svg").write_text(icon)
    (HERE / "icon.png").write_bytes(picture(icon, 256))
    (HERE / "icon-large.png").write_bytes(picture(icon, 1024))
    ground = '<rect x="-215.5" y="-240" width="480" height="480"/>'
    (HERE / "icon-square.png").write_bytes(picture(svg("-215.5 -240 480 480", ground + mark(font)), 512))  # for the source of iPhone apps
    (HERE / "icon.ico").write_bytes(ico(icon, small, [16, 20, 24, 32, 40, 48, 64, 128, 256]))
    (HERE / "icon.icns").write_bytes(icns(icon, small))
    width, height = SIZE
    (HERE / "wordmark.png").write_bytes(picture(svg(f"0 0 {width} {height}", wordmark(font, animation, "#fff")), width))
    for name, ink in [("dark", "#fff"), ("light", "#16161a")]:
        (GITHUB / f"logo-{name}.svg").write_text(svg(f"0 0 {width} {height}", wordmark(font, animation, ink)))
    (HERE / "launch.png").write_bytes(picture(first_frame(animation), 588))
    (HERE / "splash.json").write_text(json.dumps(splash(animation, font), ensure_ascii=False, separators=(",", ":")))
    assert Image.open(io.BytesIO((HERE / "wordmark.png").read_bytes())).size == SIZE


if __name__ == "__main__":
    main()
