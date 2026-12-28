// Jiten, and what NihongoTracker recommends and counts, for the checks. The titles are made up, and so are their covers.
import { crc32, deflateSync } from "node:zlib";

export const JITEN_KEY = "jiten-key-0001";
export const WORDS = 6120;
export const MANY_KEY = "jiten-key-0002";
/** Whose key it is. Somebody with many words knows about 92 % of everything, however hard it is, and little only of what is about something special. */
const PEOPLE = {
  [JITEN_KEY]: { words: { young: 1100, mature: 4000, mastered: 1000, wordSetMastered: 20, archivedCards: 3 }, known: (deck) => deck.known },
  [MANY_KEY]: { words: { young: 700, mature: 9000, mastered: 11000, wordSetMastered: 0, archivedCards: 0 }, known: (deck) => (deck.i % 10 === 3 ? 71 : 89 + ((deck.i * 5) % 7)) },
};

const ANIME = `The Quiet Harbour|Paper Lanterns|Eleven Crows|Summer Static|A Kettle in the Snow|Rooftop Radio|Blue Hour Bakery|Letters to Mars|The Fox Downstairs|Night Ferry|Slow Train North|Umbrella Street|The Clockmaker's Cat|Salt and Cedar|Half a Melody|Tomorrow's Weather|The Last Vending Machine|Cloud Postman|Winter Swimmers|Glass Orchard|Second Dawn|Detective Plum|Wandering Noodle|Echo Valley|Moonlit Depot|Seven Keys|The Borrowed Violin|Marble Rain|Signal Hill|Tin Whales|A Map of Nowhere|Evening Primrose|The Lantern Club|Frostbite Café|Kite Season|Under the Overpass|Stargazer's Diner|Driftwood Choir|The Ninth Platform|Sunday Pirates|Ink and Thunder|Small Gods of Suburbia|The Cedar Room|Velvet Comet|Postcards from Below|The Tea Thief|Mirror Lake High|Concrete Garden`.split("|");
const DRAMAS = "Ward Nine|The Accountant|Midnight Canteen|Judge Aoki|Love by Fax|Precinct Seven|The Widow's Umbrella|Office Flowers|Doctor Long Way|Sea Road 14|Grandpa's Band|Teacher Hayashi".split("|");
const FILMS = "The Long Summer|Paper Cranes|One Last Encore|The Fisherman's Radio|Tunnel|Where Snow Sleeps|Two Stations|Red Bicycle|Grand Hotel Fuji|August Letters".split("|");

/** Every entry: its number, kind, names, difficulty, and the numbers that other sites have for it. */
export const DECKS = [
  { deckId: 501, mediaType: 1, name: "Test series", hard: 1.8, anilist: 101, imdb: "tt0000001" },
  { deckId: 502, mediaType: 1, name: "Test series 2", hard: 1.9, anilist: 102, imdb: "tt0000001", sequel: true },
  ...ANIME.map((name, i) => ({ deckId: 1000 + i, mediaType: 1, name, hard: 0.5 + ((i * 37) % 40) / 10, anilist: 1000 + i, imdb: `tt000${1000 + i}`, film: i % 10 === 9 })),
  { deckId: 1900, mediaType: 1, name: "For adults", hard: 1.5, anilist: 1900, imdb: "tt0001900", adult: true },
  { deckId: 1901, mediaType: 1, name: "Paper Lanterns, Season 2", hard: 1.5, anilist: 1901, imdb: "tt0001001", sequel: true },
  ...DRAMAS.map((name, i) => ({ deckId: 2000 + i, mediaType: 2, name, hard: 1 + ((i * 7) % 30) / 10, tmdb: 7000 + i })),
  ...FILMS.map((name, i) => ({ deckId: 3000 + i, mediaType: 3, name, hard: 1 + ((i * 11) % 30) / 10, tmdb: 7000 + i, imdb: `tt000${3000 + i}` })),
].map((deck, i) => ({ ...deck, i, year: 1998 + ((i * 7) % 28), known: Math.round((98 - deck.hard * 8) * 10) / 10 }));
const byAnilist = (n) => DECKS.find((deck) => deck.anilist === Number(n));

function answerOf(deck, own, base) {
  const { deckId, mediaType, name, hard, i } = deck;
  const link = (linkType, url) => ({ linkType, url, deckId });
  return {
    deckId, mediaType, originalTitle: `作品${deckId}`, romajiTitle: "", englishTitle: name, coverName: `${base}/cover/${deckId}.png`, releaseDate: `${deck.year}-04-01T00:00:00`, description: `What happens in ${name}.`,
    difficulty: Math.floor(hard), difficultyRaw: hard, uniqueWordCount: 1500 + i * 131, speechSpeed: 220 + ((i * 37) % 160), parentDeckId: null, externalRating: 75 + (i % 5), popularityRank: 10 + (i % 7), genres: deck.adult ? [18] : [3],
    coverage: own ? own.known(deck) - 5 : 0, youngCoverage: own ? 5 : 0,
    links: [deck.anilist && link(4, `https://anilist.co/anime/${deck.anilist}`), deck.tmdb && link(3, `https://www.themoviedb.org/${mediaType === 3 ? "movie" : "tv"}/${deck.tmdb}`), mediaType === 3 && link(7, `https://www.imdb.com/title/${deck.imdb}`)].filter(Boolean),
  };
}

