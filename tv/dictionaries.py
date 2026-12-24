#!/usr/bin/env python3
"""Makes the small dictionary of the TV from the ones that Nuvigo has on this computer.

A popup on a TV has to be read from the sofa without scrolling, so every dictionary is shortened to its
explanations, without examples and remarks. JMdict says which words there are, JMnedict adds names. The others
wait until they are chosen on the TV, except for the shortest one in Japanese. Kanji dictionaries stay out.

    tv/dictionaries.py OUT            the folder for the files

The files are blocks of sorted lines, each one packed with deflate. index.json says where a block is, so
the TV reads one or two small blocks for a word:

    k   by how a word is written or read:  key TAB word TAB word ...
    d   meanings, the most common words first, so that nearly all lines need the same few blocks
    n   names
    m0- m1- ...  the other dictionaries:  spelling TAB reading|meaning|meaning TAB ...  or  spelling TAB =spelling

known.bin, names.bin and m0own.bin (words that JMdict does not have) are Bloom filters: they say without
reading a block that a word does not exist.
"""

import argparse
import collections
import json
import multiprocessing
import re
import sqlite3
import sys
import tomllib
import zlib
from compression import zstd
from pathlib import Path

HOME = Path.home()
CLASSES = {"v1": 1, "v5": 2, "vk": 4, "vs": 8, "vz": 16, "adj-i": 32}
SMALL = 64  # particles and the like, which the remote skips
# What a word is, said shortly. The order decides which ones are shown when there are many.
KINDS = [
    ("verb", ("v1", "v1-s", "v5", "vk", "vs-i", "vs-s", "vz", "vn", "vr")),
    ("adjective", ("adj-i", "adj-ix", "adj-na", "adj-ku", "adj-shiku", "adj-t", "adj-f", "adj-nari")),
    ("noun", ("n", "adj-no", "n-suf", "n-pref", "vs", "vs-c")),
    ("adverb", ("adv", "adv-to")),
    ("pronoun", ("pn",)),
    ("before nouns", ("adj-pn",)),
    ("particle", ("prt",)),
    ("auxiliary", ("aux", "aux-v", "aux-adj", "cop")),
    ("conjunction", ("conj",)),
    ("exclamation", ("int",)),
    ("counter", ("ctr",)),
    ("number", ("num",)),
    ("suffix", ("suf",)),
    ("prefix", ("pref",)),
    ("phrase", ("exp", "id", "proverb")),
]
NOTES = {
    "col": "casual", "sl": "slang", "net-sl": "net slang", "m-sl": "manga slang", "vulg": "vulgar", "derog": "insulting", "hon": "honorific",
    "hum": "humble", "pol": "polite", "fam": "familiar", "chn": "child's word", "joc": "joking", "fem": "female speech", "male": "male speech",
    "on-mim": "sound word", "abbr": "short form", "dated": "dated", "euph": "euphemism", "ksb": "Kansai", "yoji": "four-kanji word", "poet": "poetic",
}
# Grammar that JMdict lists as phrases. んだ alone would be a dialect word for "that's right".
ENDINGS = {"のだ", "のです", "んだ", "んです"}
OLD = {"arch", "obs", "rare", "hist", "poet", "dated"}
NAMES = {
    "surname": "surname", "fem": "female name", "masc": "male name", "given": "given name", "place": "place", "person": "person",
    "station": "station", "company": "company", "organization": "organization", "product": "product", "work": "title of a work",
    "char": "character", "unclass": "name", "myth": "myth", "group": "group", "serv": "service", "ship": "ship", "obj": "thing",
}


class Dictionary:
    def __init__(self, path):
        self.path = path
        self.db = sqlite3.connect(f"file:{path}?mode=ro&immutable=1", uri=True)
        value = lambda key: (self.db.execute("select value from info where key = ?", [key]).fetchone() or [None])[0]
        self.info = json.loads(value("info"))
        self.title = self.info["title"]
        packing = value("packing")
        self.packing = zstd.ZstdDict(packing) if packing else None

    def glossary(self, blob):
        return json.loads(zstd.decompress(blob, zstd_dict=self.packing) if blob[:4] == b"\x28\xb5\x2f\xfd" else blob)


def text_of(node):
    if isinstance(node, str):
        return node
    if isinstance(node, list):
        return "".join(map(text_of, node))
    return text_of(node.get("content", "")) if isinstance(node, dict) else ""


