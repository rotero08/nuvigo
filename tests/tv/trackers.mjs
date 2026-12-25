// NihongoTracker, AniList and the two services that know which episode is which, for the checks. It keeps what it gets.
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

export const KEY = "test-key-0001";
export const TOKEN = "test-token-0001";

export async function trackers() {
  const own = { logs: new Map(), sent: [], list: {}, down: false, wrong: [] };
  const server = createServer(async (request, response) => {
    let text = "";
    for await (const piece of request) text += piece;
    const say = (status, value) => {
      response.writeHead(status, { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "*, Authorization" });
      response.end(JSON.stringify(value));
    };
    if (request.method === "OPTIONS") return say(200, {});
    const { pathname, searchParams } = new URL(request.url, "http://x");
    const good = request.headers["x-api-key"] === KEY;
    if (pathname === "/nihongotracker/users/me") return good ? say(200, { username: "tester" }) : say(401, { message: "no" });
    if (pathname === "/nihongotracker/logs") {
      const name = request.headers["idempotency-key"];
      own.sent.push(name);
      if (!good) return say(401, { message: "no" });
      if (own.down) return say(503, {});
      if (!own.logs.has(name)) own.logs.set(name, JSON.parse(text));
      return say(201, own.logs.get(name));
    }
    if (pathname === "/nihongotracker/media/movie/m129") return say(200, { contentId: "m129", title: { contentTitleNative: "映画", contentTitleEnglish: "Film" }, runtime: 125 });
    // A series of two seasons, and nothing else is anime.
    if (pathname === "/arm/imdb") return say(200, searchParams.get("id") === "tt0000001" ? [101, 102].map((n) => ({ anilist: n, media: "TV", "thetvdb-season": n - 100 })) : []);
    if (pathname === "/arm/themoviedb") return say(200, []);
    if (pathname === "/anizip/mappings") {
      const number = Number(searchParams.get("anilist_id"));
      return say(200, { episodes: Object.fromEntries(Array.from({ length: 12 }, (_, i) => [i + 1, { seasonNumber: number - 100, episodeNumber: i + 1 }])) });
    }
    if (pathname === "/anilist") {
      const { query, variables } = JSON.parse(text);
      if (/Viewer|mediaListEntry|mutation/.test(query) && request.headers.authorization !== `Bearer ${TOKEN}`) return say(400, { errors: [{ message: "Invalid token" }], data: null });
      if (query.includes("Viewer")) return say(200, { data: { Viewer: { name: "lister" } } });
      if (query.startsWith("mutation")) {
        const { mediaId, ...change } = variables;
        own.list[mediaId] = { repeat: 0, ...own.list[mediaId], ...change };
        return say(200, { data: { SaveMediaListEntry: change } });
      }
      const { id } = variables;
      return say(200, { data: { Media: { id, episodes: 12, duration: 24, format: "TV", status: "FINISHED", title: { native: `作品${id - 100}`, romaji: `Series ${id - 100}`, english: null }, coverImage: { large: "http://127.0.0.1/cover.jpg" }, relations: { edges: [] }, mediaListEntry: own.list[id] ?? null } } });
    }
    own.wrong.push(pathname);
    say(404, {});
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const base = `http://127.0.0.1:${server.address().port}`;
  own.places = Object.fromEntries(["nihongotracker", "anilist", "arm", "anizip"].map((name) => [name, `${base}/${name}`]));
  own.end = () => (server.closeAllConnections(), server.close());
  return own;
}

const HOME = "https://delfostdev.github.io/nuvigo/anilist/";
const PAGE = readFileSync(new URL("../../docs/anilist/index.html", import.meta.url), "utf8");
/** The internet for a phone that connects AniList: Nuvigo's own page there, and an AniList where somebody allows it. */
export const anilistWeb = (seen, answer = `access_token=${TOKEN}&token_type=Bearer&expires_in=31536000`) => (address) => {
  seen.push(address);
  if (address.split("#")[0] === HOME) return PAGE;
  if (address === "https://anilist.co/api/v2/oauth/authorize?client_id=61495&response_type=token") return { to: `${HOME}#${answer}` };
  return null;
};
