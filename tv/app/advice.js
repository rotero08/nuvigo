// Recommendations and a few numbers from Jiten and NihongoTracker, for people who learn Japanese. All of it is off
// until somebody switches it on.
//
// Every version of Nuvigo uses this one script. On Samsung and LG TVs it runs in the page, on Android in the JavaScript
// that Nuvio has for its plugins, and on computers in the program (src/advice.rs). So it uses nothing that only a
// browser has. Its host gives it these, and each may answer with a promise:
//
//   ask([{ url, method, headers, body }…])   does them at once and answers with [{ status, text }…], status 0 without one
//   kept(name), keep(name, text)             remember a text over the next start. There are about ten names
//   now()                                    the time in milliseconds
//
// `answer(request)` never waits for a service: it says what is kept, and with `old: true` that the host should ask once
// more with `fresh: true`, in the background. `own` has the settings:
//
//   { places, keys: { jiten, nihongotracker },
//     rows: { on, by: "both" | "each" | "level" | "seen", level: "auto" | 0…4, harder: -1 | 0 | 1,
//             from: "jiten" | "nihongotracker", kinds: ["anime", "drama", "film"] },
//     numbers: { on, show: ["level", "streak", "week", "total", "words"] },
//     title: { on, show: ["difficulty", "known", "words", "speed", "time"], posters } }
//
//   { do: "rows", own }                              → { rows: [{ id, name }…] }
//   { do: "row", id, own, seen: [title…] }           → { metas: [what an addon would answer…], old }
//   { do: "numbers", own }                           → { parts: [{ id, text, short }…], old }
//   { do: "title", own, title }                      → { parts, link, old }
//   { do: "level", own }                             → { text, old }
//   { do: "account", own, service, key }             → { name } or { problem }
//
// A title is { id: "tt0388629" or "kitsu:46474" or "tmdb:209867", more: [other ids], film, name, year, at }. `seen` has
// everything that was watched, as nothing of it is recommended. The newest titles there say what somebody likes.
//
// What a row says of a title below its poster is `status`, with a "· " before it, and stands next to the year. It may
// not be a part of the year: Nuvio saves that with a title, in the library and in the account, and `status` nowhere.
(() => {
  "use strict";
  const HOUR = 3600000;
  const DAY = 24 * HOUR;
  const PLACES = { jiten: "https://api.jiten.moe/api", nihongotracker: "https://nihongotracker.app/api", arm: "https://arm.haglund.dev/api/v2" };
  const NAMES = { jiten: "Jiten", nihongotracker: "NihongoTracker" };
  const ROWS = { both: "Recommended for you", level: "At your level", seen: "Like what you have watched" };
  const LEVELS = ["Beginner", "Easy", "Average", "Hard", "Expert", "Insane"];
  const KINDS = { anime: 1, drama: 2, film: 3 }; // Jiten's numbers for them. A film that is an anime is an anime there
  const ANILIST = 4; // and for the sites that it links to
  const TMDB = 3;
  const IMDB = 7;
  const ADULTS_ONLY = 18; // a genre
  const DROPPED = 4; // in somebody's list there
  const PLANNED = 1;
  const SIZE = 100; // titles in a row
  const ENOUGH_WORDS = 300; // with fewer known words, Jiten cannot say much about what somebody understands
  const PATIENCE = 5 * 60000; // after trouble with a service, until it is asked again

  const list = (value) => (Array.isArray(value) ? value : []);
  const number = (value) => (typeof value === "number" && isFinite(value) ? value : 0);
  const text = (value, most = 200) => (typeof value === "string" ? value.trim().slice(0, most) : "");
  const plain = (title) => text(title).toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  const chunks = (all, size) => Array.from({ length: Math.ceil(all.length / size) }, (_, i) => all.slice(i * size, (i + 1) * size));
  const clamp = (value, least, most) => Math.min(most, Math.max(least, value));
  const levelName = (hard) => LEVELS[clamp(Math.floor(hard), 0, 5)];
  /** 5239 → 5,239 */
  const large = (value) => String(Math.round(value)).replace(/\B(?=(\d{3})+$)/g, ",");
  /** Hours, with one decimal while they are few. */
  const hours = (value) => (value < 10 ? String(Math.round(value * 10) / 10) : large(value));
  /** A short sign for a text, which says nothing about it. */
  const sign = (value) => {
    let x = 0x811c9dc5;
    for (let i = 0; i < value.length; i++) x = Math.imul(x ^ value.charCodeAt(i), 0x01000193) >>> 0;
    return x.toString(36);
  };

  // ---- Titles ----

  const SITES = { kitsu: "kitsu", mal: "myanimelist", myanimelist: "myanimelist", anidb: "anidb" };

  /** A title with the numbers that sites have for it, from Nuvio's names like tt0388629, kitsu:46474 or tmdb:209867. */
  function known({ id, more, film, name, year, at }) {
    const title = { film: Boolean(film), name: text(name), year: number(year), at: number(at), anilist: [] };
    for (const one of [id, ...list(more)]) {
      const [site, ...rest] = String(one ?? "").split(":");
      const its = rest.find((part) => /^\d+$/.test(part));
      if (/^tt\d+$/.test(site)) title.imdb = title.imdb ?? site;
      else if (site === "tmdb" && its) title.tmdb = title.tmdb ?? Number(its);
      else if (site === "anilist" && its) title.anilist.push(Number(its));
      else if (SITES[site] && its) title.site = title.site ?? [SITES[site], its];
    }
    return title;
  }
  /** What a title is kept under. */
  const nameOf = (t) => t.imdb ?? (t.anilist.length ? `anilist:${t.anilist[0]}` : t.site ? t.site.join(":") : t.tmdb ? `tmdb:${t.film ? "film" : "series"}:${t.tmdb}` : plain(t.name));

  /** What Jiten says about a title, as far as it is of use here. */
  function facts(deck) {
    const link = (kind, pattern) => (list(deck.links).filter((l) => l.linkType === kind).map((l) => pattern.exec(l.url)?.[1]).find(Boolean));
    return {
      deck: deck.deckId,
      kind: deck.mediaType,
      names: [deck.englishTitle, deck.romajiTitle, deck.originalTitle].map((name) => text(name)).filter(Boolean),
      year: Number(String(deck.releaseDate ?? "").slice(0, 4)) || 0,
      cover: /^https?:\/\//.test(deck.coverName) ? deck.coverName : "",
      about: text(deck.description, 400),
      hard: number(deck.difficultyRaw),
      words: number(deck.uniqueWordCount),
      speed: number(deck.speechSpeed),
      known: Math.min(100, number(deck.coverage) + number(deck.youngCoverage)),
      adult: list(deck.genres).includes(ADULTS_ONLY),
      liked: clamp((number(deck.externalRating) - 50) / 35, 0, 1),
      rank: number(deck.popularityRank) || 5000,
      anilist: Number(link(ANILIST, /\/anime\/(\d+)/)) || 0,
      tmdb: Number(link(TMDB, /\/(?:tv|movie)\/(\d+)/)) || 0,
      imdb: link(IMDB, /\/(tt\d+)/) ?? "",
    };
  }

  /** Which rows there are with these settings, for a host that cannot wait for an answer. */
  const rowsOf = ({ rows: { on, by = "both" } = {} }) => (on ? (by === "each" ? ["level", "seen"] : [ROWS[by] ? by : "both"]) : []).map((id) => ({ id, name: ROWS[id] }));

  globalThis.NuvigoAdvice = (host) => {
    const now = () => (host.now ? host.now() : Date.now());

    const read = async (name) => {
      try {
        return JSON.parse(await host.kept(name)) ?? null;
      } catch (_) {
        return null;
      }
    };
    const write = (name, value) => host.keep(name, JSON.stringify(value));

    /** Everything that is asked for one request, with its settings. */
    function visit(own) {
      const places = { ...PLACES, ...own.places };
      const keys = { ...own.keys };
      const trouble = new Set();

      /** Asks a service several things at once. What it has no answer for is null. */
      async function ask(service, questions) {
        if (!questions.length) return [];
        const key = keys[service];
        const answers = await host.ask(
          questions.map((question) => {
            const { path, body } = typeof question === "string" ? { path: question } : question;
            const headers = { Accept: "application/json", ...(key && { [service === "jiten" ? "X-Api-Key" : "X-API-Key"]: key }), ...(body && { "Content-Type": "application/json" }) };
            return { url: `${places[service]}/${path}`, method: body ? "POST" : "GET", headers, body: body ? JSON.stringify(body) : "" };
          }),
        );
        // Without a good key, Jiten still knows everything that is not about somebody.
        if (service === "jiten" && key && answers.some((a) => a?.status === 401)) {
          keys.jiten = "";
          return ask(service, questions);
        }
        return answers.map((answer) => {
          const { status = 0, text: said = "" } = answer ?? {};
          if (!status || [408, 425, 429].includes(status) || status >= 500) trouble.add(service);
          if (status < 200 || status > 299) return null;
          try {
            return JSON.parse(said);
          } catch (_) {
            trouble.add(service);
            return null;
          }
        });
      }
      const askOne = async (service, question) => (await ask(service, [question]))[0];
      const query = (all) => Object.entries(all).filter(([, value]) => value !== undefined && value !== "").map(([name, value]) => `${name}=${encodeURIComponent(value)}`).join("&");
      const decks = (questions) => ask("jiten", questions.map((q) => `media-deck/get-media-decks?${query({ limit: 50, ...q })}`));

      // ---- Which entry of Jiten a title is ----

      /** The numbers that AniList and IMDb have for titles that come from elsewhere. AniList counts each season. */
      async function numbers(titles) {
        const open = titles.filter((t) => !t.anilist.length && (t.imdb || t.site || t.tmdb));
        const include = "include=anilist,imdb,media,thetvdb-season,themoviedb-season";
        const answers = await ask("arm", open.map((t) => (t.site ? `ids?source=${t.site[0]}&id=${t.site[1]}&${include}` : t.imdb ? `imdb?id=${t.imdb}&${include}` : `themoviedb?id=${t.tmdb}&${include}`)));
        open.forEach((t, i) => {
          let found = (Array.isArray(answers[i]) ? answers[i] : [answers[i]]).filter((e) => e?.anilist);
          // TMDB counts films and series apart, so the same number can be both.
          if (!t.site && !t.imdb) found = found.filter((e) => (e.media === "MOVIE") === t.film);
          const season = (e) => e["thetvdb-season"] ?? e["themoviedb-season"] ?? 1;
          const early = (e) => (season(e) > 0 ? season(e) : 99) + (["TV", "ONA", "MOVIE"].includes(e.media) ? 0 : 50);
          found.sort((a, b) => early(a) - early(b));
          t.anilist = found.map((e) => e.anilist);
          t.imdb = t.imdb ?? found.map((e) => e.imdb).find(Boolean);
        });
        // What NihongoTracker has is a season, and this is the series.
        const seasons = titles.filter((t) => t.anilist.length && !t.imdb);
        const all = await others(seasons.map((t) => t.anilist[0]));
        for (const t of seasons) t.imdb = all.get(t.anilist[0])?.imdb ?? undefined;
      }
      /** What other sites call the entries of AniList. */
      async function others(ids) {
        const some = [...new Set(ids.filter(Boolean))];
        const answers = await ask("arm", chunks(some, 50).map((part) => ({ path: "ids?include=imdb,themoviedb,kitsu,myanimelist,anidb,anilist,media", body: part.map((anilist) => ({ anilist })) })));
        return new Map(answers.flatMap(list).filter((e) => e?.anilist).map((e) => [e.anilist, e]));
      }

      /** Finds what Jiten has for these titles, and gives each its `about`, or null. */
      async function find(titles) {
        const all = (await read("decks")) ?? {};
        const fresh = (t) => {
          const before = all[nameOf(t)];
          return before && now() - before.at < (before.deck ? 60 : 7) * DAY ? before : null;
        };
        const open = [];
        for (const t of titles) {
          t.key = nameOf(t);
          const before = t.deck ? null : fresh(t);
          if (before) Object.assign(t, { deck: before.deck, anilist: before.anilist, imdb: t.imdb ?? before.imdb });
          else if (!t.deck) open.push(t);
        }
        if (open.length) {
          const before = trouble.size;
          await numbers(open);
          const links = open.map((t) => [...t.anilist.slice(0, 2).map((n) => [ANILIST, n]), ...(t.imdb && t.film && !t.anilist.length ? [[IMDB, t.imdb]] : []), ...(t.tmdb && !t.anilist.length ? [[TMDB, t.tmdb]] : [])]);
          const flat = links.flat();
          const said = await ask("jiten", flat.map(([kind, id]) => `media-deck/by-link-id/${kind}/${id}`));
          const byLink = new Map(flat.map((link, i) => [link, list(said[i]).filter(Number.isInteger)]));
          // Of a title that no link leads to, only the same name counts. For a series that is the case with most dramas.
          const named = open.filter((t, i) => t.name && !links[i].some((link) => byLink.get(link).length));
          const names = await decks(named.map((t) => ({ titleFilter: t.name, limit: 20 })));
          const byName = new Map(
            named.map((t, i) => {
              const same = list(names[i]?.data).map(facts).filter((d) => (t.film ? [KINDS.film, KINDS.anime] : [KINDS.drama, KINDS.anime]).includes(d.kind) && d.names.some((name) => plain(name) === plain(t.name)));
              return [t, (same.find((d) => t.year && Math.abs(d.year - t.year) <= 1) ?? (t.year || same.length > 1 ? null : same[0]))?.deck ?? 0];
            }),
          );
          const possible = [...new Set(links.flatMap((some) => some.flatMap((link) => byLink.get(link))))];
          const kindOf = new Map((await about(possible)).filter(Boolean).map((d) => [d.deck, d.kind]));
          open.forEach((t, i) => {
            const fits = ([site], deck) => kindOf.get(deck) === (site === ANILIST ? KINDS.anime : t.film ? KINDS.film : KINDS.drama);
            t.deck = links[i].map((link) => byLink.get(link).find((deck) => fits(link, deck))).find(Boolean) ?? byName.get(t) ?? 0;
          });
          if (trouble.size === before) {
            for (const t of open) all[t.key] = { deck: t.deck, anilist: t.anilist, imdb: t.imdb, at: now() };
            const newest = Object.entries(all).sort(([, a], [, b]) => b.at - a.at).slice(0, 400);
            await write("decks", Object.fromEntries(newest));
          }
        }
        return titles;
      }

      /** What Jiten knows about its entries, in the same order. */
      async function about(ids, more = {}) {
        const answers = await decks(chunks(ids, 50).map((some) => ({ deckIds: some.join(","), ...more })));
        const all = new Map(answers.flatMap((answer) => list(answer?.data)).map((deck) => [deck.deckId, facts(deck)]));
        return ids.map((id) => all.get(id) ?? null);
      }

      // ---- The level ----

      /** Where somebody is: a difficulty from 0 to 5, or how much of the words they want to know, in percent. */
      async function level() {
        const { level: chosen = "auto", harder = 0 } = own.rows ?? {};
        if (chosen !== "auto") return { hard: clamp(number(Number(chosen)), 0, 4) + 0.5, wide: 0.5, text: levelName(Number(chosen)) };
        const step = clamp(number(harder), -1, 1);
        if (keys.jiten) {
          const words = await knownWords();
          if (words >= ENOUGH_WORDS) return { hard: 1.5, wide: 0.5, percent: [95, 90, 83][step + 1], text: `${large(words)} words, from Jiten` };
        }
        if (keys.nihongotracker) {
          const said = await askOne("nihongotracker", "media-recommendations/level?category=listening&types=anime&limit=1");
          if (said?.hasHistory && said.comfortJiten > 0) return { hard: clamp(said.comfortJiten + step * 0.5, 0.3, 4.7), wide: 0.4, text: `${levelName(said.comfortJiten)} ${said.comfortJiten.toFixed(1)}, from NihongoTracker` };
        }
        return { hard: 1.5 + step * 0.5, wide: 0.5, unknown: true, text: `${LEVELS[1]}, until something is known about yours` };
      }
      async function knownWords() {
        const said = keys.jiten ? await askOne("jiten", "user/vocabulary/known-ids/amount") : null;
        return said ? ["young", "mature", "mastered", "wordSetMastered"].reduce((sum, name) => sum + number(said[name]), 0) : 0;
      }
      /** How well something suits the level, from 0 to 1. */
      const suits = (deck, at) => {
        if (at.percent && deck.known) return Math.exp(-(((deck.known - at.percent) / (deck.known < at.percent ? 6 : 9)) ** 2));
        return Math.exp(-(((deck.hard - at.hard) / 0.7) ** 2));
      };

      // ---- What somebody has seen ----

      /** The newest first: from Nuvio, NihongoTracker and Jiten. */
      async function watched(seen) {
        const all = list(seen).map(known);
        if (keys.nihongotracker) {
          const me = await account();
          const types = ["anime", "tv show", "movie"];
          const logs = me ? await ask("nihongotracker", types.map((type) => `users/${encodeURIComponent(me)}/gantt?type=${encodeURIComponent(type)}`)) : [];
          types.forEach((type, i) => {
            for (const m of list(logs[i])) {
              const [, letter, id] = /^([ms]?)(\d+)$/.exec(m.mediaId) ?? [];
              if (id) all.push({ film: type === "movie", name: text(m.title), at: Date.parse(m.lastLogDate) || 0, anilist: letter ? [] : [Number(id)], ...(letter && { tmdb: Number(id) }) });
            }
          });
        }
        all.sort((a, b) => b.at - a.at);
        if (keys.jiten) {
          // It does not say when. What somebody likes most, or watches now, comes first.
          const mine = list(await askOne("jiten", "user/media-list")).filter((d) => Object.values(KINDS).includes(d.mediaType) && d.status !== PLANNED);
          mine.sort((a, b) => Boolean(b.isFavourite) - Boolean(a.isFavourite) || (a.status || 9) - (b.status || 9));
          for (const d of mine) all.push({ deck: d.deckId, film: d.mediaType === KINDS.film, name: text(d.englishTitle || d.originalTitle), at: 0, anilist: [], dropped: d.status === DROPPED });
        }
        const met = new Set();
        return all.filter((t) => {
          const key = t.deck ? `deck:${t.deck}` : nameOf(t);
          return key && !met.has(key) && met.add(key);
        });
      }

      // ---- Titles for a row ----

      const kinds = () => Object.entries(KINDS).filter(([name]) => list(own.rows?.kinds ?? Object.keys(KINDS)).includes(name)).map(([, kind]) => kind);

      /** Well-known titles at a level, the best ones first. */
      async function atLevel(at, weights) {
        const some = kinds();
        const pages = (window, offset) => some.map((mediaType) => ({ mediaType, offset, excludeSequels: true, sortBy: "popularity", ...window }));
        let found = [];
        if (at.percent) {
          // Who begins knows little of everything, so it goes down until there is something.
          for (let least = at.percent - 6; least > 30 && found.length < 40; least -= 8) found = await decks(pages({ totalCoverageMin: least, totalCoverageMax: Math.min(100, at.percent + 6) }, 0)).then(join);
        }
        if (!found.length) {
          const window = { difficultyMin: Math.max(0, at.hard - at.wide).toFixed(2), difficultyMax: (at.hard + at.wide).toFixed(2) };
          found = join(await decks([...pages(window, 0), ...pages(window, 50)]));
        }
        const rank = new Map();
        const scored = found.map((deck) => {
          const place = rank.get(deck.kind) ?? 0;
          rank.set(deck.kind, place + 1);
          return { deck, score: ((0.6 + 0.4 * dice(deck.deck)) / (1 + place / 25)) * suits(deck, at) };
        });
        return mix(scored, weights);
      }
      const join = (answers) => answers.flatMap((answer) => list(answer?.data)).map(facts);

      /** Similar to what was watched, the closest first. With a level, what suits it comes before the rest. */
      async function similar(seeds, at) {
        const answers = await ask("jiten", seeds.map((t) => `media-deck/get-similar-decks/${t.deck}?mediaType=${t.kind}&limit=60`));
        const scores = new Map();
        answers.forEach((answer, i) => {
          list(answer).forEach((one, place, { length }) => {
            const deck = one?.deck;
            if (!Number.isInteger(deck?.deckId) || deck.parentDeckId) return;
            const share = 0.85 ** i * (1 - place / (length + 20)) * (0.9 + 0.2 * dice(deck.deckId)) * (at ? suits(facts(deck), at) : 1);
            scores.set(deck.deckId, (scores.get(deck.deckId) ?? 0) + share);
          });
        });
        // With a level, what is much too hard or too easy is left out. Of the others, what many people like comes first.
        const best = [...scores].filter(([, score]) => score > (at ? 0.15 : 0)).sort(([, a], [, b]) => b - a).slice(0, 150);
        const worth = (deck) => scores.get(deck.deck) * (0.5 + deck.liked) * (0.4 + 0.6 / (1 + deck.rank / 400));
        return (await about(best.map(([deck]) => deck), { excludeSequels: true })).filter(Boolean).sort((a, b) => worth(b) - worth(a));
      }

      /** One list from several kinds of media, each as often as its weight says. */
      function mix(scored, weights) {
        const piles = new Map(kinds().map((kind) => [kind, scored.filter((s) => s.deck.kind === kind).sort((a, b) => b.score - a.score)]));
        const taken = new Map();
        const all = [];
        for (;;) {
          const next = [...piles].filter(([, pile]) => pile.length).sort(([a], [b]) => weights[b] / ((taken.get(b) ?? 0) + 1) - weights[a] / ((taken.get(a) ?? 0) + 1))[0];
          if (!next) return all;
          taken.set(next[0], (taken.get(next[0]) ?? 0) + 1);
          all.push(next[1].shift().deck);
        }
      }

      const today = Math.floor(now() / DAY);
      /** From 0 to 1, and the same all day long: so a row has another order tomorrow. */
      const dice = (n) => {
        let x = Math.imul(n ^ Math.imul(today, 40503), 2654435761) >>> 0;
        x = Math.imul(x ^ (x >>> 15), 2246822519) >>> 0;
        return ((x ^ (x >>> 13)) >>> 0) / 4294967296;
      };

      /** What an addon answers for a row, without what somebody has seen. */
      async function metas(titles, gone) {
        const other = await others(titles.map((t) => t.anilist));
        const met = new Set(gone.ids);
        const elsewhere = (its) => Object.values(SITES).some((site) => its?.[site] && gone.ids.has(`${site}:${its[site]}`));
        const namesake = (t, film) => t.names.some((name) => ["", t.year].some((year) => gone.names.has(`${film}:${year}:${plain(name)}`)));
        const all = [];
        for (const t of titles) {
          if (t.adult || gone.decks.has(t.deck) || gone.anilist.has(t.anilist)) continue;
          const its = other.get(t.anilist);
          if (elsewhere(its)) continue;
          const tmdb = t.tmdb || its?.themoviedb;
          const id = t.imdb || its?.imdb || (tmdb ? `tmdb:${tmdb}` : "");
          const film = its ? its.media === "MOVIE" : t.kind === KINDS.film;
          // Films and series have the same numbers at TMDB. All seasons of a series are one title for Nuvio.
          const name = id.startsWith("tmdb:") ? `${film ? "film" : "series"}:${id}` : id;
          if (!id || !t.names.length || met.has(name) || namesake(t, film)) continue;
          met.add(name);
          all.push({ id, type: film ? "movie" : "series", name: t.names[0], ...(t.cover && { poster: t.cover, posterShape: "poster" }), ...(t.year && { releaseInfo: String(t.year) }), ...(t.about && { description: t.about }), hard: t.hard, known: t.known });
          if (all.length === SIZE) break;
        }
        return all;
      }

      /** NihongoTracker's own advice, in the form of Jiten's facts. */
      async function fromTracker(which) {
        const types = { [KINDS.anime]: "anime", [KINDS.drama]: "tv show", [KINDS.film]: "movie" };
        const path = which === "level" ? `media-recommendations/level?category=listening&types=${encodeURIComponent(kinds().map((kind) => types[kind]).join(","))}&limit=30` : "media-recommendations/taste?type=anime&limit=30&hideListed=true";
        if (which !== "level" && !kinds().includes(KINDS.anime)) return [];
        return list((await askOne("nihongotracker", path))?.items).flatMap((m) => {
          const [, letter, id] = /^([ms]?)(\d+)$/.exec(m.contentId) ?? [];
          if (!id) return [];
          const names = [m.title?.contentTitleEnglish, m.title?.contentTitleRomaji, m.title?.contentTitleNative].map((name) => text(name)).filter(Boolean);
          const cover = [m.contentImage, m.coverImage].find((url) => /^https?:\/\//.test(url ?? "")) ?? "";
          return { deck: 0, kind: letter ? (letter === "m" ? KINDS.film : KINDS.drama) : KINDS.anime, names, cover, about: "", year: 0, hard: number(m.jitenDifficulty), known: 0, adult: Boolean(m.isAdult || m.isAdultImage), anilist: letter ? 0 : Number(id), tmdb: letter ? Number(id) : 0, imdb: "" };
        });
      }

      async function row(id, seen) {
        const history = await watched(seen);
        const newest = history.slice(0, 40);
        await find(newest);
        const gone = {
          ids: new Set(history.flatMap((t) => [t.imdb, t.site?.join(":"), t.tmdb && `${t.film ? "film" : "series"}:tmdb:${t.tmdb}`].filter(Boolean))),
          decks: new Set(history.map((t) => t.deck).filter(Boolean)),
          anilist: new Set(history.flatMap((t) => t.anilist)),
          // Addons have numbers of their own, and most dramas none that all sites know. Then it is the name, with the year if there is one.
          names: new Set(history.filter((t) => plain(t.name)).flatMap((t) => (t.year ? [-1, 0, 1].map((by) => t.year + by) : [""]).map((year) => `${t.film}:${year}:${plain(t.name)}`))),
        };
        let titles;
        if (own.rows?.from === "nihongotracker" && keys.nihongotracker) {
          const [first, second] = [id !== "seen" ? await fromTracker("level") : [], id !== "level" ? await fromTracker("taste") : []];
          const twice = new Set(second.map((t) => t.anilist).filter((n) => n && first.some((t) => t.anilist === n)));
          titles = [...first.filter((t) => twice.has(t.anilist)), ...alternate(first.filter((t) => !twice.has(t.anilist)), second.filter((t) => !twice.has(t.anilist)))];
        } else {
          const at = id === "seen" ? null : await level();
          const decks = newest.filter((t) => t.deck && !t.dropped);
          const their = new Map((await about([...new Set(decks.map((t) => t.deck))])).filter(Boolean).map((d) => [d.deck, d.kind]));
          const seeds = decks.map((t) => ({ deck: t.deck, kind: their.get(t.deck) })).filter((t) => kinds().includes(t.kind));
          // Who only watches anime gets few dramas.
          const weights = { [KINDS.anime]: 2, [KINDS.drama]: 1, [KINDS.film]: 1 };
          for (const { kind } of seeds) weights[kind] += 1;
          titles = id === "level" ? [] : await similar(seeds.slice(0, 5), at);
          if (id === "level" || (id === "both" && titles.length < SIZE)) titles.push(...(await atLevel(at, weights)));
        }
        return metas(titles, gone);
      }
      const alternate = (a, b) => Array.from({ length: Math.max(a.length, b.length) }, (_, i) => [a[i], b[i]]).flat().filter(Boolean);

      // ---- Numbers ----

      /** The name of the account at NihongoTracker, and with `whole` everything it says about it. */
      async function account(whole) {
        const said = keys.nihongotracker ? await askOne("nihongotracker", "users/me") : null;
        return whole ? said : text(said?.username);
      }

      async function general() {
        // Jiten only knows one of them, so without NihongoTracker there is nothing to choose.
        const show = keys.nihongotracker ? list(own.numbers?.show) : ["words"];
        const parts = [];
        if (keys.nihongotracker && show.some((id) => id !== "words")) {
          const me = await account(true);
          if (me?.username) {
            const [week, total] = await ask("nihongotracker", ["week", ...(show.includes("total") ? ["total"] : [])].map((range) => `users/${encodeURIComponent(me.username)}/stats?timeRange=${range}&type=all`));
            const days = number(week?.streaks?.currentStreak ?? me.stats?.currentStreak);
            parts.push(["level", number(me.stats?.userLevel), (n) => [`Level ${n}`, `Level ${n}`]]);
            parts.push(["streak", days, (n) => [n === 1 ? "1 day in a row" : `${large(n)} days in a row`, n === 1 ? "1 day" : `${large(n)} days`]]);
            parts.push(["week", number(week?.totals?.totalTimeHours), (n) => [`${hours(n)} h this week`, `${hours(n)} h`]]);
            parts.push(["total", number(total?.totals?.totalTimeHours), (n) => [`${hours(n)} h in total`, `${hours(n)} h in total`]]);
          }
        }
        if (show.includes("words")) parts.push(["words", await knownWords(), (n) => [`${large(n)} words`, `${large(n)} words`]]);
        return parts.filter(([id, n]) => show.includes(id) && n >= 0.05).map(([id, n, say]) => ({ id, text: say(n)[0], short: say(n)[1] }));
      }

      /** The quiet line on the page of a title. */
      async function line(asked) {
        const show = list(own.title?.show);
        const [title] = await find([known(asked)]);
        const [deck] = title.deck ? await about([title.deck]) : [];
        const parts = [];
        if (deck) {
          if (deck.hard > 0) parts.push(["difficulty", `${deck.hard.toFixed(1)} ${levelName(deck.hard)}`]);
          if (keys.jiten && deck.known > 0) parts.push(["known", `${Math.floor(deck.known)} % known`]);
          if (deck.words) parts.push(["words", `${large(deck.words)} words`]);
          // Of the well-known titles, a tenth is slower than 255 beats in a minute and a quarter faster than 340.
          if (deck.speed) parts.push(["speed", deck.speed < 260 ? "slow speech" : deck.speed > 340 ? "fast speech" : "normal speech"]);
        }
        const mine = parts.filter(([id]) => show.includes(id));
        if (mine.length) mine[0] = [mine[0][0], `Jiten ${mine[0][1]}`];
        if (keys.nihongotracker && show.includes("time")) {
          const ids = title.anilist.length ? title.anilist.slice(0, 12).map((n) => [n, "anime"]) : title.tmdb ? [[`${title.film ? "m" : "s"}${title.tmdb}`, title.film ? "movie" : "tv show"]] : [];
          const said = await ask("nihongotracker", ids.map(([id, type]) => `logs/stats/media?mediaId=${id}&type=${encodeURIComponent(type)}`));
          const time = said.reduce((sum, one) => sum + number(one?.total?.hours), 0);
          if (time >= 0.05) mine.push(["time", `${hours(time)} h watched`]);
        }
        return { parts: mine.map(([id, said]) => ({ id, text: said })), link: deck ? `https://jiten.moe/decks/media/${deck.deck}/detail` : "" };
      }

      async function check(service, key) {
        keys[service] = key;
        const [answer] = await host.ask([service === "jiten" ? { url: `${places.jiten}/user/profile`, method: "GET", headers: { Accept: "application/json", "X-Api-Key": key }, body: "" } : { url: `${places.nihongotracker}/users/me`, method: "GET", headers: { Accept: "application/json", "X-API-Key": key }, body: "" }]);
        const { status = 0, text: said = "" } = answer ?? {};
        if (status === 401 || status === 403) return { problem: "key" };
        if (status !== 200) return { problem: `${NAMES[service]} ${status ? `answers with ${status}` : "cannot be reached"}` };
        try {
          const about = JSON.parse(said);
          return { name: text(about.displayName ?? about.username) || "?" };
        } catch (_) {
          return { problem: `${NAMES[service]} gives no useful answer` };
        }
      }

      return { trouble, row, general, line, level, check };
    }

    /**
     * What is kept under a name, if it belongs to the same settings, or with `fresh` something new. After trouble with a
     * service the good answer from before stays, and there is a pause.
     */
    async function kept(name, mark, age, { fresh, own, seen }, empty, make) {
      const before = await read(name);
      const same = before?.sign === mark ? before : null;
      const rests = same && now() - (same.failed ?? 0) < PATIENCE;
      // A row from before anybody knew what was watched does not have to get old first.
      const blind = same?.value.blind && list(seen).length > 0;
      if (!fresh) return { ...(same?.value ?? empty), old: !same || ((blind || now() - same.at > age) && !rests) };
      const visited = visit(own);
      const value = await make(visited);
      if (visited.trouble.size) {
        const good = same?.value && !same.nothing;
        await write(name, { sign: mark, at: good ? same.at : 0, failed: now(), value: good ? same.value : value, ...(!good && { nothing: true }) });
        return { ...(good ? same.value : value), old: false, trouble: [...visited.trouble] };
      }
      await write(name, { sign: mark, at: now(), value });
      return { ...value, old: false };
    }

    const marks = {
      rows: (own) => JSON.stringify([own.rows?.level, own.rows?.harder, own.rows?.from, own.rows?.kinds, sign(own.keys?.jiten ?? ""), sign(own.keys?.nihongotracker ?? "")]),
      numbers: (own) => JSON.stringify([own.numbers?.show, sign(own.keys?.jiten ?? ""), sign(own.keys?.nihongotracker ?? "")]),
      title: (own) => JSON.stringify([own.title?.show, sign(own.keys?.jiten ?? ""), sign(own.keys?.nihongotracker ?? "")]),
    };

    const does = {
      rows: ({ own }) => ({ rows: rowsOf(own) }),

      async row(request) {
        const { id, own, seen } = request;
        if (!ROWS[id] || !own.rows?.on) return { metas: [], old: false };
        const { metas, blind, ...rest } = await kept(`row.${id}`, marks.rows(own), 12 * HOUR, request, { metas: [] }, async (visit) => ({ metas: await visit.row(id, seen), blind: !list(seen).length }));
        // What was watched since then goes at once.
        const gone = new Set(list(seen).flatMap((t) => [t.id, ...list(t.more)]));
        const posters = own.title?.on && own.title.posters;
        const shown = metas.filter((m) => !gone.has(m.id)).map(({ hard, known, ...meta }) => {
          const said = posters && (known ? `${Math.floor(known)} % known` : hard ? `${levelName(hard)} ${hard.toFixed(1)}` : "");
          return said ? { ...meta, status: `· ${said}` } : meta;
        });
        return { metas: shown, ...rest };
      },

      numbers(request) {
        if (!request.own.numbers?.on) return { parts: [], old: false };
        return kept("numbers", marks.numbers(request.own), 10 * 60000, request, { parts: [] }, async (visit) => ({ parts: await visit.general() }));
      },

      /** The lines of the titles that were opened last are together under one name. */
      async title(request) {
        const { own, title, fresh } = request;
        if (!own.title?.on || !title) return { parts: [], link: "", old: false };
        const mark = marks.title(own);
        const name = nameOf(known(title));
        const all = (await read("titles")) ?? {};
        const before = all[name]?.sign === mark ? all[name] : null;
        // The time grows with each episode.
        const age = own.title.show?.includes("time") && own.keys?.nihongotracker ? 10 * 60000 : 12 * HOUR;
        if (!fresh) return { parts: [], link: "", ...before?.value, old: !before || now() - before.at > age };
        const visited = visit(own);
        const value = await visited.line(title);
        if (visited.trouble.size) return { ...(before?.value ?? value), old: false, trouble: [...visited.trouble] };
        const again = (await read("titles")) ?? {};
        again[name] = { sign: mark, at: now(), value };
        await write("titles", Object.fromEntries(Object.entries(again).sort(([, a], [, b]) => b.at - a.at).slice(0, 200)));
        return { ...value, old: false };
      },

      level: (request) => kept("level", marks.rows(request.own), HOUR, request, { text: "" }, async (visit) => ({ text: (await visit.level()).text })),

      account: ({ own, service, key }) => visit(own).check(service, key),
    };

    return { answer: async (request) => (does[request.do] ? does[request.do](request) : {}) };
  };
  globalThis.NuvigoAdvice.rows = rowsOf;
})();