/** The list of all titles, as titles/build.py makes it. */
export function titles(base) {
  const all = DECKS.filter((deck) => !deck.adult);
  const column = (what) => all.map(what);
  return {
    made: "2026-12-25", from: "Made up for the checks", count: all.length, deck: column((d) => d.deckId), kind: column((d) => d.mediaType), film: column((d) => Number(d.film || d.mediaType === 3)),
    hard: column((d) => Math.round(d.hard * 100)), words: column((d) => 1500 + d.i * 131), speed: column((d) => 220 + ((d.i * 37) % 160)), year: column((d) => d.year), rating: column((d) => 75 + (d.i % 5)), lists: column((d) => 200 - (d.i % 7) * 20),
    imdb: column((d) => Number(d.imdb?.slice(2) ?? 0)), tmdb: column((d) => d.tmdb ?? 50000 + d.i), anilist: column((d) => d.anilist ?? 0), mal: column((d) => (d.anilist ? 50000 + d.anilist : 0)), kitsu: column((d) => d.anilist ?? 0), anidb: column(() => 0),
    names: column((d) => (d.imdb ? (d.sequel ? "" : d.name) : `${d.name}\n作品${d.deckId}`)), cover: column((d) => `${base}/cover/${d.deckId}.png`), later: column((d) => Number(Boolean(d.sequel))),
    art: column((d) => (d.imdb && !d.sequel ? (d.i % 9 === 4 ? 1 : 3) : 0)),
  };
}

/** The answer for an address of Jiten, as [status, value], or nothing. */
export function jiten(pathname, query, key, base) {
  const own = PEOPLE[key];
  if (key && !own) return [401, {}];
  const [, kind, id] = /^\/media-deck\/by-link-id\/(\d+)\/(\w+)$/.exec(pathname) ?? [];
  if (kind) return [200, DECKS.filter((d) => (kind === "4" ? d.anilist === Number(id) : kind === "3" ? d.tmdb === Number(id) : d.mediaType === 3 && d.imdb === id)).map((d) => d.deckId)];
  if (pathname === "/media-deck/get-media-decks") {
    const value = (name) => (query.has(name) ? Number(query.get(name)) : null);
    const within = (n, name) => (value(`${name}Min`) === null || n >= value(`${name}Min`)) && (value(`${name}Max`) === null || n <= value(`${name}Max`));
    const ids = query.get("deckIds")?.split(",").map(Number);
    const search = query.get("titleFilter")?.toLowerCase();
    const found = DECKS.filter((d) => (!value("mediaType") || d.mediaType === value("mediaType")) && within(d.hard, "difficulty") && (!own || within(own.known(d), "totalCoverage")) && (!ids || ids.includes(d.deckId)) && (!search || d.name.toLowerCase().includes(search)) && !(query.get("excludeSequels") === "true" && d.sequel));
    const at = value("offset") ?? 0;
    return [200, { data: found.slice(at, at + Math.min(50, value("limit") ?? 50)).map((d) => answerOf(d, own, base)), totalItems: found.length, pageSize: 50, currentOffset: at }];
  }
  const seed = DECKS.find((d) => String(d.deckId) === /^\/media-deck\/get-similar-decks\/(\d+)$/.exec(pathname)?.[1]);
  if (seed) {
    const near = DECKS.filter((d) => d !== seed && d.mediaType === Number(query.get("mediaType"))).sort((a, b) => Math.abs(a.i - seed.i) - Math.abs(b.i - seed.i));
    return [200, near.slice(0, Number(query.get("limit"))).map((d) => ({ deck: { ...answerOf(d, own, base), links: undefined, releaseDate: undefined }, similarity: 0.9 }))];
  }
  if (!own) return pathname.startsWith("/user/") ? [401, {}] : null;
  if (pathname === "/user/profile") return [200, { displayName: null }];
  if (pathname === "/user/vocabulary/known-ids/amount") return [200, own.words];
  if (pathname === "/user/media-list") return [200, [[1040, 3, false], [1041, 1, true], [1042, 4, false], [2003, 2, true]].map(([deckId, status, isFavourite]) => ({ ...answerOf(DECKS.find((d) => d.deckId === deckId), own, base), status, isFavourite, isPrivate: false }))];
  return null;
}

