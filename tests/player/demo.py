#!/usr/bin/env python3
"""Makes the short video of the README from what `pictures.py FOLDER video` recorded: demo.webp, which plays in the README,
and demo.mp4. It draws the pointer and a line that says what happens. Needs ffmpeg and Pillow.

    python3 tests/player/demo.py FOLDER"""
import bisect
import json
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

WIDE, HIGH, LINE = 1280, 720, 60
RATE = 30
SAY = {
    "start": "Watch with subtitles in the language you learn",
    "word": "Point at a word to look it up",
    "card": "One click makes an Anki card",
    "second": "Point at the top for the translation",
    "list": "Every line in a list, to search and to jump",
    "settings": "Change a setting and see it at once",
}
ARROW = [(0, 0), (0, 17), (4, 13.4), (6.6, 19.4), (9.4, 18.2), (6.9, 12.4), (12.2, 12.4)]


def large(size, draw):
    """Draws at four times the size, for smooth edges."""
    image = Image.new("RGBA", (size[0] * 4, size[1] * 4))
    draw(ImageDraw.Draw(image))
    return image.resize(size, Image.LANCZOS)


def arrow(draw):
    points = [((x * 1.45 + 3) * 4, (y * 1.45 + 3) * 4) for x, y in ARROW]
    draw.polygon(points, fill="white")
    draw.line([*points, points[0], points[1]], fill="black", width=7, joint="curve")


def line(text, font):
    strip = Image.new("RGB", (WIDE, LINE), "#1D1836")
    draw = ImageDraw.Draw(strip)
    draw.rectangle((0, 0, WIDE, 1), fill="#FF5468")
    draw.text((WIDE / 2, LINE / 2 + 1), text, font=font, fill="#F5F3FF", anchor="mm")
    return strip


def main(folder):
    pictures = folder / "pictures"
    about = json.loads((pictures / "video.json").read_text())
    began = float(subprocess.check_output(["ffprobe", "-v", "error", "-show_entries", "format=start_time", "-of", "csv=p=0", pictures / "video.mkv"]))
    scenes, way = about["scenes"], about["way"]
    first, last = scenes["start"] + 0.4, scenes["end"] + 0.6
    size = (WIDE, HIGH + LINE)
    file = subprocess.check_output(["fc-match", "-f", "%{file}", "Noto Sans:semibold"], text=True)
    lines = {name: line(text, ImageFont.truetype(file, 27)) for name, text in SAY.items()}
    pointer = large((30, 36), arrow)
    clicks, moments = [w for w in way if len(w) == 4], [w[0] for w in way]

    film = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-ss", str(first - began), "-t", str(last - first), "-i", pictures / "video.mkv", "-vf", f"fps={RATE},scale={WIDE}:{HIGH}:flags=lanczos", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        stdout=subprocess.PIPE,
    )
    mp4 = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{WIDE}x{HIGH + LINE}", "-r", str(RATE), "-i", "-", "-c:v", "libx264", "-preset", "slow", "-crf", "19", "-pix_fmt", "yuv420p", "-movflags", "+faststart", folder / "demo.mp4"],
        stdin=subprocess.PIPE,
    )
    frames, i = [], 0
    while len(data := film.stdout.read(WIDE * HIGH * 3)) == WIDE * HIGH * 3:
        now = first + i / RATE
        frame = Image.new("RGB", size)
        frame.paste(Image.frombytes("RGB", (WIDE, HIGH), data))
        frame.paste(lines[[name for name in SAY if name == "start" or scenes[name] <= now][-1]], (0, HIGH))
        if place := bisect.bisect_right(moments, now):
            _, x, y, *_ = way[place - 1]
            for at, left, top, _ in clicks:
                if 0 <= (part := (now - at) / 0.45) < 1:
                    wide = round(16 + 26 * part)
                    ring = large((wide * 2, wide * 2), lambda draw: draw.ellipse((8, 8, wide * 8 - 8, wide * 8 - 8), outline=(255, 84, 104, round(255 * (1 - part))), width=14))
                    frame.paste(ring, (round(left) - wide, round(top) - wide), ring)
            frame.paste(pointer, (round(x) - 3, round(y) - 3), pointer)
        mp4.stdin.write(frame.tobytes())
        if i % 2 == 0:
            frames.append(frame)
        i += 1
    mp4.stdin.close()
    mp4.wait()
    frames[0].save(folder / "demo.webp", save_all=True, append_images=frames[1:], duration=round(2000 / RATE), loop=0, quality=int(sys.argv[2]) if len(sys.argv) > 2 else 70, method=3)
    print(len(frames), "frames,", *(f"{f.name} {f.stat().st_size / 1e6:.1f} MB" for f in (folder / "demo.webp", folder / "demo.mp4")))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
