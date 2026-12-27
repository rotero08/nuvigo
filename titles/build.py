#!/usr/bin/env python3
"""Makes titles.json: what Jiten says about the Japanese of every anime, drama and film, and what other sites call them.

    python3 titles/build.py OUT [--before OLD] [--kept FOLDER]

Every version of Nuvigo loads it (tv/app/advice.js) as soon as somebody switches on recommendations or stats. With it the
difficulty of a title is there at once, and nobody's app has to ask for each title. `--before` is the list from the last
time: a new one that is much shorter is a mistake somewhere, and is not used. `--kept` keeps the answers in a folder.

It asks Jiten for three lists, arm.haglund.dev for the numbers of anime, and Wikidata for the IMDb numbers of dramas.
"""
import argparse
import datetime
import json
import re
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

# Nothing about who runs this.
CLIENT = "title-index/1.0"
JITEN = "https://api.jiten.moe/api/media-deck/get-media-decks-by-type"
ARM = "https://arm.haglund.dev/api/v2/ids?include=imdb,themoviedb,kitsu,myanimelist,anidb,anilist,media,thetvdb-season,themoviedb-season"
WIKIDATA = "https://query.wikidata.org/sparql"
ANIME, DRAMA, FILM = 1, 2, 3  # Jiten's numbers for them. A film that is an anime is an anime there
ADULTS_ONLY = 18  # a genre
LEAST = 9000  # titles. There were 10,829 at the end of 2026
SOURCES = "Titles, difficulty and numbers of words: Jiten (https://jiten.moe), CC BY-SA 4.0. Numbers of other sites: arm.haglund.dev and Wikidata (CC0)."

kept = None


def ask(name: str, url: str, body: object = None, accept: str = "application/json") -> str:
    file = kept / f"{name}.txt" if kept else None
    if file and file.exists():
        return file.read_text(encoding="utf-8")
    headers = {"User-Agent": CLIENT, "Accept": accept, **({"Content-Type": "application/json"} if body else {})}
    request = urllib.request.Request(url, json.dumps(body).encode() if body else None, headers)
    for wait in (5, 30, 90, None):
        try:
            with urllib.request.urlopen(request, timeout=120) as answer:
                text = answer.read().decode("utf-8")
            break
        except OSError as error:
            print(f"{name}: {error}", file=sys.stderr)
            if wait is None:
                raise
            time.sleep(wait)
    if file:
        file.write_text(text, encoding="utf-8")
    return text


def number(deck: dict, pattern: str) -> int:
    """The number that a site has for it, from the links at Jiten."""
    return next((int(found.group(1)) for link in deck.get("links") or [] if (found := re.search(pattern, link.get("url") or ""))), 0)


def anime(ids: list) -> dict:
    """What other sites call the entries of AniList."""
    known = {}
    for i in range(0, len(ids), 100):
        for one in json.loads(ask(f"arm-{i}", ARM, [{"anilist": n} for n in ids[i : i + 100]])):
            if one and one.get("anilist"):
                known[one["anilist"]] = one
    return known


def films_and_dramas(property_: str) -> dict:
    """The IMDb numbers of what TMDB has from Japan."""
    query = f"SELECT ?t ?i WHERE {{ ?x wdt:{property_} ?t ; wdt:P345 ?i ; wdt:P495 wd:Q17 . }}"
    text = ask(f"wikidata-{property_}", f"{WIKIDATA}?{urllib.parse.urlencode({'query': query})}", accept="text/tab-separated-values")
    found = {}
    for line in text.splitlines()[1:]:
        tmdb, imdb = [part.strip('"') for part in line.split("\t")[:2]]
        if tmdb.isdigit() and re.fullmatch(r"tt\d+", imdb):
            found.setdefault(int(tmdb), int(imdb[2:]))
    return found


def early(one: dict, deck: dict) -> tuple:
    """For seasons of one series: the first one is the smallest."""
    season = one.get("thetvdb-season") or one.get("themoviedb-season") or (1 if one.get("thetvdb-season") is None and one.get("themoviedb-season") is None else 99)
    return (0 if one.get("media") in ("TV", "ONA", "MOVIE", None) else 1, season, deck.get("releaseDate") or "9")