def parts(node, wanted, out):
    """Every part of an entry that is marked as `wanted`, for example its list of translations."""
    if isinstance(node, list):
        for item in node:
            parts(item, wanted, out)
    elif isinstance(node, dict):
        if isinstance(node.get("data"), dict) and node["data"].get("content") == wanted:
            out.append(node)
        else:
            parts(node.get("content", ""), wanted, out)
    return out


def translations(glossary):
    out = []
    for wanted in ("glossary", "infoGlossary"):
        for part in parts(glossary, wanted, []):
            items = part.get("content", "")
            out += [text_of(i).strip() for i in (items if isinstance(items, list) else [items])]
        if out:
            break
    if not out and not parts(glossary, "formsTable", []):
        see = parts(glossary, "references", [])
        links = re.findall(r"[぀-ヿ㐀-鿿々]+", text_of(see[0])) if see else []
        out = [f"→ {links[0]}"] if links else [g for g in glossary if isinstance(g, str)]
    return [shorten(t) for t in out if t]


def shorten(text):
    """An example in brackets goes when the translation is long without it."""
    if len(text) > 44:
        text = re.sub(r"\s*\((?:e\.g\.|i\.e\.|esp\.|usu\.|also|incl\.)[^)]*\)", "", text) or text
    if len(text) > 90:
        text = text[:88].rsplit(" ", 1)[0].rstrip(",;") + "…"
    return text.replace("\t", " ").replace("\n", " ").replace("|", "/")


def describe(tags):
    kinds = [name for name, members in KINDS if any(t in members or (name == "verb" and t.startswith("v5")) for t in tags)]
    if "verb" in kinds:
        how = [word for tag, word in (("vt", "transitive"), ("vi", "intransitive")) if tag in tags]
        kinds[0] = f"{how[0]} verb" if len(how) == 1 else "verb"
        kinds = [k for k in kinds if k != "noun"]
    elif "vs" in tags and "noun" in kinds:
        kinds[kinds.index("noun")] = "noun, する verb"
    if "exp" in tags:
        kinds = ["phrase"]
    notes = [NOTES[t] for t in tags if t in NOTES] + (["old"] if "arch" in tags or "obs" in tags else [])
    return ", ".join(kinds[:2]), ", ".join(notes[:2])


# ---- Dictionaries with explanations in Japanese ----

SKIP = {"ルビG", "ルビ", "用例G", "用例", "言換M", "同意語M", "表外字マーク", "footer", "parent-link", "read-more-link", "series"}
SENSE = {"語義", "語義G"}
EXPLAINS = {"語釈", "definition", "意味", "summary"}
NUMBER = r"[①-⑳㉑-㉟❶-❿㊀-㊉㋐-㋾]"
AFTER = re.compile(r"^(?:\[(?:補説|用法|類語|派生|下接|可能|下接句)|類義語|参考|➜|◆|◇)")


def plain(node):
    """The text without examples and without small readings."""
    if isinstance(node, str):
        return node
    if isinstance(node, list):
        return "".join(map(plain, node))
    if not isinstance(node, dict) or node.get("tag") in ("rt", "rp"):
        return ""
    data = node.get("data") or {}
    return "" if (data.get("name") or data.get("pixiv")) in SKIP else plain(node.get("content", ""))


def marked(node, out):
    """The explanations of an entry whose parts have names. A sense is [explanation, what it refers to]."""
    if isinstance(node, list):
        for item in node:
            marked(item, out)
    elif isinstance(node, dict):
        data = node.get("data") or {}
        name = data.get("name") or data.get("pixiv")
        if name in EXPLAINS:
            out[-1][0] += plain(node)
        elif name == "参照G":
            out[-1][1] = out[-1][1] or plain(node)
        elif name == "definitions":
            items = listed(node, []) or [part for part in node["content"][1:]]  # after its title
            out += [[text, ""] for item in items if (text := plain(item))]
        elif name not in SKIP:
            if name in SENSE:
                out.append(["", ""])
            marked(node.get("content", ""), out)
    return out


def listed(node, out):
    if isinstance(node, list):
        for item in node:
            listed(item, out)
    elif isinstance(node, dict):
        out.append(node) if node.get("tag") == "li" else listed(node.get("content", ""), out)
    return out


