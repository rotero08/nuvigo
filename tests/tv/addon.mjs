// An addon with two rows and the pages of their titles, so that Nuvio has a home in the checks. The titles are made up.
// After /silence/popular that row does not answer any more, after /silence both, and after /speech they do again.
// After /late/3000 it takes three seconds to say all about a title, and /late/0 brings what is still on its way at once. After /christmas/on it begins with two rows more,
// which are gone after /christmas/off, as with the addon that most people have.
import { createServer } from "node:http";
import { DECKS } from "./jiten.mjs";

const CHRISTMAS = ["christmas", "winter"].map((id) => ({ type: "series", id, name: id[0].toUpperCase() + id.slice(1) }));

export async function addon(base) {
  const wide = (deck) => (deck.imdb ? { background: `${base}/pictures/background/medium/${deck.imdb}/img?from=addon`, logo: `${base}/pictures/logo/medium/${deck.imdb}/img?from=addon` } : {});
  const of = (deck) => ({ id: deck.imdb ?? `tmdb:${deck.tmdb}`, type: deck.film || deck.mediaType === 3 ? "movie" : "series", name: deck.name, poster: `${base}/cover/${deck.deckId}.png`, posterShape: "poster", releaseInfo: String(deck.year), description: `What happens in ${deck.name}. A quiet story about people who take their time.`, genres: ["Animation", "Drama"], imdbRating: (6 + (deck.i % 30) / 10).toFixed(1) , ...wide(deck) });
  const rows = { popular: DECKS.slice(20, 44), new: DECKS.slice(4, 20).reverse(), christmas: DECKS.slice(44, 52), winter: DECKS.slice(52, 60) };
  let silent = [];
  let late = 0;
  const under = new Map(); // answers on their way
  let christmas = false;
  let waiting = []; // what was asked in the meantime. A browser asks one address for only a few things at the same time
  const server = createServer((request, response) => {
    const [, what, type, id, more] = decodeURIComponent(request.url).split("/");
    const say = (value) => response.writeHead(value ? 200 : 404, { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*" }).end(JSON.stringify(value ?? {}));
    if (what === "manifest.json") return say({ id: "test.addon", version: "1.0.0", name: "Test", description: "For the checks", types: ["movie", "series"], idPrefixes: ["tt", "tmdb"], resources: ["catalog", "meta"], catalogs: [...(christmas ? CHRISTMAS : []), { type: "series", id: "popular", name: "Popular", extra: [{ name: "search" }] }, { type: "series", id: "new", name: "New" }] });
    if (what === "silence") return (silent = type ? [type] : ["popular", "new"]), say({});
    if (what === "late") {
      late = Number(type);
      if (!late) for (const [timer, answer] of under) clearTimeout(timer), answer();
      if (!late) under.clear();
      return say({});
    }
    if (what === "christmas") return (christmas = type === "on"), say({});
    if (what === "speech") {
      silent = [];
      for (const answer of waiting.splice(0)) answer();
      return say({});
    }
    if (what === "catalog" && more?.startsWith("search=")) return say({ metas: DECKS.filter((d) => d.mediaType === 1 && !d.sequel && !d.adult && d.name.toLowerCase().includes(more.slice(7, -5).toLowerCase())).map(of) });
    if (what === "catalog" && silent.includes(id.slice(0, -5))) return void waiting.push(() => say({ metas: (rows[id.slice(0, -5)] ?? []).map(of) }));
    if (what === "catalog") return say({ metas: (rows[id.slice(0, -5)] ?? []).map(of) });
    const deck = DECKS.find((d) => of(d).id === id?.slice(0, -5) && !d.sequel);
    if (what !== "meta" || !deck) return say(null);
    const videos = Array.from({ length: 6 }, (_, i) => ({ id: `${of(deck).id}:1:${i + 1}`, title: `Part ${i + 1}`, season: 1, episode: i + 1, released: `${deck.year}-04-0${i + 1}T00:00:00.000Z` }));
    const answer = () => say({ meta: { ...of(deck), type, runtime: "24 min", country: "Japan", ...(type === "series" && { videos }) } });
    if (!late) return answer();
    const timer = setTimeout(() => (under.delete(timer), answer()), late);
    under.set(timer, answer);
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { address: `http://127.0.0.1:${server.address().port}`, end: () => (server.closeAllConnections(), server.close()) };
}
