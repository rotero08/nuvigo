// What advice.js recommends and counts, with stand-ins for the services. It needs neither a TV nor the internet.
//
//     node tests/tv/advice.mjs
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { DECKS, JITEN_KEY } from "./jiten.mjs";
import { KEY, trackers } from "./trackers.mjs";

const services = await trackers();
let failed = 0;
let count = 0;
const ok = (what, right, seen) => {
  count += 1;
  if (right) return;
  failed += 1;
  console.log(`WRONG ${what}${seen === undefined ? "" : `, but ${JSON.stringify(seen).slice(0, 700)}`}`);
};

// Nothing of a browser or of Node is there for it, as in the versions that run it by themselves.
const world = vm.createContext({});
vm.runInContext(readFileSync(new URL("../../tv/app/advice.js", import.meta.url), "utf8"), world);
let clock = Date.parse("2026-12-26T12:00:00Z");
function start() {
  const store = new Map();
  const host = {
    ask: (questions) => Promise.all(questions.map(({ url, method, headers, body }) => fetch(url, { method, headers, body: body || undefined }).then(async (r) => ({ status: r.status, text: await r.text() }), () => ({ status: 0, text: "" })))),
    kept: (name) => store.get(name) ?? null,
    keep: (name, text) => void store.set(name, text),
    now: () => clock,
  };
  const { answer } = world.NuvigoAdvice(host);
  return { store, answer: async (request) => JSON.parse(JSON.stringify(await answer(JSON.parse(JSON.stringify(request))))) };
}
const own = (more = {}) => ({
  places: services.places,
  keys: { jiten: "", nihongotracker: "", ...more.keys },
  rows: { on: true, by: "both", level: "auto", harder: 0, from: "jiten", kinds: ["anime", "drama", "film"], ...more.rows },
  numbers: { on: true, show: ["level", "streak", "week", "total", "words"], ...more.numbers },
  title: { on: true, show: ["difficulty", "known", "words", "speed", "time"], ...more.title },
});
const deckOf = (meta) => DECKS.find((d) => d.name === meta.name);
const hard = (metas) => metas.map((m) => deckOf(m).hard);
const row = async (id, more = {}, seen = [], from = start()) => (await from.answer({ do: "row", id, own: own(more), seen, fresh: true })).metas;
const BOTH = { keys: { jiten: JITEN_KEY, nihongotracker: KEY } };

// ---- Which rows there are ----

const rows = async (more) => (await start().answer({ do: "rows", own: own({ rows: more }) })).rows.map((r) => r.id).join();
ok("nothing without the setting", (await rows({ on: false })) === "");
ok("one row for both", (await rows({ by: "both" })) === "both");
ok("or two", (await rows({ by: "each" })) === "level,seen");
ok("or one of them", (await rows({ by: "level" })) === "level" && (await rows({ by: "seen" })) === "seen");

// ---- By the level ----

