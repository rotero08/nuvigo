// An addon with two rows and the pages of their titles, so that Nuvio has a home in the checks. The titles are made up.
import { createServer } from "node:http";
import { DECKS } from "./jiten.mjs";

export async function addon(base) {
  const of = (deck) => ({ id: deck.imdb ?? `tmdb:${deck.tmdb}`, type: deck.film || deck.mediaType === 3 ? "movie" : "series", name: deck.name, poster: `${base}/cover/${deck.deckId}.png`, posterShape: "poster", releaseInfo: String(deck.year), description: `What happens in ${deck.name}. A quiet story about people who take their time.`, genres: ["Animation", "Drama"] });
  const rows = { popular: DECKS.slice(20, 44), new: DECKS.slice(4, 20).reverse() };
  const server = createServer((request, response) => {
    const [, what, type, id] = decodeURIComponent(request.url).split("/");
    const say = (value) => response.writeHead(value ? 200 : 404, { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*" }).end(JSON.stringify(value ?? {}));
    if (what === "manifest.json") return say({ id: "test.addon", version: "1.0.0", name: "Test", description: "For the checks", types: ["movie", "series"], idPrefixes: ["tt", "tmdb"], resources: ["catalog", "meta"], catalogs: [{ type: "series", id: "popular", name: "Popular" }, { type: "series", id: "new", name: "New" }] });
    if (what === "catalog") return say({ metas: (rows[id.slice(0, -5)] ?? []).map(of) });
    const deck = DECKS.find((d) => of(d).id === id?.slice(0, -5) && !d.sequel);
    if (what !== "meta" || !deck) return say(null);
    const videos = Array.from({ length: 6 }, (_, i) => ({ id: `${of(deck).id}:1:${i + 1}`, title: `Part ${i + 1}`, season: 1, episode: i + 1, released: `${deck.year}-04-0${i + 1}T00:00:00.000Z` }));
    return say({ meta: { ...of(deck), type, runtime: "24 min", country: "Japan", ...(type === "series" && { videos }) } });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { address: `http://127.0.0.1:${server.address().port}`, end: () => (server.closeAllConnections(), server.close()) };
}
