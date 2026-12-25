"""What the checks play and look up: a small video, two subtitles for it, and a tiny dictionary."""
import array
import io
import json
import shutil
import subprocess
import wave
import zipfile
from pathlib import Path

HERE = Path(__file__).parent
VIDEO = HERE / "test.mkv"

LINES = [
    (2, 6, "昨日は友達と映画を見に行きました。", "Yesterday I went to see a movie with a friend."),
    (7, 11, "（店員）いらっしゃいませ！\n何名様ですか？", "(Clerk) Welcome! How many people?"),
    (12, 18, "食べさせられなかったら困るよね。", "It'd be a problem if I couldn't be made to eat it."),
    (19, 30, "彼女は静かに窓の外を眺めていた。", "She was quietly gazing out of the window."),
]
THIRD = [(start, end, f"Third subtitle, line {i + 1}") for i, (start, end, *_) in enumerate(LINES)]

# Expression, reading, part of speech, rule for conjugation, definitions.
WORDS = [
    ("食べる", "たべる", "v1", "v1", ["to eat"]),
    ("食べる", "たべる", "v1", "v1", ["to live on (e.g. a salary)", "to live off"]),
    ("困る", "こまる", "v5", "v5", ["to be troubled", "to be in difficulty"]),
    ("食", "しょく", "n", "", ["food", "meal"]),
    ("映画", "えいが", "n", "", ["movie", "film"]),
    ("昨日", "きのう", "n", "", ["yesterday"]),
    ("友達", "ともだち", "n", "", ["friend"]),
    ("彼女", "かのじょ", "pn", "", ["she", "her"]),
    ("静か", "しずか", "adj-na", "", ["quiet", "silent"]),
    ("静か", "しずか", "adj-na", "", ["calm", "peaceful"]),
    ("窓", "まど", "n", "", ["window"]),
    ("眺める", "ながめる", "v1", "v1", ["to gaze at"]),
    ("猫", "ねこ", "n", "", ["cat"]),
]


def srt(lines):
    time = lambda t: f"{t // 3600:02}:{t // 60 % 60:02}:{t % 60:02},000"
    return "".join(f"{i}\n{time(a)} --> {time(b)}\n{text}\n\n" for i, (a, b, text) in enumerate(lines, 1))


# A form of an irregular word only points to it, as in the dictionaries that are made from Wiktionary.
ENGLISH = [("go", "", "v", "v", ["to move from one place to another"]), ("went", "", "non-lemma", "", [["go", ["past"]]]), ("movie", "", "n", "n", ["a film"]), ("gaze", "", "v", "v", ["to look for long"])]


def dictionary(file, title, words, language=None):
    """A Yomitan dictionary with everything the popup can show. Without a language it is Japanese."""
    terms = [[word, reading, kind, rule, 10 - i, meanings, i, ""] for i, (word, reading, kind, rule, meanings) in enumerate(words)]
    meta = [["食べる", "freq", {"reading": "たべる", "frequency": 184}], ["食べる", "pitch", {"reading": "たべる", "pitches": [{"position": 2}]}]]
    kanji = [["食", "ショク ジキ", "く.う た.べる", "", ["eat", "food"], {"strokes": "9"}]]
    tags = [["v1", "partOfSpeech", 0, "Ichidan verb", 0], ["n", "partOfSpeech", 0, "noun", 0]]
    with zipfile.ZipFile(file, "w") as out:
        for name, content in {
            "index.json": {"title": title, "format": 3, "revision": "1", **({"sourceLanguage": language} if language else {})},
            "term_bank_1.json": terms, "term_meta_bank_1.json": meta, "kanji_bank_1.json": kanji, "tag_bank_1.json": tags,
        }.items():
            out.writestr(name, json.dumps(content, ensure_ascii=False))


def moment(recording):
    """Start and length of a wav recording of test.mkv, in seconds. The tone has 300 Hz at the start and 20 more every second."""
    with wave.open(io.BytesIO(recording)) as file:
        step = file.getnchannels()
        samples = array.array("h", file.readframes(file.getnframes()))[::step]
        rate = file.getframerate()
    # Encoders start and end with a little silence.
    loud = [i for i, sample in enumerate(samples) if abs(sample) > 2000]
    first, last = loud[0], loud[-1]
    waves = sum(a < 0 <= b for a, b in zip(samples[first:last], samples[first + 1:last + 1]))
    length = (last - first) / rate
    return (waves / length - 300 - 10 * length) / 20, length


def make_video(folder):
    """How test.mkv was made. Needs ffmpeg. Its tone rises, so a recording tells which moment it is from (see `moment`)."""
    for name, column in (("ja", 2), ("en", 3)):
        (folder / f"{name}.srt").write_text(srt([(line[0], line[1], line[column]) for line in LINES]), encoding="utf-8")
    subprocess.run([
        "ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=24:duration=32", "-f", "lavfi", "-i", "aevalsrc=0.4*sin(2*PI*(300*t+10*t*t)):sample_rate=48000:duration=32",
        "-i", folder / "ja.srt", "-i", folder / "en.srt", "-map", "0", "-map", "1", "-map", "2", "-map", "3",
        "-c:v", "libx264", "-preset", "veryslow", "-crf", "34", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "24k", "-c:s", "srt",
        "-metadata:s:a:0", "language=jpn", "-metadata:s:s:0", "language=jpn", "-metadata:s:s:0", "title=日本語",
        "-metadata:s:s:1", "language=eng", "-metadata:s:s:1", "title=English", "-disposition:s:0", "default", folder / "test.mkv",
    ], check=True)
    shutil.copy(folder / "test.mkv", VIDEO)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=500:duration=0.3", "-b:a", "32k", "-map_metadata", "-1", HERE / "word.mp3"], check=True)


if __name__ == "__main__":
    import tempfile

    with tempfile.TemporaryDirectory() as folder:
        make_video(Path(folder))