let metas = await row("level");
ok("without a level it is what is easy", metas.length > 8 && hard(metas).every((n) => n >= 1 && n <= 2), hard(metas));
ok("every title can be opened", metas.every((m) => /^tt\d+$|^tmdb:\d+$/.test(m.id) && ["movie", "series"].includes(m.type)), metas.map((m) => m.id));
ok("with a name, a year and a cover", metas.every((m) => m.name && /^\d{4}$/.test(m.releaseInfo) && m.poster.startsWith("http") && m.description), metas[0]);
ok("a film that is an anime is a film", metas.filter((m) => deckOf(m).film).every((m) => m.type === "movie") && metas.some((m) => m.type === "movie"));
ok("no later seasons, and nothing for adults", metas.every((m) => !deckOf(m).sequel && !deckOf(m).adult), metas.map((m) => m.name));
ok("nothing is there twice", new Set(metas.map((m) => m.id + m.type)).size === metas.length);
const kinds = new Set(metas.map((m) => deckOf(m).mediaType));
ok("all kinds are there", kinds.size === 3, [...kinds]);
metas = await row("level", { rows: { kinds: ["drama"] } });
ok("or only some", metas.length > 1 && metas.every((m) => deckOf(m).mediaType === 2), metas.map((m) => m.name));
metas = await row("level", { rows: { level: 3 } });
ok("a level by hand", metas.length > 4 && hard(metas).every((n) => n >= 3 && n <= 4), hard(metas));
metas = await row("level", { rows: { level: "3" } });
ok("also as a text", hard(metas).every((n) => n >= 3 && n <= 4) && metas.length > 4, hard(metas));
metas = await row("level", { keys: { nihongotracker: KEY } });
ok("the level that NihongoTracker knows", metas.length > 4 && hard(metas).every((n) => n >= 1.9 && n <= 2.7), hard(metas));
metas = await row("level", { keys: { nihongotracker: KEY }, rows: { harder: 1 } });
ok("a little harder", metas.length > 4 && hard(metas).every((n) => n >= 2.4 && n <= 3.2), hard(metas));
metas = await row("level", { keys: { nihongotracker: KEY }, rows: { harder: -1 } });
ok("a little easier", metas.length > 4 && hard(metas).every((n) => n >= 1.4 && n <= 2.2), hard(metas));
const share = (all) => all.map((m) => deckOf(m).known);
metas = await row("level", BOTH);
ok("with Jiten it goes by the words", metas.length > 8 && share(metas).every((n) => n >= 60 && n <= 96), share(metas));
const harder = share(await row("level", { ...BOTH, rows: { harder: 1 } })).slice(0, 6);
const easier = share(await row("level", { ...BOTH, rows: { harder: -1 } })).slice(0, 6);
ok("harder and easier as well", Math.max(...harder) < 95 && harder.reduce((a, b) => a + b) < easier.reduce((a, b) => a + b), [harder, easier]);

// ---- By what was watched ----

const SEEN = [{ id: "tt0001005", name: "Rooftop Radio", at: clock - 1000 }, { id: "tt9999999", name: "Something from elsewhere", at: clock - 2000 }, { id: "tmdb:7003", film: true, name: "The Fisherman's Radio", at: clock - 3000 }];
ok("nothing is like nothing", (await row("seen")).length === 0);
metas = await row("seen", {}, SEEN);
ok("what is like it", metas.length > 20 && ["A Kettle in the Snow", "Blue Hour Bakery", "Summer Static", "Letters to Mars", "Eleven Crows", "The Fox Downstairs"].filter((name) => metas.slice(0, 12).some((m) => m.name === name)).length >= 4, metas.slice(0, 12).map((m) => m.name));
ok("of the same kinds", new Set(metas.map((m) => deckOf(m).mediaType)).size === 2 && metas.some((m) => deckOf(m).mediaType === 3));
ok("without what was watched", !metas.some((m) => ["Rooftop Radio", "The Fisherman's Radio"].includes(m.name)));
metas = await row("seen", { rows: { kinds: ["film"] } }, SEEN);
ok("only films, if somebody wants that", metas.length > 3 && metas.every((m) => m.type === "movie" && deckOf(m).mediaType === 3), metas.map((m) => m.name));
metas = await row("seen", { keys: { nihongotracker: KEY } });
ok("NihongoTracker knows what was watched", metas.length > 20 && metas.some((m) => deckOf(m).mediaType === 2) && !metas.some((m) => ["Eleven Crows", "Test series", "Midnight Canteen"].includes(m.name)), metas.map((m) => m.name));
metas = await row("seen", { keys: { jiten: JITEN_KEY } });
ok("and Jiten does", metas.length > 10 && !metas.some((m) => ["Ink and Thunder", "The Cedar Room", "Judge Aoki"].includes(m.name)) && metas.some((m) => m.name === "Small Gods of Suburbia"), metas.map((m) => m.name));
metas = await row("seen", {}, [{ id: "kitsu:1005:3", name: "x", at: clock }]);
ok("other sites have their own numbers", metas.length > 20 && !metas.some((m) => m.name === "Rooftop Radio"), metas.length);
{
  const before = await row("level");
  const all = before.map(deckOf).filter((d) => d.anilist);
  const newer = Array.from({ length: 60 }, (_, i) => ({ id: `tt9${1000000 + i}`, name: "", at: clock - i }));
  const old = [{ id: all[0].imdb, at: 3 }, { id: `kitsu:${all[1].anilist}`, at: 2 }, { id: `mal:${50000 + all[2].anilist}:1`, at: 1 }];
  metas = await row("level", {}, [...newer, ...old]);
  ok("nor what was watched long ago, whatever its number is", metas.length === before.length - 3 && !metas.some((m) => all.slice(0, 3).some((d) => d.name === m.name)), [before.length, metas.map((m) => m.name)]);
  const drama = before.map(deckOf).find((d) => d.mediaType === 2);
  const same = async (more) => (await row("level", {}, [...newer, { id: "own:1", name: drama.name.toUpperCase(), at: 1, ...more }])).some((m) => m.name === drama.name);
  ok("also by its name", !(await same({})) && !(await same({ year: drama.year + 1 })) && (await same({ year: drama.year - 9 })) && (await same({ film: true })), drama);
}
metas = await row("seen", {}, [{ id: "tt7777777", name: "Office flowers", year: DECKS.find((d) => d.name === "Office Flowers").year, at: clock }]);
ok("a drama is found by its name", metas.length > 5 && metas.every((m) => deckOf(m).mediaType === 2), metas.length);

