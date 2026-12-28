// Recommendations, and what the Japanese of a title is like, from Jiten and NihongoTracker, for people who learn
// Japanese. All of it is off until somebody switches it on.
//
// Every version of Nuvigo uses this one script. On Samsung and LG TVs it runs in the page, on Android in the JavaScript
// that Nuvio has for its plugins, and on computers in the program (src/advice.rs). So it uses nothing that only a
// browser has. Its host gives it these, and each may answer with a promise:
//
//   ask([{ url, method, headers, body }…])   does them at once and answers with [{ status, text }…], status 0 without one
//   kept(name), keep(name, text)             remember a text over the next start. There are about fifteen names
//   now()                                    the time in milliseconds
//
// Almost everything comes from a list of all titles that Jiten has (titles/build.py), which is loaded once and then kept.
// So a difficulty is there at once, and Jiten is only asked for what is about somebody: how much of a title they know,
// and what is like the titles that they have watched.
//
// `answer(request)` never waits for a service: it says what is known, and with `old: true` that the host should ask once
// more with `fresh: true`, in the background. With `other: true` it is not yet what the settings ask for, so what is new
// has to be shown as soon as it is there. A row is ready when it is kept, as `row.` and its id: the first ones long before
// a fresh answer for all of them. A page that stays has `open()`, which reads the list, and then `about(title)`, which
// says at once what the list has: { deck, number: "1.1", level: "Easy", link }, or null. `own` has the settings:
//
//   { places, keys: { jiten, nihongotracker },
//     rows: { on, show: ["both", "level", "seen", "beginner", "easy", "average", "hard", "expert"],
//             level: "auto" | 0…4, harder: -1 | 0 | 1, from: "jiten" | "nihongotracker", kinds: ["anime", "drama", "film"] },
//     numbers: { on, show: ["level", "streak", "week", "total", "words"] },
//     title: { on, show: ["difficulty", "known", "words", "speed", "time"], posters } }
//
//   { do: "list", own }                              → { made, count, old }, where kept("list") has it
//   { do: "rows", own, seen: [title…] }              → { rows: [{ id, name, metas: [what an addon would answer…], old, other }…], old }
//   { do: "known", own, decks: [number…] }           → { known: { deck: percent }, old }, without decks all that is kept
//   { do: "title", own, title }                      → { parts: [{ id, text }…], link, old }
//   { do: "numbers", own }                           → { parts: [{ id, text, short }…], old }
//   { do: "level", own }                             → { text, old }
//   { do: "account", own, service, key }             → { name } or { problem }
//
// A title is { id: "tt0388629" or "kitsu:46474" or "tmdb:209867", more: [other ids], film, name, year, at }. `seen` has
// everything that was watched, as nothing of it is recommended. The newest titles there say what somebody likes.
(() => {
  "use strict";
  const HOUR = 3600000;
  const DAY = 24 * HOUR;
  const PLACES = { jiten: "https://api.jiten.moe/api", nihongotracker: "https://nihongotracker.app/api", titles: "https://github.com/delfostdev/nuvigo/releases/download/titles/titles.json", pictures: "https://images.metahub.space" };
  const NAMES = { jiten: "Jiten", nihongotracker: "NihongoTracker" };
  const LEVELS = ["Beginner", "Easy", "Average", "Hard", "Expert"];
  const BY_LEVEL = LEVELS.map((name) => name.toLowerCase());
  const ROWS = { both: "Recommended for you", level: "For your level", seen: "Like what you have watched", ...Object.fromEntries(LEVELS.map((name) => [name.toLowerCase(), `${name} Japanese`])) };
  const ORDER = Object.keys(ROWS);
  const KINDS = { anime: 1, drama: 2, film: 3 }; // Jiten's numbers for them. A film that is an anime is an anime there
  const DROPPED = 4; // in somebody's list there
  const PLANNED = 1;
  const SIZE = { both: 100 }; // titles in a row
  const USUAL_SIZE = 60;
  const AHEAD = 20; // that many titles at the beginning of a row are not at the beginning of the next ones
  const CHOICE = 300; // titles that a row is made of, as some of them are left out
  const ASKED = 200; // titles that Jiten is asked about for a level
  const SEEDS = 5; // titles whose likes are recommended
  const ENOUGH_WORDS = 300; // with fewer known words, Jiten cannot say much about what somebody understands
  const PATIENCE = 60000; // after trouble with a service, until it is asked again
  const LIST_AGE = 2 * DAY;
  const KNOWN_AGE = 3; // days

  const list = (value) => (Array.isArray(value) ? value : []);
  const number = (value) => (typeof value === "number" && isFinite(value) ? value : 0);
  const text = (value, most = 200) => (typeof value === "string" ? value.trim().slice(0, most) : "");
  const plain = (title) => text(title).toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  const chunks = (all, size) => Array.from({ length: Math.ceil(all.length / size) }, (_, i) => all.slice(i * size, (i + 1) * size));
  const clamp = (value, least, most) => Math.min(most, Math.max(least, value));
  const levelOf = (hard) => clamp(Math.floor(hard), 0, 4);
  /** A difficulty with one decimal, as in StudyTitles.kt: 1.15 → 1.2 */
  const tenths = (hard) => (Math.round(Math.round(hard * 100) / 10) / 10).toFixed(1);
  /** 5239 → 5,239 */
  const large = (value) => String(Math.round(value)).replace(/\B(?=(\d{3})+$)/g, ",");
  /** Hours, with one decimal while they are few. */
  const hours = (value) => (value < 10 ? String(Math.round(value * 10) / 10) : large(value));
  const linkOf = (deck) => `https://jiten.moe/decks/media/${deck}/detail`;
  /** A short sign for a text, which says nothing about it. */
  const sign = (value) => {
    let x = 0x811c9dc5;
    for (let i = 0; i < value.length; i++) x = Math.imul(x ^ value.charCodeAt(i), 0x01000193) >>> 0;
    return x.toString(36);
  };

  // ---- Titles ----

  const SITES = { kitsu: "kitsu", mal: "mal", myanimelist: "mal", anidb: "anidb", anilist: "anilist" };

  /** A title with the numbers that sites have for it, from Nuvio's names like tt0388629, kitsu:46474 or tmdb:209867. */
  function named({ id, more, film, name, year, at }) {
    const title = { film: Boolean(film), name: text(name), year: number(year), at: number(at), sites: [] };
    for (const one of [id, ...list(more)]) {
      const [site, ...rest] = String(one || "").split(":");
      const its = rest.find((part) => /^\d+$/.test(part));
      if (/^tt\d+$/.test(site)) title.sites.push(["imdb", Number(site.slice(2))]);
      else if (site === "tmdb" && its) title.sites.push(["tmdb", Number(its)]);
      else if (SITES[site] && its) title.sites.push([SITES[site], Number(its)]);
    }
    return title;
  }

  /** The list of all titles: a column for each thing that is known, and a quick way to a title. */
  function shelfOf(said) {
    const all = JSON.parse(said);
    if (!Array.isArray(all.deck) || !all.deck.length || all.names.length !== all.deck.length) throw new Error("this is not the list");
    const ways = {};
    const way = (site) => {
      if (ways[site]) return ways[site];
      const to = (ways[site] = new Map());
      all[site].forEach((n, i) => {
        if (!n) return;
        const key = site === "tmdb" ? n * 2 + all.film[i] : n; // films and series have the same numbers there
        // For Nuvio all seasons are one title, and the first one says what it is like.
        if (!to.has(key) || (all.later[to.get(key)] === 1 && all.later[i] !== 1)) to.set(key, i);
      });
      return to;
    };
    let names = null;
    /** Titles that IMDb has no number for, by their names. */
    const byName = () => {
      if (names) return names;
      names = new Map();
      all.names.forEach((some, i) => {
        if (all.imdb[i] || all.later[i]) return;
        for (const name of new Set(some.split("\n").map(plain))) if (name) names.set(name, [...(names.get(name) || []), i]);
      });
      return names;
    };
    /** Where a title is in the list, or -1. */
    const place = (title) => {
      for (const [site, n] of title.sites) {
        const i = way(site).get(site === "tmdb" ? n * 2 + Number(title.film) : n);
        if (i !== undefined) return i;
      }
      const same = title.name ? list(byName().get(plain(title.name))).filter((i) => all.film[i] === Number(title.film)) : [];
      const close = same.find((i) => title.year && Math.abs(all.year[i] - title.year) <= 1);
      return close !== undefined ? close : !title.year && same.length === 1 ? same[0] : -1;
    };
    /** The titles of some kinds between two difficulties. The second one is not in it. */
    const between = (least, below, kinds) => {
      const some = [];
      for (let i = 0; i < all.deck.length; i++) if (all.hard[i] >= least * 100 && all.hard[i] < below * 100 && kinds.includes(all.kind[i]) && !all.later[i]) some.push(i);
      return some;
    };
    const most = {}; // of the lists that a title of its kind is in
    all.lists.forEach((n, i) => (most[all.kind[i]] = Math.max(most[all.kind[i]] || 1, n)));
    const at = (i) => ({
      i, deck: all.deck[i], kind: all.kind[i], film: Boolean(all.film[i]), hard: all.hard[i] / 100, words: all.words[i], speed: all.speed[i], year: all.year[i], later: all.later[i],
      name: all.names[i].split("\n")[0], id: all.imdb[i] ? `tt${String(all.imdb[i]).padStart(7, "0")}` : all.tmdb[i] ? `tmdb:${all.tmdb[i]}` : "",
      cover: all.cover[i] || `https://cdn.jiten.moe/${all.deck[i]}/cover.jpg`, art: all.art ? all.art[i] : 0,
      // From 0 to 1: how good people find it, and how many have it in a list.
      liked: clamp((all.rating[i] - 50) / 35, 0, 1), popular: Math.log(1 + all.lists[i]) / Math.log(1 + most[all.kind[i]]),
    });
    /** The names that NihongoTracker has for a title and all its seasons. */
    const logged = (i) => {
      const seasons = all.imdb[i] ? all.imdb.flatMap((n, k) => (n === all.imdb[i] ? [k] : [])) : [i];
      if (all.anilist[i]) return seasons.filter((k) => all.anilist[k]).slice(0, 12).map((k) => [String(all.anilist[k]), "anime"]);
      return all.tmdb[i] ? [[`${all.film[i] ? "m" : "s"}${all.tmdb[i]}`, all.film[i] ? "movie" : "tv show"]] : [];
    };
    return { made: text(all.made), count: all.deck.length, art: Boolean(all.art), place, at, between, logged, deck: (n) => way("deck").get(n) };
  }

  /** Which rows there are with these settings, for a host that cannot wait for an answer. */
  const rowsOf = ({ rows: { on, show = ["both", "level"] } = {} }) => (on ? ORDER.filter((id) => list(show).includes(id)) : []).map((id) => ({ id, name: ROWS[id] }));

  globalThis.NuvigoAdvice = (host) => {
    const now = () => (host.now ? host.now() : Date.now());

    const read = async (name) => {
      try {
        return JSON.parse(await host.kept(name)) || null;
      } catch (_) {
        return null;
      }
    };
    const write = (name, value) => host.keep(name, JSON.stringify(value));

    // ---- The list ----

    let shelf = null;
    /** The list that is kept, or null. */
    async function shelved() {
      try {
        if (!shelf) shelf = shelfOf(await host.kept("list"));
      } catch (_) {}
      return shelf;
    }
    let loading = null; // rows and titles both need it
    let learning = Promise.resolve(); // one after the other, as two at once would each keep only their own
    const load = (places) => (loading = loading || fetched(places).finally(() => (loading = null)));
    /** A new list. The one from before stays when that does not work. */
    async function fetched(places) {
      const [answer] = await host.ask([{ url: places.titles, method: "GET", headers: { Accept: "*/*" }, body: "" }]);
      try {
        const { status = 0, text: said = "" } = answer || {};
        if (status !== 200) throw new Error(`no list: ${status}`);
        const next = shelfOf(said);
        await host.keep("list", said);
        await write("listed", { at: now(), made: next.made, count: next.count, art: next.art });
        shelf = next;
      } catch (_) {
        await write("listed", { ...(await read("listed")), failed: now() });
      }
      return shelved();
    }
    /** Whether it is time for a new list. One from before 0.8.1 does not say which titles have pictures. */
    async function outdated() {
      const { at = 0, failed = 0, art } = (await read("listed")) || {};
      return now() - at > (art ? LIST_AGE : HOUR) && now() - failed > PATIENCE;
    }

    /** Everything that is asked for one request, with its settings. When it is quiet, only what is kept counts. */
    function visit(own, quiet = false) {
      const places = { ...PLACES, ...own.places };
      const keys = { ...own.keys };
      const trouble = new Set();
      const titles = async () => {
        const all = await shelved();
        return quiet || (all && (all.art || !(await outdated()))) ? all : load(places);
      };

      /** Asks a service several things at once. What it has no answer for is null. */
      async function ask(service, questions) {
        if (!questions.length || quiet || trouble.has(service)) return questions.map(() => null);
        const key = keys[service];
        const answers = await host.ask(
          questions.map((path) => ({ url: `${places[service]}/${path}`, method: "GET", headers: { Accept: "application/json", ...(key && { [service === "jiten" ? "X-Api-Key" : "X-API-Key"]: key }) }, body: "" })),
        );
        // Without a good key, Jiten still knows everything that is not about somebody.
        if (service === "jiten" && key && answers.some((a) => a && a.status === 401)) {
          keys.jiten = "";
          return ask(service, questions);
        }
        return answers.map((answer) => {
          const { status = 0, text: said = "" } = answer || {};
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
      const query = (all) => Object.entries(all).map(([name, value]) => `${name}=${encodeURIComponent(value)}`).join("&");
      const decks = async (questions) => (await ask("jiten", questions.map((q) => `media-deck/get-media-decks?${query({ limit: 50, ...q })}`))).map((answer) => answer && list(answer.data));

      /** For what several rows need. */
      const once = (make) => {
        let said = null;
        return (...of) => (said = said || make(...of));
      };
      const today = Math.floor(now() / DAY);
      /** From 0 to 1, and the same all day long: so a row has another order tomorrow. */
      const dice = (n) => {
        let x = Math.imul(n ^ Math.imul(today, 40503), 2654435761) >>> 0;
        x = Math.imul(x ^ (x >>> 15), 2246822519) >>> 0;
        return ((x ^ (x >>> 13)) >>> 0) / 4294967296;
      };

      // ---- What only Jiten can say ----

      const whose = () => sign(keys.jiten || "");
      const knownNow = async () => {
        const store = await read("known");
        return store && store.sign === whose() ? store.decks : {};
      };
      /** What titles are about, by Jiten's number. The ones that were asked for last are at the end. */
      const described = async () => new Map(list(await read("about")));
      /** Keeps what its entries say: how much of them somebody knows, and what they are about. */
      const learn = (...what) => (learning = learning.catch(() => {}).then(() => keep(...what)));
      async function keep(some, asked = []) {
        const found = new Map(some.map((deck) => [deck.deckId, deck]));
        const about = await described();
        for (const deck of new Set([...found.keys(), ...asked])) {
          about.delete(deck);
          about.set(deck, found.has(deck) ? text(found.get(deck).description, 300) : "");
        }
        await write("about", [...about].slice(-1500));
        if (!keys.jiten) return;
        const known = await knownNow();
        for (const deck of new Set([...found.keys(), ...asked])) {
          const its = found.get(deck) || {};
          known[deck] = [Math.floor(Math.min(100, number(its.coverage) + number(its.youngCoverage))), today];
        }
        await write("known", { sign: whose(), decks: known });
      }
      const stale = (one) => !one || today - one[1] >= KNOWN_AGE;
      /** Makes sure that this is known of some entries. */
      async function look(some, abouts = true) {
        if (quiet) return;
        const [known, about] = [await knownNow(), await described()];
        const open = [...new Set(some)].filter((deck) => (abouts && !about.has(deck)) || (keys.jiten && stale(known[deck])));
        const parts = chunks(open, 50);
        const answers = await decks(parts.map((part) => ({ deckIds: part.join(",") })));
        const good = parts.filter((_, i) => answers[i]).flat();
        if (good.length) await learn(answers.flatMap(list), good);
      }

      /** What is most like a title at Jiten. It changes so rarely that it is kept for a month. */
      async function alike(seeds) {
        const store = (await read("alike")) || {};
        const open = seeds.filter(({ deck }) => !store[deck] || today - store[deck].at > 30);
        const answers = await ask("jiten", open.map(({ deck, kind }) => `media-deck/get-similar-decks/${deck}?mediaType=${kind}&limit=60`));
        open.forEach(({ deck }, i) => {
          if (answers[i]) store[deck] = { at: today, decks: list(answers[i]).map((one) => one && one.deck && one.deck.deckId).filter(Number.isInteger) };
        });
        if (answers.some(Boolean)) await write("alike", Object.fromEntries(Object.entries(store).sort(([, a], [, b]) => b.at - a.at).slice(0, 60)));
        return seeds.map(({ deck }) => (store[deck] ? store[deck].decks : []));
      }

      // ---- The level ----

      /** Where somebody is: a difficulty from 0 to 5, and with Jiten how much of the words they want to know, in percent. */
      const level = once(async () => {
        const { level: chosen = "auto", harder = 0 } = own.rows || {};
        if (chosen !== "auto") {
          const only = levelOf(number(Number(chosen)));
          return { hard: only + 0.5, only, text: LEVELS[only] };
        }
        const step = clamp(number(harder), -1, 1);
        if (keys.jiten) {
          const words = await knownWords();
          if (words >= ENOUGH_WORDS) return { hard: clamp(usual(words) + step * 0.5, 0.3, 4.7), wide: 0.5, percent: [95, 90, 83][step + 1], text: `${LEVELS[levelOf(usual(words))]} ${usual(words).toFixed(1)}, from ${large(words)} words at Jiten` };
        }
        if (keys.nihongotracker) {
          const said = await askOne("nihongotracker", "media-recommendations/level?category=listening&types=anime&limit=1");
          if (said && said.hasHistory && said.comfortJiten > 0) return { hard: clamp(said.comfortJiten + step * 0.5, 0.3, 4.7), wide: 0.4, text: `${LEVELS[levelOf(said.comfortJiten)]} ${said.comfortJiten.toFixed(1)}, from NihongoTracker` };
        }
        return { hard: 1.5 + step * 0.5, wide: 0.5, text: `${LEVELS[1]}, until something is known about yours` };
      });
      /** The difficulty that suits somebody with so many words. */
      const usual = (words) => clamp(0.6 + 0.0185 * Math.sqrt(words), 0.6, 4);
      const knownWords = once(async () => {
        const said = keys.jiten ? await askOne("jiten", "user/vocabulary/known-ids/amount") : null;
        const before = await read("words");
        if (!said) return before && before.sign === whose() ? before.words : 0;
        const words = ["young", "mature", "mastered", "wordSetMastered"].reduce((sum, name) => sum + number(said[name]), 0);
        await write("words", { sign: whose(), words });
        return words;
      });
      /** How well the difficulty of something suits the level, from 0 to 1. */
      const suits = (title, at, wide = 0.5) => Math.exp(-(((title.hard - at.hard) / wide) ** 2));
      /**
       * For titles at a level: from 0 to 1, less for those with many more new words than the others. It says nothing about
       * the level itself. Somebody with 20,000 words knows 92 % of the easiest anime and of a drama in court.
       */
      async function readable(some, at) {
        const known = at.percent ? await knownNow() : {};
        const share = ({ title }) => (known[title.deck] ? known[title.deck][0] : 0);
        const all = some.map(share).filter(Boolean).sort((a, b) => a - b);
        const enough = Math.min(at.percent || 0, all[Math.floor(all.length * 0.85)] || 0); // who begins has nothing that they know well
        return some.map((one) => ({ ...one, score: one.score * (share(one) && share(one) < enough ? Math.exp(-(((enough - share(one)) / 8) ** 2)) : 1) }));
      }

      // ---- What somebody has seen ----

      /** The newest first: from Nuvio, NihongoTracker and Jiten. */
      const watched = once(async (seen) => {
        const all = list(seen).map(named);
        if (keys.nihongotracker) {
          const me = await account();
          const types = ["anime", "tv show", "movie"];
          const logs = me ? await ask("nihongotracker", types.map((type) => `users/${encodeURIComponent(me)}/gantt?type=${encodeURIComponent(type)}`)) : [];
          types.forEach((type, i) => {
            for (const m of list(logs[i])) {
              const site = ofTracker(m.mediaId);
              if (site) all.push({ film: type === "movie", name: text(m.title), at: Date.parse(m.lastLogDate) || 0, sites: [site] });
            }
          });
        }
        all.sort((a, b) => b.at - a.at);
        if (keys.jiten) {
          // It does not say when. What somebody likes most, or watches now, comes first.
          const mine = list(await askOne("jiten", "user/media-list")).filter((d) => Object.values(KINDS).includes(d.mediaType) && d.status !== PLANNED);
          mine.sort((a, b) => Boolean(b.isFavourite) - Boolean(a.isFavourite) || (a.status || 9) - (b.status || 9));
          for (const d of mine) all.push({ film: d.mediaType === KINDS.film, name: text(d.englishTitle || d.originalTitle), at: 0, sites: [["deck", d.deckId]], dropped: d.status === DROPPED });
        }
        return all;
      });
      /** NihongoTracker has the numbers of AniList for anime, and those of TMDB with a letter before them for everything else. */
      const ofTracker = (id) => {
        const [, letter, n] = /^([ms]?)(\d+)$/.exec(id) || [];
        return n && [letter ? "tmdb" : "anilist", Number(n)];
      };

      /** Everything that somebody has watched, to leave it out. */
      function gone(history, all) {
        const [ids, places, names] = [new Set(), new Set(), new Set()];
        for (const t of history) {
          const i = all.place(t);
          if (i >= 0) {
            const its = all.at(i);
            places.add(i);
            if (its.id) ids.add(`${its.id.startsWith("tt") || its.film}:${its.id}`);
          }
          for (const [site, n] of t.sites) if (site === "imdb") ids.add(`true:tt${String(n).padStart(7, "0")}`);
          // Addons have numbers of their own. Then it is the name, with the year if there is one.
          if (plain(t.name)) for (const year of t.year ? [-1, 0, 1].map((by) => t.year + by) : [""]) names.add(`${t.film}:${year}:${plain(t.name)}`);
        }
        return (title) => places.has(title.i) || ids.has(`${title.id.startsWith("tt") || title.film}:${title.id}`) || ["", title.year].some((year) => names.has(`${title.film}:${year}:${plain(title.name)}`));
      }

      // ---- Titles for a row ----

      const kinds = once(() => Object.entries(KINDS).filter(([name]) => list((own.rows && own.rows.kinds) || Object.keys(KINDS)).includes(name)).map(([, kind]) => kind));
      const worth = (title) => (0.2 + 0.8 * title.popular) * (0.6 + 0.4 * title.liked) * (0.75 + 0.5 * dice(title.deck));
      /** Something can be recommended if it can be opened, has a picture, and is the start of its story. */
      const fits = (title) => title.id && title.name && title.cover !== "-" && !title.later && kinds().includes(title.kind);

      /** Well-known titles with a difficulty between two, the best ones first. */
      function within(all, least, most, suit = () => 1) {
        const some = all.between(least, most, kinds()).map(all.at).filter(fits);
        return some.map((title) => ({ title, score: worth(title) * suit(title) })).filter((one) => one.score > 0.02).sort((a, b) => b.score - a.score);
      }

      /** Titles at a level. With an account at Jiten, those with too many new words come last. */
      const atLevel = once(async (all, at, weights) => {
        const [least, most] = at.only === undefined ? [at.hard - at.wide, at.hard + at.wide + 0.001] : edges(at.only);
        const some = within(all, least, most, (title) => suits(title, at));
        if (!at.percent) return mix(some, weights);
        const best = some.slice(0, ASKED);
        await look(best.map((one) => one.title.deck));
        return mix(await readable(best, at), weights);
      });
      /** Where a level begins and ends. The last one has everything that is harder, too. */
      const edges = (level) => [level, level === 4 ? 9 : level + 1];

      /** Similar to what was watched, the closest first. With a level, what suits it comes before the rest. */
      async function similar(all, seeds, at) {
        const scores = new Map();
        (await alike(seeds)).forEach((some, nth) => {
          some.forEach((deck, place) => {
            const i = all.deck(deck);
            if (i !== undefined) scores.set(i, (scores.get(i) || 0) + 0.85 ** nth * (1 - place / (some.length + 20)) * (0.9 + 0.2 * dice(deck)));
          });
        });
        let best = [...scores].map(([i, score]) => ({ title: all.at(i), score })).filter((one) => fits(one.title)).sort((a, b) => b.score - a.score).slice(0, 150);
        if (at) {
          // What is much too hard or too easy is left out. Who likes something takes it a little easier or harder, too.
          best = best.map(({ title, score }) => ({ title, score: score * suits(title, at, 0.8) })).filter((one) => one.score > 0.15);
          if (at.percent) await look(best.map((one) => one.title.deck));
          best = await readable(best, at);
        }
        const value = ({ title, score }) => score * (0.5 + title.liked) * (0.4 + 0.6 * title.popular);
        return best.sort((a, b) => value(b) - value(a)).map((one) => one.title);
      }

      /** One list from several kinds of media, each as often as its weight says. */
      function mix(scored, weights) {
        const piles = new Map(kinds().map((kind) => [kind, scored.filter((s) => s.title.kind === kind).sort((a, b) => b.score - a.score)]));
        const taken = new Map();
        const all = [];
        for (;;) {
          const next = [...piles].filter(([, pile]) => pile.length).sort(([a], [b]) => weights[b] / ((taken.get(b) || 0) + 1) - weights[a] / ((taken.get(a) || 0) + 1))[0];
          if (!next || all.length >= CHOICE) return all;
          taken.set(next[0], (taken.get(next[0]) || 0) + 1);
          all.push(next[1].shift().title);
        }
      }

      /** NihongoTracker's own advice. */
      async function fromTracker(all, which) {
        const types = { [KINDS.anime]: "anime", [KINDS.drama]: "tv show", [KINDS.film]: "movie" };
        const path = which === "level" ? `media-recommendations/level?category=listening&types=${encodeURIComponent(kinds().map((kind) => types[kind]).join(","))}&limit=30` : "media-recommendations/taste?type=anime&limit=30&hideListed=true";
        if (which !== "level" && !kinds().includes(KINDS.anime)) return [];
        const said = await askOne("nihongotracker", path);
        return list(said && said.items).filter((m) => !m.isAdult && !m.isAdultImage).flatMap((m) => {
          const site = ofTracker(m.contentId);
          const i = site ? all.place({ film: String(m.contentId).startsWith("m"), name: "", sites: [site] }) : -1;
          return i < 0 ? [] : [all.at(i)];
        });
      }

      /** What all rows have to know about somebody. */
      const taste = once(async (all, seen) => {
        const history = await watched(seen);
        const newest = history.slice(0, 40).filter((t) => !t.dropped).map((t) => all.place(t)).filter((i) => i >= 0).map(all.at).filter((t) => kinds().includes(t.kind));
        // Who only watches anime gets few dramas.
        const weights = { [KINDS.anime]: 2, [KINDS.drama]: 1, [KINDS.film]: 1 };
        for (const { kind } of newest) weights[kind] += 1;
        return { isGone: gone(history, all), newest, weights };
      });

      async function row(id, seen) {
        const all = await titles();
        if (!all) return [];
        const { isGone, newest, weights } = await taste(all, seen);
        const size = SIZE[id] || USUAL_SIZE;
        let found;
        if (BY_LEVEL.includes(id)) {
          found = mix(within(all, ...edges(BY_LEVEL.indexOf(id))), weights);
        } else if (own.rows.from === "nihongotracker" && keys.nihongotracker) {
          const [first, second] = [id !== "seen" ? await fromTracker(all, "level") : [], id !== "level" ? await fromTracker(all, "taste") : []];
          const twice = new Set(second.map((t) => t.i).filter((i) => first.some((t) => t.i === i)));
          found = [...first.filter((t) => twice.has(t.i)), ...alternate(first.filter((t) => !twice.has(t.i)), second.filter((t) => !twice.has(t.i)))];
        } else {
          const at = id === "seen" ? null : await level();
          found = id === "level" ? [] : (await similar(all, newest.slice(0, SEEDS), at)).filter((title) => !isGone(title));
          if (id === "level" || (id === "both" && found.length < size)) found = [...found, ...(await atLevel(all, at, weights))];
        }
        const met = new Set();
        const chosen = found.filter((title) => fits(title) && !isGone(title) && !met.has(title.i) && met.add(title.i)).slice(0, size);
        return withAbout(chosen.map(({ id: its, film, name, cover, year, deck, art }) => ({ id: its, type: film ? "movie" : "series", name, poster: cover, posterShape: "poster", ...(year && { releaseInfo: String(year) }), ...pictures(its, art), deck })));
      }
      /** The large picture of a title and its logo, where there are some: a TV shows them at once and need not ask an addon. */
      const pictures = (id, art) => Object.fromEntries(["background", "logo"].filter((_, bit) => art & (1 << bit)).map((what) => [what, `${places.pictures}/${what}/medium/${id}/img`]));
      /** The same titles with what they are about, as far as that is known. */
      async function withAbout(metas) {
        const about = await described();
        return metas.map(({ description: _, ...meta }) => ({ ...meta, ...(about.get(meta.deck) && { description: about.get(meta.deck) }) }));
      }
      const alternate = (a, b) => Array.from({ length: Math.max(a.length, b.length) }, (_, i) => [a[i], b[i]]).flat().filter(Boolean);

      // ---- Numbers ----

      /** The name of the account at NihongoTracker, and with `whole` everything it says about it. */
      async function account(whole) {
        const said = keys.nihongotracker ? await askOne("nihongotracker", "users/me") : null;
        return whole ? said : text(said && said.username);
      }

      async function general() {
        // Jiten only knows one of them, so without NihongoTracker there is nothing to choose.
        const show = keys.nihongotracker ? list(own.numbers && own.numbers.show) : ["words"];
        const parts = [];
        if (keys.nihongotracker && show.some((id) => id !== "words")) {
          const me = await account(true);
          if (me && me.username) {
            const [week, total] = await ask("nihongotracker", ["week", ...(show.includes("total") ? ["total"] : [])].map((range) => `users/${encodeURIComponent(me.username)}/stats?timeRange=${range}&type=all`));
            const of = (said) => number(said && said.totals && said.totals.totalTimeHours);
            const stats = me.stats || {};
            const days = number(week && week.streaks ? week.streaks.currentStreak : stats.currentStreak);
            parts.push(["level", number(stats.userLevel), (n) => [`Level ${n}`, `Level ${n}`]]);
            parts.push(["streak", days, (n) => [n === 1 ? "1 day in a row" : `${large(n)} days in a row`, n === 1 ? "1 day" : `${large(n)} days`]]);
            parts.push(["week", of(week), (n) => [`${hours(n)} h this week`, `${hours(n)} h`]]);
            parts.push(["total", of(total), (n) => [`${hours(n)} h in total`, `${hours(n)} h in total`]]);
          }
        }
        if (show.includes("words")) parts.push(["words", await knownWords(), (n) => [`${large(n)} words`, `${large(n)} words`]]);
        return parts.filter(([id, n]) => show.includes(id) && n >= 0.05).map(([id, n, say]) => ({ id, text: say(n)[0], short: say(n)[1] }));
      }

      /** What to say about a title, next to what IMDb says, and whether some of it is missing or old. */
      async function line(asked) {
        const all = await titles();
        if (!all) return { parts: [], link: "", old: true };
        const show = list(own.title && own.title.show);
        const title = named(asked);
        const i = all.place(title);
        const its = i < 0 ? null : all.at(i);
        const parts = [];
        let old = false;
        if (its) {
          parts.push(["difficulty", `${tenths(its.hard)} ${LEVELS[levelOf(its.hard)]}`]);
          if (keys.jiten && show.includes("known")) {
            await look([its.deck], false);
            const known = (await knownNow())[its.deck];
            old = stale(known);
            if (known && known[0]) parts.push(["known", `${known[0]} % known`]);
          }
          if (its.words) parts.push(["words", `${large(its.words)} words`]);
          // Of the well-known titles, a tenth is slower than 255 beats in a minute and a quarter faster than 340.
          if (its.speed) parts.push(["speed", its.speed < 260 ? "slow speech" : its.speed > 340 ? "fast speech" : "normal speech"]);
        }
        const shown = parts.filter(([id]) => show.includes(id));
        if (keys.nihongotracker && show.includes("time")) {
          const time = await hoursOf(title, all, i);
          old = old || time.old;
          if (time.hours >= 0.05) shown.push(["time", `${hours(time.hours)} h watched`]);
        }
        return { parts: shown.map(([id, said]) => ({ id, text: said })), link: its ? linkOf(its.deck) : "", old };
      }
      /** How long somebody has watched it. The time grows with each episode, so it is soon old. */
      async function hoursOf(title, all, i) {
        const ids = i >= 0 ? all.logged(i) : title.sites.filter(([site]) => site === "tmdb").map(([, n]) => [`${title.film ? "m" : "s"}${n}`, title.film ? "movie" : "tv show"]);
        if (!ids.length) return { hours: 0, old: false };
        const store = (await read("hours")) || {};
        const mine = sign(keys.nihongotracker);
        const said = await ask("nihongotracker", ids.map(([id, type]) => `logs/stats/media?mediaId=${id}&type=${encodeURIComponent(type)}`));
        const before = store[ids[0][0]] && store[ids[0][0]].sign === mine ? store[ids[0][0]] : null;
        if (!said.some(Boolean)) return { hours: before ? before.hours : 0, old: !before || now() - before.at > 10 * 60000 };
        const time = said.reduce((sum, one) => sum + number(one && one.total && one.total.hours), 0);
        store[ids[0][0]] = { sign: mine, at: now(), hours: time };
        await write("hours", Object.fromEntries(Object.entries(store).sort(([, a], [, b]) => b.at - a.at).slice(0, 200)));
        return { hours: time, old: false };
      }

      async function check(service, key) {
        const [answer] = await host.ask([service === "jiten" ? { url: `${places.jiten}/user/profile`, method: "GET", headers: { Accept: "application/json", "X-Api-Key": key }, body: "" } : { url: `${places.nihongotracker}/users/me`, method: "GET", headers: { Accept: "application/json", "X-API-Key": key }, body: "" }]);
        const { status = 0, text: said = "" } = answer || {};
        if (status === 401 || status === 403) return { problem: "key" };
        if (status !== 200) return { problem: `${NAMES[service]} ${status ? `answers with ${status}` : "cannot be reached"}` };
        try {
          const about = JSON.parse(said);
          return { name: text(about.displayName || about.username) || "?" };
        } catch (_) {
          return { problem: `${NAMES[service]} gives no useful answer` };
        }
      }

      return { trouble, places, row, withAbout, general, line, level, check, look, known: knownNow };
    }

    /**
     * What is kept under a name, or with `fresh` something new. What belongs to other settings counts until then. After
     * trouble with a service the good answer from before stays, and there is a pause.
     */
    async function kept(name, mark, age, { fresh, own }, make) {
      const before = await read(name);
      const same = before && before.sign === mark ? before : null;
      if (!fresh) {
        // The first time there is nothing. What the list alone says is there at once.
        if (!before) return { ...(await make(visit(own, true))), old: true, other: true };
        const rests = same && now() - (same.failed || 0) < PATIENCE;
        return { ...before.value, old: !same || (now() - same.at > age && !rests), other: !same };
      }
      const visited = visit(own);
      const value = await make(visited);
      if (visited.trouble.size) {
        const good = same && !same.half;
        await write(name, { sign: mark, at: good ? same.at : 0, failed: now(), value: good ? same.value : value, ...(!good && { half: true }) });
        return { ...(good ? same.value : value), old: false, trouble: [...visited.trouble] };
      }
      await write(name, { sign: mark, at: now(), value });
      return { ...value, old: false };
    }

    const accounts = (own) => [sign((own.keys && own.keys.jiten) || ""), sign((own.keys && own.keys.nihongotracker) || "")];
    const marks = {
      // The accounts come first, see `rowsNow`. The number at the end is for rows that are made in another way than before.
      row: (own, id) => JSON.stringify([...accounts(own), own.rows.kinds, BY_LEVEL.includes(id) ? "" : [own.rows.level, own.rows.harder, own.rows.from], 2]),
      numbers: (own) => JSON.stringify([own.numbers && own.numbers.show, ...accounts(own)]),
      level: (own) => JSON.stringify([own.rows && own.rows.level, own.rows && own.rows.harder, ...accounts(own)]),
    };

    /** With 20,000 words, the row for the level is much the same as "Hard Japanese". So what the rows above begin with comes last in the others. */
    function apart(metas, above) {
      const ahead = new Set(above.flatMap((some) => some.slice(0, AHEAD).map((m) => m.id)));
      return [...metas.filter((m) => !ahead.has(m.id)), ...metas.filter((m) => ahead.has(m.id))];
    }
    /** Rows for a difficulty have nothing in common, so only the others count for those below. */
    const counts = (id) => !BY_LEVEL.includes(id);

    /** What is there for each row, at once. */
    async function rowsNow({ own, seen }) {
      const ids = new Set(list(seen).flatMap((t) => [t.id, ...list(t.more)]));
      const quiet = visit(own, true);
      const rows = [];
      const above = [];
      for (const { id, name } of rowsOf(own)) {
        const mark = marks.row(own, id);
        const before = await read(`row.${id}`);
        const same = before && before.sign === mark ? before : null;
        // A row from before anybody knew what was watched is not the right one either.
        const blind = same && same.blind && list(seen).length > 0;
        // For other accounts nobody can say yet what suits them. Until then the row from before is better than nothing.
        const good = same || (before && before.metas && JSON.parse(before.sign).slice(0, 2).join() !== accounts(own).join());
        const metas = good ? before.metas : await quiet.row(id, seen);
        const rests = same && now() - (same.failed || 0) < PATIENCE;
        // What was watched since then goes at once.
        const its = apart(list(metas).filter((m) => !ids.has(m.id)), above);
        if (counts(id)) above.push(its);
        rows.push({ id, name, metas: its, old: !same || ((blind || now() - same.at > 12 * HOUR) && !rests), other: !same || Boolean(blind || same.half) });
      }
      return rows;
    }

    /** New ones for all rows that are old. */
    async function renew(request) {
      const { own, seen } = request;
      const due = (await rowsNow(request)).filter((row) => row.old);
      if (!due.length) return;
      const visited = visit(own);
      const store = async (id, metas, more) => {
        const above = [];
        for (const { id: one } of rowsOf(own)) {
          if (one === id) break;
          if (counts(one)) above.push(list(((await read(`row.${one}`)) || {}).metas));
        }
        await write(`row.${id}`, { sign: marks.row(own, id), at: now(), metas: apart(metas, above), ...(!list(seen).length && { blind: true }), ...more });
      };
      // Rows for a difficulty are ready first, because the list has everything for them.
      due.sort((a, b) => BY_LEVEL.includes(b.id) - BY_LEVEL.includes(a.id));
      const made = [];
      let guessed = false;
      for (const { id, other } of due) {
        if (other && !guessed && !BY_LEVEL.includes(id)) {
          // Jiten takes a moment to say how much somebody knows of which title. The number of their words is there before.
          guessed = true;
          await visited.level();
          const quick = visit(own, true);
          for (const one of due) if (one.other && !BY_LEVEL.includes(one.id)) await store(one.id, await quick.row(one.id, seen), { at: 0, half: true });
        }
        made.push([id, await visited.row(id, seen)]);
        // After trouble with a service the good row from before stays, and there is a pause.
        const before = visited.trouble.size && (await read(`row.${id}`));
        if (before && before.sign === marks.row(own, id) && !before.half) await write(`row.${id}`, { ...before, failed: now() });
        else await store(id, made[made.length - 1][1], visited.trouble.size && { at: 0, failed: now(), half: true });
      }
      if (visited.trouble.size) return;
      // What they are about is only seen on a closer look, so it comes last.
      await visited.look(made.flatMap(([, metas]) => metas.map((m) => m.deck)));
      // In the order in which they stand, as each one looks at those above it.
      made.sort(([a], [b]) => ORDER.indexOf(a) - ORDER.indexOf(b));
      for (const [id, metas] of made) await store(id, await visited.withAbout(metas));
    }

    const does = {
      async list({ own, fresh }) {
        const { places } = visit(own);
        if (fresh) await load(places);
        const { made = "", count = 0 } = (await read("listed")) || {};
        return { made, count, old: !fresh && (await outdated()) };
      },

      async rows(request) {
        if (request.fresh) await renew(request);
        const rows = await rowsNow(request);
        return { rows, old: rows.some((row) => row.old) };
      },

      async known({ own, decks, fresh }) {
        const visited = visit(own, !fresh);
        if (!own.keys || !own.keys.jiten) return { known: {}, old: false };
        if (fresh) await visited.look(list(decks).slice(0, 200), false);
        const [all, wanted] = [await visited.known(), new Set(list(decks))];
        const some = Object.entries(all).filter(([deck]) => !wanted.size || wanted.has(Number(deck)));
        return { known: Object.fromEntries(some.map(([deck, [percent]]) => [deck, percent])), old: !fresh && some.length < wanted.size };
      },

      async title({ own, title, fresh }) {
        if (!own.title || !own.title.on || !title) return { parts: [], link: "", old: false };
        const said = await visit(own, !fresh).line(title);
        return fresh ? { ...said, old: false } : said;
      },

      numbers(request) {
        if (!request.own.numbers || !request.own.numbers.on) return { parts: [], old: false };
        return kept("numbers", marks.numbers(request.own), 10 * 60000, request, async (visited) => ({ parts: await visited.general() }));
      },

      level: (request) => kept("level", marks.level(request.own), HOUR, request, async (visited) => ({ text: (await visited.level()).text })),

      account: ({ own, service, key }) => visit(own).check(service, key),
    };

    return {
      answer: async (request) => (does[request.do] ? does[request.do](request) : {}),
      open: async () => Boolean(await shelved()),
      about: (title) => {
        const i = shelf ? shelf.place(named(title)) : -1;
        if (i < 0) return null;
        const { deck, hard } = shelf.at(i);
        return { deck, number: tenths(hard), level: LEVELS[levelOf(hard)], link: linkOf(deck) };
      },
    };
  };
  globalThis.NuvigoAdvice.rows = rowsOf;
})();