def sort_out(rows: list) -> None:
    """Says with `later` what is not the start of something: 1 for a season of a series that has an earlier one, 2 for a sequel with a name of its own."""
    first = {}
    for row in sorted(rows, key=lambda r: r["early"]):
        # For Nuvio all seasons of a series are one title.
        name = f"tt{row['imdb']}" if row["imdb"] else f"{row['film']}:{row['tmdb']}" if row["tmdb"] else ""
        row["later"] = int(bool(name) and first.setdefault(name, row["deck"]) != row["deck"])
    plain = lambda name: re.sub(r"[\W_]+", "", name).lower()
    families = {}
    for row in sorted(rows, key=lambda r: r["date"]):
        if row["franchise"]:
            names = [plain(name) for name in row["names"].split("\n")]
            before = families.setdefault((row["franchise"], row["kind"]), [])
            # What more people like than the start is worth a look on its own: a new version, or the series after a film.
            if not row["later"] and any(len(old) > 2 and name.startswith(old) and row["lists"] <= lists for name in names for old, lists in before):
                row["later"] = 2
            before.extend((name, row["lists"]) for name in names)
    for row in rows:
        # The other names are for finding a title that has no number elsewhere.
        if row["imdb"]:
            row["names"] = "" if row["later"] == 1 else row["names"].split("\n")[0]


def build() -> dict:
    decks = [deck for kind in (ANIME, DRAMA, FILM) for deck in json.loads(ask(f"jiten-{kind}", f"{JITEN}/{kind}"))]
    decks = [d for d in decks if not d.get("parentDeckId") and (d.get("difficultyRaw") or 0) > 0 and ADULTS_ONLY not in (d.get("genres") or [])]
    sites = anime([n for d in decks if d["mediaType"] == ANIME and (n := number(d, r"anilist\.co/anime/(\d+)"))])
    series, films = films_and_dramas("P4983"), films_and_dramas("P4947")
    rows = []
    for d in decks:
        anilist = number(d, r"anilist\.co/anime/(\d+)") if d["mediaType"] == ANIME else 0
        its = sites.get(anilist, {})
        tv, movie = number(d, r"themoviedb\.org/tv/(\d+)"), number(d, r"themoviedb\.org/movie/(\d+)")
        film = its.get("media") == "MOVIE" if its else bool(movie) or (d["mediaType"] == FILM and not tv)
        tmdb = its.get("themoviedb") or (movie if film else tv)
        tmdb = tmdb if isinstance(tmdb, int) else 0
        imdb = number(d, r"imdb\.com/title/tt(\d+)") or int(str(its.get("imdb") or "tt0").split(",")[0][2:] or 0) or (films if film else series).get(tmdb, 0)
        names = [name.strip() for name in (d.get("englishTitle"), d.get("romajiTitle"), d.get("originalTitle")) if name and name.strip()]
        if not names:
            continue
        cover = d.get("coverName") or ""
        liked = (d.get("popularityCounts") or {}).get("inLists") or 0
        rows.append({
            "deck": d["deckId"], "kind": d["mediaType"], "film": int(film), "hard": round(d["difficultyRaw"] * 100), "words": d.get("uniqueWordCount") or 0,
            "speed": round(d.get("speechSpeed") or 0), "year": int((d.get("releaseDate") or "0")[:4]), "rating": d.get("externalRating") or 0, "lists": liked,
            "imdb": imdb, "tmdb": tmdb, "anilist": anilist, "mal": its.get("myanimelist") or number(d, r"myanimelist\.net/anime/(\d+)"), "kitsu": its.get("kitsu") or 0, "anidb": its.get("anidb") or 0,
            "names": "\n".join(dict.fromkeys(names)),
            # Where the picture is not in its usual place.
            "cover": "" if cover == f"https://cdn.jiten.moe/{d['deckId']}/cover.jpg" else cover if cover.startswith("https://") else "-",
            "early": early(its, d), "franchise": d.get("franchiseId") or 0, "date": d.get("releaseDate") or "9",
        })
    sort_out(rows)
    rows.sort(key=lambda r: r["deck"])
    fields = [name for name in rows[0] if name not in ("early", "franchise", "date")]
    return {"made": datetime.date.today().isoformat(), "from": SOURCES, "count": len(rows), **{name: [row[name] for row in rows] for name in fields}}


def main() -> None:
    global kept
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--kept", type=Path)
    options = parser.parse_args()
    if options.kept:
        kept = options.kept
        kept.mkdir(parents=True, exist_ok=True)
    made = build()
    least = LEAST
    if options.before and options.before.exists():
        least = max(least, int(json.loads(options.before.read_text(encoding="utf-8"))["count"] * 0.95))
    numbered = sum(1 for i, t in zip(made["imdb"], made["tmdb"]) if i or t)
    if made["count"] < least or numbered < made["count"] * 0.9:
        sys.exit(f"Only {made['count']} titles, {numbered} with a number, where {least} are expected. Something has changed at Jiten.")
    options.out.write_text(json.dumps(made, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{made['count']} titles, {sum(1 for i in made['imdb'] if i)} with a number of IMDb, {options.out.stat().st_size / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