def written(text):
    """The explanations of an entry that is only text: numbered, with examples in 「」 and remarks at the end."""
    out = [""]
    for i, line in enumerate(text.split("\n")):
        line = line.strip()
        if AFTER.match(line):
            break
        if not line or (i == 0 and re.search(r"【.*】$|^[ぁ-ゖァ-ヺー・‐／ ]+$", line)) or re.match(r"^[「〈（［《]?[^」]*」?〈[^〉]*〉$", line):
            continue
        line = re.sub(r"^(?:［[^］]*］|《[^》]*》|\((?:スル|形動[^)]*)\))+\s*", "", line)
        if re.match(NUMBER, line):
            out.append("")
            line = re.sub(rf"^(?:{NUMBER}\s*)+", "", line)
        if not line.startswith("「") or not out[-1]:
            out[-1] += line
    # What stands before the first number is about the form of the word.
    return out[1:] if len(out) > 1 else out


def tidy(text):
    """The first sentence, and the second one when both are short."""
    text = re.sub(r"\u2009?\([ぁ-ゖァ-ヺー・]+\)\u2009?", "", text)
    text = re.sub(r"[△▽▼︿×]|\s+", lambda m: " " if m[0].isspace() else "", text).replace("|", "／").strip()
    text = re.sub(r"(?<=[。）])[⇔↔→⇨☞].*$", "", text)
    text = re.sub(r"(?:「[^」]*[―━][^」]*」[・／]?)+", "", text)
    if text.startswith("「") and text.endswith("」") and text.count("「") == 1:
        return ""
    sentences = re.findall(r"[^。]+。?[」）〕]*", text)
    out = sentences[0] if sentences else ""
    if len(sentences) > 1 and len(out) + len(sentences[1]) <= 56:
        out += sentences[1]
    out = out.strip()
    if len(out) > 96:
        cut = max(out.rfind("、", 40, 94), out.rfind("）", 40, 94))
        out = out[: cut if cut > 0 else 94].rstrip("、") + "…"
    return out.removesuffix("。") if out.count("。") == 1 else out


def explanations(glossary, most=8):
    senses = marked(glossary, [["", ""]])
    out = [tidy(text) or tidy(see).replace("⇨", "→") for text, see in senses]
    links = [g for g in glossary if isinstance(g, dict) and isinstance(g.get("content"), dict) and g["content"].get("tag") == "a"]
    if not any(out) and len(links) < 2:  # a list of idioms explains nothing
        out = [tidy(text) for text in written("\n".join(plain(g) if not isinstance(g, str) else g for g in glossary))]
    return list(dict.fromkeys(t for t in out if t and "を参照" not in t))[:most]


def explained(dictionary, siblings):
    """By spelling: reading|sense|sense for each entry, or =spelling where another one of the same word has it."""
    out, known, cache = collections.defaultdict(list), set(), {}
    for expression, reading, blob in dictionary.db.execute("select expression, reading, glossary from term order by id"):
        if blob not in cache:
            cache[blob] = "|".join(explanations(dictionary.glossary(blob)))
        reading = (reading or expression).translate(KANA)
        if not cache[blob] or "\t" in expression or "\n" in expression:
            continue
        line = f"{'' if reading == expression else reading}|{cache[blob]}"
        if line not in out[expression] and len(out[expression]) < 6:
            out[expression].append(line)
            known.add((expression, reading))
    for group in siblings:
        there = next((pair for pair in group if pair in known), None)
        for pair in group if there else ():
            if pair[0] not in out:
                out[pair[0]] = [f"={there[0]}"]
    return out


def add(work):
    """One of the other dictionaries, in a process of its own."""
    out, i, path, on = work
    dictionary = Dictionary(path)
    lines = explained(dictionary, SHARED["siblings"])
    # Words that JMdict does not have are found when they are written in kanji or katakana only.
    own = [w for w in lines if w not in SHARED["keys"] and re.fullmatch(r"[㐀-鿿々ァ-ヺー]{2,14}", w)]
    (out / f"m{i}own.bin").write_bytes(bloom(own, 1 << max(13, (len(own) * 12).bit_length())))
    language = "en" if dictionary.title.startswith(ENGLISH) else "ja"
    count = sum(1 for v in lines.values() if v[0][0] != "=")
    return {"id": short(dictionary.title), "language": language, "on": on, "words": count, "k": sorted_blocks(out, f"m{i}-", lines)}


