// NihongoTracker, AniList, Jiten and the two services that know which episode is which, for the checks. It keeps what
// it gets. `node tests/tv/trackers.mjs` serves them by themselves and prints their address and the one of an addon, for
// checks in Python. While it is `still`, no large picture and no logo comes, and nobody hears why.
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";
import { addon } from "./addon.mjs";
import { ACCOUNT, advised, cover, jiten, picture, same, sameByImdb, titles } from "./jiten.mjs";

export const KEY = "test-key-0001";
export const TOKEN = "test-token-0001";

export async function trackers() {
  const own = { logs: new Map(), sent: [], list: {}, down: false, slow: 0, still: false, wrong: [], asked: [] };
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
    if (pathname === "/asked") return say(200, own.asked);
    if (searchParams.get("from") !== "addon") own.asked.push(request.url); // the pictures of the addon are here, too
    if (pathname.startsWith("/cover/")) return response.writeHead(200, { "Content-Type": "image/png" }).end(cover(pathname.slice(7, -4)));
    const wide = pathname.startsWith("/pictures/") && picture(pathname.slice(9));
    if (wide && own.still) return;
    if (wide) return response.writeHead(200, { "Content-Type": "image/png", "Access-Control-Allow-Origin": "*" }).end(wide);
    if (pathname === "/titles") return own.listDown ? say(503, {}) : say(200, titles(base));
    if (pathname.startsWith("/jiten/")) {
      if (own.slow) await new Promise((done) => setTimeout(done, own.slow));
      const answer = own.jitenDown ? [503, {}] : jiten(pathname.slice(6), searchParams, request.headers["x-api-key"], base);
      return answer ? say(...answer) : (own.wrong.push(request.url), say(404, {}));
    }
    if (pathname === "/nihongotracker/users/me") return good ? say(200, ACCOUNT) : say(401, { message: "no" });
    const advice = pathname.startsWith("/nihongotracker/") && advised(pathname.slice(15), searchParams);
    if (advice) return good ? say(200, advice) : say(401, { message: "no" });
    if (pathname === "/nihongotracker/logs") {
      const name = request.headers["idempotency-key"];
      own.sent.push(name);
      if (!good) return say(401, { message: "no" });
      if (own.down) return say(503, {});
      if (!own.logs.has(name)) own.logs.set(name, JSON.parse(text));
      return say(201, own.logs.get(name));
    }
    if (pathname === "/nihongotracker/media/movie/m129") return say(200, { contentId: "m129", title: { contentTitleNative: "映画", contentTitleEnglish: "Film" }, runtime: 125 });
    // A series of two seasons, and what Jiten has.
    if (pathname === "/arm/imdb") return say(200, sameByImdb(searchParams.get("id")));
    if (pathname === "/arm/ids") return request.method === "POST" ? say(200, JSON.parse(text).map(({ anilist }) => same(anilist))) : say(200, same(searchParams.get("id")) ?? {});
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
  own.places = Object.fromEntries(["nihongotracker", "anilist", "arm", "anizip", "jiten", "titles", "pictures"].map((name) => [name, `${base}/${name}`]));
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

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const base = (await trackers()).places.jiten.slice(0, -6);
  console.log(JSON.stringify({ trackers: base, addon: (await addon(base)).address }));
}