/** The same for the parts of NihongoTracker that recommend and count. */
export function advised(pathname, query) {
  const item = (contentId, name, more) => ({ contentId, type: "anime", title: { contentTitleNative: "作品", contentTitleEnglish: name }, contentImage: "", isAdult: false, isAdultImage: false, ...more });
  const anime = (n) => item(String(n), byAnilist(n).name, { jitenDifficulty: byAnilist(n).hard });
  if (pathname === "/media-recommendations/level") {
    const types = query.get("types")?.split(",") ?? [];
    const items = [...[1010, 1011, 1012, 1013].map(anime), item("m7002", "One Last Encore", { type: "movie" }), item("s7001", "The Accountant", { type: "tv show" })].filter((m) => types.includes(m.type));
    return { category: "listening", hasHistory: true, comfortJiten: 2.3, minJiten: 2.05, maxJiten: 2.8, items: items.slice(0, Number(query.get("limit"))) };
  }
  if (pathname === "/media-recommendations/taste") return { basedOn: 3, items: [1012, 1020, 1021].map(anime), availableGenres: [] };
  if (pathname === "/users/tester/gantt") {
    const of = (mediaId, title, day) => ({ mediaId, type: query.get("type"), title, lastLogDate: `2026-12-${day}T10:00:00.000Z`, logCount: 3 });
    return { anime: [of("1002", "Eleven Crows", 20), of("102", "Test series 2", 10)], "tv show": [of("s7002", "Midnight Canteen", 12)], movie: [] }[query.get("type")] ?? [];
  }
  if (pathname === "/users/tester/stats") {
    const totalTimeHours = { week: 5.42, total: 812.3 }[query.get("timeRange")] ?? 0;
    return { totals: { totalTimeHours, totalLogs: 9 }, streaks: { currentStreak: 21, longestStreak: 40 } };
  }
  if (pathname === "/logs/stats/media") return { total: { hours: { 101: 3.1, 102: 2.14 }[query.get("mediaId")] ?? 0, episodes: 1 } };
  return null;
}
export const ACCOUNT = { username: "tester", stats: { userLevel: 45, currentStreak: 21 } };

/** What the service for numbers says about anime. */
export const same = (n) => {
  const deck = byAnilist(n);
  return deck ? { anilist: deck.anilist, imdb: deck.imdb, themoviedb: 50000 + deck.i, kitsu: deck.anilist, myanimelist: 50000 + deck.anilist, media: deck.film ? "MOVIE" : "TV", "thetvdb-season": deck.sequel ? 2 : 1 } : null;
};
export const sameByImdb = (id) => DECKS.filter((deck) => deck.anilist && deck.imdb === id).map((deck) => same(deck.anilist));

const covers = new Map();

/** What images.metahub.space has: the same scene for a wide screen, and a logo that is only a bar. */
export function picture(address) {
  const [, kind, id] = /^\/(background|logo)\/medium\/(tt\d+)\/img$/.exec(address) ?? [];
  const deck = DECKS.find((d) => d.imdb === id && !d.sequel);
  return deck && cover(String(deck.deckId), kind === "logo" ? [300, 60] : [1280, 720]);
}

/** A plain poster: a sun over some hills, in a colour of its own. */
export function cover(name, [w, h] = [360, 540]) {
  const its = `${name} ${w}`;
  if (covers.has(its)) return covers.get(its);
  const deck = DECKS.find((d) => String(d.deckId) === name) ?? DECKS[0];
  const hue = (deck.i * 47) % 360;
  const tone = (light) => [0, 8, 4].map((n) => Math.round(255 * (light - 0.34 * Math.min(light, 1 - light) * Math.max(-1, Math.min(((n + hue / 30) % 12) - 3, 9 - ((n + hue / 30) % 12), 1)))));
  const tones = Array.from({ length: 1001 }, (_, i) => tone(i / 1000));
  const inside = (distance) => Math.min(1, Math.max(0, distance + 0.5)); // soft at the edge
  const grown = h / 540;
  const [sunX, sunY, size] = [w - 360 * grown + (80 + ((deck.i * 61) % 200)) * grown, (130 + ((deck.i * 29) % 110)) * grown, (44 + ((deck.i * 13) % 34)) * grown];
  const hills = [[0.36, 330, 24, 90], [0.27, 395, 32, 66], [0.17, 465, 20, 115]].map(([dark, ...sizes]) => [dark, ...sizes.map((n) => n * grown)]);
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let x = 0; x < w; x++) {
    const tops = hills.map(([dark, top, height, width], i) => [dark, top + height * Math.sin((x + deck.i * 53 + i * 90) / width)]);
    for (let y = 0; y < h; y++) {
      let light = 0.44 + y / grown / 3000;
      light += (0.8 - light) * inside(size - Math.sqrt((x - sunX) ** 2 + (y - sunY) ** 2));
      for (const [dark, top] of tops) light += (dark - light) * inside(y - top);
      raw.set(tones[Math.round(light * 1000)], y * (w * 3 + 1) + 1 + x * 3);
    }
  }
  const part = (kind, data) => {
    const body = Buffer.concat([Buffer.from(kind), data]);
    const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    size.writeUInt32BE(data.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([size, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0);
  head.writeUInt32BE(h, 4);
  head.set([8, 2, 0, 0, 0], 8);
  covers.set(its, Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), part("IHDR", head), part("IDAT", deflateSync(raw)), part("IEND", Buffer.alloc(0))]));
  return covers.get(its);
}