SHARED = {}


def words(dictionary):
    """(word, reading, classes, score, meanings), the rows of one entry put together again."""
    current, senses, meta = None, [], None
    columns = "expression, reading, tags, rules, score, glossary"
    for expression, reading, tags, rules, score, blob in dictionary.db.execute(f"select {columns} from term order by id"):
        tags = tags.split()
        if "forms" in tags:
            continue
        number = int(tags[0]) if tags and tags[0].isdigit() else 0
        key = (expression, reading)
        if key != current or number <= (senses[-1][0] if senses else 0):
            if senses:
                yield *meta, senses
            current, senses, meta = key, [], [expression, reading or expression, 0, score]
        for rule in rules.split():
            meta[2] |= CLASSES.get(rule, 0)
        meta[3] = max(meta[3], score)
        if not senses and set(tags) & {"prt", "cop", "aux", "aux-v", "aux-adj"}:
            meta[2] |= SMALL
        senses.append((number or 1, tags, blob))
    if senses:
        yield *meta, senses


def meanings(dictionary, senses, most=8, cache={}):
    """One line: kind|notes|translation; translation, and the next meaning after a tab."""
    key = tuple(blob for _, _, blob in senses)
    if key in cache:
        return cache[key]
    listed = [(tags, translations(dictionary.glossary(blob))) for _, tags, blob in senses]
    listed = [(tags, found) for tags, found in listed if found]
    current = [s for s in listed if not OLD & set(s[0])]
    out = []
    for tags, found in (current or listed)[:most]:
        kind, note = describe(tags)
        out.append(f"{kind}|{note}|{'; '.join(found[:6])}")
    cache[key] = "\t".join(out)
    return cache[key]


def frequencies(dictionary):
    """By word and reading: the number for it, and the one for writing it in kana (marked ㋕)."""
    out = {}
    for expression, data in dictionary.db.execute("select expression, data from term_meta where mode = 'freq' order by id"):
        data = json.loads(data)
        reading = data.get("reading") if isinstance(data, dict) else None
        value = data.get("frequency", data) if isinstance(data, dict) else data
        shown = str(value.get("displayValue", value.get("value"))) if isinstance(value, dict) else str(value)
        number = value.get("value") if isinstance(value, dict) else value
        if not isinstance(number, (int, float)):
            continue
        slot = out.setdefault((expression, reading or expression), [None, None])
        kana = "㋕" in shown
        if slot[kana] is None or number < slot[kana]:
            slot[kana] = int(number)
    return out


def accents(dictionary):
    out = {}
    for expression, data in dictionary.db.execute("select expression, data from term_meta where mode = 'pitch' order by id"):
        data = json.loads(data)
        found = [p["position"] for p in data.get("pitches", []) if isinstance(p.get("position"), int)]
        slot = out.setdefault((expression, data.get("reading") or expression), [])
        slot += [p for p in found if p not in slot]
    return out


KANA = str.maketrans({chr(c): chr(c - 0x60) for c in range(0x30A1, 0x30F7)})
order = lambda key: key.encode("utf-16-be")  # how JavaScript compares text


class Files:
    """Packed blocks, several in one file."""

    def __init__(self, folder, name, size=150_000):
        self.folder, self.name, self.size, self.files, self.buffer = folder, name, size, 0, b""

    def add(self, text):
        packer = zlib.compressobj(9, zlib.DEFLATED, -15)
        packed = packer.compress(text.encode()) + packer.flush()
        if self.buffer and len(self.buffer) + len(packed) > self.size:
            self.close()
        place = [self.files, len(self.buffer), len(packed)]
        self.buffer += packed
        return place

    def close(self):
        if self.buffer:
            (self.folder / f"{self.name}{self.files}.bin").write_bytes(self.buffer)
            self.files, self.buffer = self.files + 1, b""


def sorted_blocks(folder, name, lines, raw=40_000):
    files, index, block, size = Files(folder, name), [], [], 0
    for key in sorted(lines, key=order):
        line = key + "\t" + "\t".join(lines[key])
        block.append(line)
        size += len(line.encode()) + 1
        if size >= raw:
            index.append([block[0].split("\t", 1)[0], *files.add("\n".join(block))])
            block, size = [], 0
    if block:
        index.append([block[0].split("\t", 1)[0], *files.add("\n".join(block))])
    files.close()
    return index