// ---- Both ----

metas = await row("both", { keys: { nihongotracker: KEY } }, SEEN);
const first = hard(metas.slice(0, 12));
ok("what is like it and suits the level comes first", first.every((n) => n > 1 && n < 3.7), first);
ok("and the row is long", metas.length > 25, metas.length);
metas = await row("both");
ok("who begins gets what is easy", hard(metas).every((n) => n >= 1 && n <= 2) && metas.length > 8, hard(metas));

// ---- NihongoTracker's own advice ----

const THEIRS = { keys: { nihongotracker: KEY }, rows: { from: "nihongotracker" } };
metas = await row("level", THEIRS);
ok("its titles for the level", metas.map((m) => m.name).sort().join() === "A Map of Nowhere,One Last Encore,Slow Train North,The Accountant,The Clockmaker's Cat,Umbrella Street".split(",").filter((n) => n !== "A Map of Nowhere").concat("Salt and Cedar").sort().join(), metas.map((m) => m.name));
ok("films and series by their number", metas.some((m) => m.id === "tmdb:7002" && m.type === "movie") && metas.some((m) => m.id === "tmdb:7001" && m.type === "series"), metas.map((m) => [m.id, m.type]));
metas = await row("both", THEIRS);
ok("what is on both lists comes first", metas[0].name === "The Clockmaker's Cat" && metas.length === 8, metas.map((m) => m.name));
ok("without its key it is Jiten", (await row("level", { rows: { from: "nihongotracker" } })).length > 8);

// ---- Numbers ----

const numbers = async (more) => (await start().answer({ do: "numbers", own: own(more), fresh: true })).parts;
const said = (parts) => parts.map((p) => p.text).join(" · ");
ok("the numbers", said(await numbers(BOTH)) === "Level 45 · 21 days in a row · 5.4 h this week · 812 h in total · 6,120 words", await numbers(BOTH));
ok("only what somebody wants", said(await numbers({ ...BOTH, numbers: { show: ["week", "level"] } })) === "Level 45 · 5.4 h this week");
ok("none without accounts", (await numbers({})).length === 0);
ok("nor without the setting", (await numbers({ ...BOTH, numbers: { on: false } })).length === 0);
ok("with Jiten alone it is the words, also when nobody has chosen them", said(await numbers({ keys: { jiten: BOTH.keys.jiten }, numbers: { show: ["level", "streak", "week"] } })) === "6,120 words");

const line = async (title, more) => said((await start().answer({ do: "title", own: own(more), title, fresh: true })).parts);
const SERIES = { id: "tt0000001", name: "Test series" };
ok("a title", (await line(SERIES, BOTH)) === "Jiten 1.8 Easy · 83 % known · 1,500 words · slow speech · 5.2 h watched", await line(SERIES, BOTH));
ok("without a key only what is true for everybody", (await line(SERIES, {})) === "Jiten 1.8 Easy · 1,500 words · slow speech", await line(SERIES, {}));
ok("only what somebody wants of it", (await line(SERIES, { ...BOTH, title: { show: ["known"] } })) === "Jiten 83 % known", await line(SERIES, { ...BOTH, title: { show: ["known"] } }));
ok("nothing about other titles", (await line({ id: "tt9999999", name: "Something from elsewhere" }, BOTH)) === "");
ok("a film", /^Jiten [\d.]+ \w+ · /.test(await line({ id: "tt0003002", film: true, name: "One Last Encore" }, {})));
ok("the page at Jiten", (await start().answer({ do: "title", own: own(), title: SERIES, fresh: true })).link === "https://jiten.moe/decks/media/501/detail");