def bloom(keys, bits=1 << 23):
    """tv/app/dictionary.js makes the same numbers in Known.has()."""
    out = bytearray(bits // 8)
    for key in keys:
        a, b = 0x811C9DC5, 0x9747B28C
        units = key.encode("utf-16-le")
        for i in range(0, len(units), 2):
            unit = units[i] | units[i + 1] << 8
            a = (a ^ unit) * 0x01000193 & 0xFFFFFFFF
            b = (b ^ unit) * 0x5BD1E995 & 0xFFFFFFFF
        a, b = a ^ a >> 15, (b ^ b >> 13) | 1
        for i in range(4):
            bit = (a + i * b) % bits
            out[bit >> 3] |= 1 << (bit & 7)
    return bytes(out)


def short(title):
    return re.sub(r"(v\d+)?[㋕]|\s*Freq$|\s*[\[(].*$|\s*第.版$", "", title).strip()


# The shortest entries first: one of these explains words in Japanese until the user chooses another.
BRIEF = ("三省堂国語辞典", "新明解国語辞典", "大辞林", "デジタル大辞泉")
ENGLISH = ("Onomatoproject",)
TABLES = ("Counters",)  # drawn as tables, which do not fit into a line


def choose(folder, config):
    """Every dictionary that a TV can show, by what it contains and in the user's order. Those for kanji stay out."""
    settings = tomllib.loads(config.read_text()).get("dictionaries", {}) if config.exists() else {}
    same = lambda title, name: title == name or re.sub(r"\s*[\[(].*$", "", title) == name
    found = [Dictionary(p) for p in sorted(folder.glob("*.db"))]
    wanted = settings.get("order", [])
    found.sort(key=lambda d: (next((i for i, name in enumerate(wanted) if same(d.title, name)), 999), d.info.get("added", 0)))
    off = lambda d: any(same(d.title, name) for name in settings.get("disabled", []))
    kind = lambda d: (d.db.execute("select mode from term_meta limit 1").fetchone() or [""])[0]
    has_terms = lambda d: d.db.execute("select 1 from term limit 1").fetchone()
    first = lambda *names: next((d for name in names for d in found if d.title.startswith(name) and has_terms(d)), None)
    lists = sorted((d for d in found if not has_terms(d)), key=off)
    main, names = first("JMdict", "Jitendex"), first("JMnedict")
    more = [d for d in found if has_terms(d) and d not in (main, names) and not d.title.startswith(("JMdict", "Jitendex", *TABLES))]
    brief = next((d for name in BRIEF for d in more if d.title.startswith(name)), None)
    more.sort(key=lambda d: d is not brief)
    counted = [d for d in lists if kind(d) == "freq" and d.info.get("frequency_mode") != "occurrence-based" and "Kanji" not in d.title]
    usual = [d for d in counted if not off(d)][:3]
    counted.sort(key=lambda d: d not in usual)
    return main, names, more, brief, counted, len(usual), [d for d in lists if kind(d) == "pitch"]


def make(out, folder, config):
    main, names, more, brief, counted, usual, spoken = choose(folder, config)
    if not main:
        sys.exit("JMdict is missing: add it to Nuvigo first")
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob("*"):
        old.unlink()
    ranks = [frequencies(d) for d in counted]
    accent = [accents(d) for d in spoken]

    entries, listed = {}, []
    for expression, reading, classes, score, senses in words(main):
        text = meanings(main, senses)
        if not text:
            continue
        numbers = [r.get((expression, reading), [None, None]) for r in ranks]
        # Without a list that knows this spelling, the word is as common as its reading written in kana.
        best = min((n for pair in numbers[:usual] for n in pair if n), default=None)
        entry = entries.setdefault(text, [len(entries), 10**9])
        entry[1] = min(entry[1], best or (400_000 if score > 0 else 900_000))
        listed.append((expression, reading, classes, score, numbers, text))
    explains = next((row[5] for row in listed if row[0] == "のだ"), None)
    if explains:
        listed = [row if row[0] != "んだ" else (*row[:2], 0, 0, [[None, None]] * len(ranks), row[5]) for row in listed]
        listed.append(("んだ", "んだ", SMALL, 10**7, [r.get(("んだ", "んだ"), [None, None]) for r in ranks], explains))
        listed = [(*row[:2], row[2] | SMALL * (row[0] in ENDINGS), *row[3:]) if row[5] == explains else row for row in listed]
    ranked = sorted(entries, key=lambda t: (entries[t][1], entries[t][0]))
    number = {text: i for i, text in enumerate(ranked)}

    keys = collections.defaultdict(list)
    for expression, reading, classes, score, numbers, text in listed:
        pitch = [a.get((expression, reading)) or a.get((expression, reading.translate(KANA))) or [] for a in accent]
        pairs = ",".join("/".join(str(n or "") for n in pair).rstrip("/") for pair in numbers).rstrip(",")
        grade = 3 if score > 1_000_000 else 2 if score > 0 else 1 if score > -5000 else 0
        fields = lambda own: "|".join([own[0], own[1], str(number[text]), str(classes or ""), str(grade), pairs, "/".join(" ".join(map(str, p[:2])) for p in pitch).rstrip("/")]).rstrip("|")
        keys[expression].append(fields(("", "" if reading == expression else reading)))
        if reading != expression:
            keys[reading].append(fields((expression, "")))
            plain = reading.translate(KANA)
            if plain != reading and plain != expression:
                keys[plain].append(fields((expression, reading)))

    index = {"k": sorted_blocks(out, "k", keys)}
    (out / "known.bin").write_bytes(bloom(keys))
    files, blocks = Files(out, "d"), []
    for at in range(0, len(ranked), 128):
        blocks.append(files.add("\n".join(ranked[at : at + 128])))
    files.close()
    index["d"] = {"each": 128, "blocks": blocks}
    if names:
        known = collections.defaultdict(list)
        for expression, tags, blob in names.db.execute("select expression, tags, glossary from term order by id"):
            kinds = [NAMES[t] for t in tags.split() if t in NAMES]
            readings = [text_of(g) for g in names.glossary(blob)]
            line = f"{', '.join(readings[:3])}|{kinds[0] if kinds else 'name'}".replace("\t", " ").replace("\n", " ")
            if len(known[expression]) < 3 and line not in known[expression]:
                known[expression].append(line)
        index["n"] = sorted_blocks(out, "n", known)
        (out / "names.bin").write_bytes(bloom(known))
    siblings = collections.defaultdict(dict)
    for expression, reading, *_, text in listed:
        siblings[text, reading.translate(KANA)][expression, reading.translate(KANA)] = True
    SHARED.update(keys=set(keys), siblings=[list(group) for group in siblings.values()])
    with multiprocessing.get_context("fork").Pool(4) as pool:
        index["more"] = pool.map(add, [(out, i, d.path, d is brief) for i, d in enumerate(more)], chunksize=1)
    index["main"] = {"id": short(main.title), "language": "en", "on": True, "words": len(ranked)}
    index["names"] = {"id": short(names.title), "language": "names", "on": True, "words": len(known)} if names else None
    index["lists"] = [{"id": short(d.title), "on": i < usual} for i, d in enumerate(counted)]
    index["pitch"] = [short(d.title) for d in spoken]
    (out / "index.json").write_text(json.dumps(index, ensure_ascii=False, separators=(",", ":")))
    size = sum(f.stat().st_size for f in out.iterdir())
    print(f"{len(keys):,} spellings, {len(ranked):,} entries, {len(index['k'])} + {len(blocks)} + {len(index.get('n', []))} blocks in {sum(1 for _ in out.iterdir())} files, {size / 1e6:.1f} MB")
    for i, about in enumerate(index["more"]):
        print(f"{about['id']}: {about['words']:,} words, {sum(f.stat().st_size for f in out.glob(f'm{i}[-o]*')) / 1e6:.1f} MB{', on' if about['on'] else ''}")
    print("frequency:", ", ".join(d["id"] for d in index["lists"]), "| pitch:", ", ".join(index["pitch"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("out", type=Path)
    parser.add_argument("--from", dest="folder", type=Path, default=HOME / ".local/share/nuvigo/dictionaries")
    parser.add_argument("--config", type=Path, default=HOME / ".config/nuvigo/config.toml")
    options = parser.parse_args()
    make(options.out, options.folder, options.config)