ok("the level in words", (await start().answer({ do: "level", own: own({ keys: { nihongotracker: KEY } }), fresh: true })).text === "Average 2.3, from NihongoTracker");
ok("or in known words", (await start().answer({ do: "level", own: own(BOTH), fresh: true })).text === "6,120 words, from Jiten");
const account = (service, key) => start().answer({ do: "account", own: own(), service, key });
ok("whose key it is", (await account("nihongotracker", KEY)).name === "tester" && (await account("jiten", JITEN_KEY)).name === "?");
ok("a wrong key", (await account("jiten", "x")).problem === "key" && (await account("nihongotracker", "x")).problem === "key");

// ---- What is kept ----

const app = start();
const ask = (more, fresh, seen = SEEN) => app.answer({ do: "row", id: "both", own: own(more), seen, fresh });
let answer = await ask(BOTH);
ok("nothing is there at first, and it says so", !answer.metas.length && answer.old, answer);
services.asked.length = 0;
const before = (await ask(BOTH, true)).metas;
ok("it needs few questions", services.asked.length < 45, services.asked.length);
services.asked.length = 0;
answer = await ask(BOTH);
ok("then it is there at once", answer.metas.length === before.length && !answer.old && !services.asked.length, [answer.metas.length, services.asked.length]);
answer = await ask(BOTH, false, [...SEEN, { id: before[0].id, at: clock }]);
ok("what was watched since then is gone", answer.metas.length === before.length - 1 && answer.metas[0].id === before[1].id);
answer = await ask({ ...BOTH, title: { posters: true } });
ok("the numbers can be with the posters", answer.metas.every((m) => /^· \d+ % known$/.test(m.status)), answer.metas[0]);
ok("the year stays alone, because Nuvio saves it", answer.metas.every((m) => !m.releaseInfo || /^\d{4}$/.test(m.releaseInfo)), answer.metas[0]);
ok("with other settings it is another row", !(await ask({ ...BOTH, rows: { harder: 1 } })).metas.length);
ok("no key is in what is kept", ![...app.store.values()].some((text) => text.includes(KEY) || text.includes(JITEN_KEY)));
ok("which is not much", [...app.store.values()].join("").length < 60000, [...app.store.values()].join("").length);
clock += 13 * 3600000;
answer = await ask(BOTH);
ok("the next day it is there, and old", answer.metas.length === before.length && answer.old);
services.jitenDown = true;
answer = await ask(BOTH, true);
ok("trouble does not take it away", answer.metas.length === before.length && answer.trouble?.join() === "jiten", answer.trouble);
answer = await ask(BOTH);
ok("and it rests for a while", answer.metas.length === before.length && !answer.old);
clock += 6 * 60000;
ok("before it asks again", (await ask(BOTH)).old);
services.jitenDown = false;
answer = await ask(BOTH, true);
ok("another day, another order", answer.metas.map((m) => m.id).join() !== before.map((m) => m.id).join() && answer.metas.length > 25);
{
  const other = start();
  const both = (fresh, seen) => other.answer({ do: "row", id: "both", own: own(BOTH), seen, fresh });
  await both(true, []);
  ok("a row is kept, also when nobody has watched anything", (await both(false, [])).old === false);
  ok("it is old as soon as somebody has", (await both(false, SEEN)).old && (await both(false, SEEN)).metas.length > 5);
  await both(true, SEEN);
  ok("and the next one is kept again", !(await both(false, SEEN)).old && !("blind" in (await both(false, SEEN))));
}
metas = await row("level", { keys: { jiten: "wrong", nihongotracker: KEY } });
ok("a wrong key does not stop Jiten", metas.length > 4 && hard(metas).every((n) => n >= 1.9 && n <= 2.7), hard(metas));
ok("every address was right", !services.wrong.length, services.wrong);

services.end();
console.log(failed ? `${failed} of ${count} checks failed.` : `Everything passed, ${count} checks.`);
process.exitCode = failed ? 1 : 0;
