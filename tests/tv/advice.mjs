// What advice.js recommends and counts, with stand-ins for the services. It needs neither a TV nor the internet.
//
//     node tests/tv/advice.mjs
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { DECKS, JITEN_KEY, titles } from "./jiten.mjs";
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
function start(empty = false) {
  const store = new Map(empty ? [] : [["list", JSON.stringify(titles(services.places.titles.slice(0, -7)))], ["listed", JSON.stringify({ at: clock, made: "2026-12-25", count: 47 })]]);
  const host = {
    ask: (questions) => Promise.all(questions.map(({ url, method, headers, body }) => fetch(url, { method, headers, body: body || undefined }).then(async (r) => ({ status: r.status, text: await r.text() }), () => ({ status: 0, text: "" })))),
    kept: (name) => store.get(name) ?? null,
    keep: (name, text) => void store.set(name, text),
    now: () => clock,
  };
  const { answer, open, about } = world.NuvigoAdvice(host);
  return { store, open, about, answer: async (request) => JSON.parse(JSON.stringify(await answer(JSON.parse(JSON.stringify(request))))) };
}
const own = (more = {}) => ({
  places: services.places,
  keys: { jiten: "", nihongotracker: "", ...more.keys },
  rows: { on: true, show: ["both", "level"], level: "auto", harder: 0, from: "jiten", kinds: ["anime", "drama", "film"], ...more.rows },
  numbers: { on: true, show: ["level", "streak", "week", "total", "words"], ...more.numbers },
  title: { on: true, show: ["difficulty", "known", "words", "speed", "time"], ...more.title },
});
const deckOf = (meta) => DECKS.find((d) => d.name === meta.name);
const hard = (metas) => metas.map((m) => deckOf(m).hard);
/** One row, and what is said about it. */
const only = async (from, id, more = {}, seen = [], fresh = false) => (await from.answer({ do: "rows", own: own({ ...more, rows: { ...more.rows, show: [id] } }), seen, fresh })).rows[0];
const row = async (id, more = {}, seen = [], from = start()) => (await only(from, id, more, seen, true)).metas;
const BOTH = { keys: { jiten: JITEN_KEY, nihongotracker: KEY } };

// ---- Which rows there are ----

const rows = async (more) => (await start().answer({ do: "rows", own: own({ rows: more }) })).rows.map((r) => r.id).join();
ok("nothing without the setting", (await rows({ on: false })) === "");
ok("the usual ones", (await rows({})) === "both,level");
ok("one for each difficulty, in their order", (await rows({ show: ["expert", "beginner", "easy", "average", "hard", "seen"] })) === "seen,beginner,easy,average,hard,expert");
ok("none that nobody knows", (await rows({ show: ["x", "level"] })) === "level" && (await rows({ show: [] })) === "");

// ---- What is there at once, for every title on a page ----
{
  const page = start();
  const [anime, drama] = [1003, 2004].map((n) => DECKS.find((d) => d.deckId === n));
  const deck = (title) => page.about(title)?.deck ?? 0;
  ok("nothing before the list is open", page.about({ id: anime.imdb }) === null);
  services.asked.length = 0;
  ok("it opens without a question to anybody", (await page.open()) && !services.asked.length, services.asked);
  const its = page.about({ id: anime.imdb });
  ok("a title has a number, a word for it and a page", its?.deck === 1003 && Math.abs(its.number - anime.hard) < 0.06 && its.level === ["Beginner", "Easy", "Average", "Hard", "Expert"][Math.floor(anime.hard)] && its.link.endsWith("/1003/detail"), its);
  ok("it is found by what another site calls it", deck({ id: `kitsu:${anime.anilist}:4` }) === 1003 && deck({ id: "own:x", more: [`mal:${50000 + anime.anilist}`] }) === 1003);
  ok("a film is no series with the same number", deck({ id: "tmdb:7003", film: true }) === 3003 && deck({ id: "tmdb:7003" }) === 2003, [deck({ id: "tmdb:7003", film: true }), deck({ id: "tmdb:7003" })]);
  ok("all seasons are one title, and like the first one", deck({ id: "tt0000001" }) === 501);
  ok("a name is enough for one without a number", deck({ id: "tt5000001", name: drama.name.toUpperCase(), year: drama.year + 1 }) === 2004);
  ok("but not in another year, or for a film", !deck({ id: "tt5000001", name: drama.name, year: drama.year + 5 }) && !deck({ id: "tt5000001", name: drama.name, year: drama.year, film: true }));
  ok("others say nothing", page.about({ id: "tt5000001", name: "Nothing like it", year: 2001 }) === null && page.about({ id: "tt0001900", name: "For adults" }) === null && page.about({}) === null);
  const none = start(true);
  ok("without a list there is nothing", !(await none.open()) && none.about({ id: anime.imdb }) === null);
}

// ---- By difficulty ----

for (const [i, id] of ["beginner", "easy", "average", "hard", "expert"].entries()) {
  const its = await row(id, { rows: { show: [id], level: 4, harder: 1 } });
  ok(`the row for ${id}`, its.length > 2 && hard(its).every((n) => Math.min(4, Math.floor(n)) === i), hard(its));
}
ok("a row says what it has", (await only(start(), "easy")).name === "Easy Japanese");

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
const share = (all) => all.map((m) => Math.floor(deckOf(m).known));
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
  const all = before.map(deckOf).filter((d) => d.anilist && d.imdb);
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
ok("films and series by their number", metas.some((m) => m.id === "tt0003002" && m.type === "movie") && metas.some((m) => m.id === "tmdb:7001" && m.type === "series"), metas.map((m) => [m.id, m.type]));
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
ok("a title", (await line(SERIES, BOTH)) === "1.8 Easy · 83 % known · 1,500 words · slow speech · 5.2 h watched", await line(SERIES, BOTH));
ok("without a key only what is true for everybody", (await line(SERIES, {})) === "1.8 Easy · 1,500 words · slow speech", await line(SERIES, {}));
ok("only what somebody wants of it", (await line(SERIES, { ...BOTH, title: { show: ["known"] } })) === "83 % known", await line(SERIES, { ...BOTH, title: { show: ["known"] } }));
ok("nothing about other titles", (await line({ id: "tt9999999", name: "Something from elsewhere" }, BOTH)) === "");
ok("a film", /^[\d.]+ \w+ · /.test(await line({ id: "tt0003002", film: true, name: "One Last Encore" }, {})));
ok("a season by its own number", /^1\.9 Easy/.test(await line({ id: "kitsu:102:4" }, {})), await line({ id: "kitsu:102:4" }, {}));
ok("films and series have the same numbers at TMDB", (await line({ id: "tmdb:7002", film: true }, {})) !== (await line({ id: "tmdb:7002" }, {})) && /^[\d.]+ \w+ · /.test(await line({ id: "tmdb:7002" }, {})));
{
  const app = start();
  const about = (fresh) => app.answer({ do: "title", own: own(BOTH), title: SERIES, fresh });
  services.asked.length = 0;
  let now = await about(false);
  ok("the difficulty is there at once", now.old && now.parts[0].text === "1.8 Easy" && !services.asked.length, now);
  await about(true);
  ok("with few questions", services.asked.length <= 4, services.asked);
  now = await about(false);
  ok("and then all of it", !now.old && now.parts.length === 5, now);
}
ok("the page at Jiten", (await start().answer({ do: "title", own: own(), title: SERIES, fresh: true })).link === "https://jiten.moe/decks/media/501/detail");

ok("the level in words", (await start().answer({ do: "level", own: own({ keys: { nihongotracker: KEY } }), fresh: true })).text === "Average 2.3, from NihongoTracker");
ok("or in known words", (await start().answer({ do: "level", own: own(BOTH), fresh: true })).text === "6,120 words, from Jiten");
const account = (service, key) => start().answer({ do: "account", own: own(), service, key });
ok("whose key it is", (await account("nihongotracker", KEY)).name === "tester" && (await account("jiten", JITEN_KEY)).name === "?");
ok("a wrong key", (await account("jiten", "x")).problem === "key" && (await account("nihongotracker", "x")).problem === "key");

// ---- The list of all titles ----

{
  const app = start(true);
  const all = own();
  ok("without the list there is nothing yet", !(await only(app, "easy")).metas.length && (await only(app, "easy")).other && (await app.answer({ do: "list", own: all })).old);
  services.listDown = true;
  ok("nor when it cannot be loaded", !(await app.answer({ do: "list", own: all, fresh: true })).count && !(await app.answer({ do: "list", own: all })).old);
  services.listDown = false;
  clock += 61000;
  ok("it is asked for again", (await app.answer({ do: "list", own: all })).old);
  ok("then it is there", (await app.answer({ do: "list", own: all, fresh: true })).count > 40 && !(await app.answer({ do: "list", own: all })).old);
  services.asked.length = 0;
  ok("and every row at once", (await only(app, "easy")).metas.length > 5 && (await only(app, "both", {}, SEEN)).metas.length > 5 && !services.asked.length, services.asked);
  clock += 3 * 86400000;
  ok("later there is a newer one", (await app.answer({ do: "list", own: all })).old);
  services.listDown = true;
  ok("without it, the one from before stays", (await app.answer({ do: "list", own: all, fresh: true })).count > 40 && (await only(app, "easy")).metas.length > 5);
  services.listDown = false;
  ok("a row loads it by itself", (await row("easy", {}, [], start(true))).length > 5);
}

// ---- How much somebody knows of each ----

{
  const app = start();
  const known = (more, decks, fresh) => app.answer({ do: "known", own: own(more), decks, fresh });
  ok("nothing is known without a key", !Object.keys((await known({}, [501, 1005], true)).known).length);
  ok("nor before it was asked for", (await known(BOTH, [501, 1005])).old);
  const said = await known(BOTH, [501, 1005, 77], true);
  ok("then it is", said.known[501] === 83 && said.known[1005] === Math.floor(DECKS.find((d) => d.deckId === 1005).known) && said.known[77] === 0, said);
  services.asked.length = 0;
  ok("and is kept", !(await known(BOTH, [501, 1005, 77])).old && (await known(BOTH, [501], true)).known[501] === 83 && !services.asked.length);
  ok("all of it", Object.keys((await known(BOTH)).known).length === 3);
  ok("for this key only", !Object.keys((await known({ keys: { jiten: "another" } })).known).length);
  clock += 4 * 86400000;
  await known(BOTH, [501], true);
  ok("until it is a few days old", services.asked.length === 1, services.asked);
}

// ---- What is kept ----

const app = start();
const ask = (more, fresh, seen = SEEN) => only(app, "both", more, seen, fresh);
let answer = await ask(BOTH);
services.asked.length = 0;
ok("something is there at first, and it says that there is something better", answer.metas.length > 5 && answer.old && answer.other && !services.asked.length, answer);
const before = (await ask(BOTH, true)).metas;
ok("it needs few questions", services.asked.length < 25, services.asked);
ok("with what the titles are about", before.every((m) => m.description?.startsWith("What happens in ")), before[0]);
{
  // After some weeks there are more of them than it keeps. The numbers of the row are all lower than these.
  const old = start();
  old.store.set("about", JSON.stringify(Array.from({ length: 5000 }, (_, i) => [100000 + i, "Something else"])));
  const metas = await row("level", BOTH, SEEN, old);
  ok("also after a long time", metas.length > 0 && metas.every((m) => m.description?.startsWith("What happens in ")), metas[0]);
  ok("and what is not used any more goes", JSON.parse(old.store.get("about")).length < 5000, JSON.parse(old.store.get("about")).length);
}
services.asked.length = 0;
answer = await ask(BOTH);
ok("then it is there at once", answer.metas.length === before.length && !answer.old && !answer.other && !services.asked.length, [answer.metas.length, services.asked.length]);
answer = await ask(BOTH, false, [...SEEN, { id: before[0].id, at: clock }]);
ok("what was watched since then is gone", answer.metas.length === before.length - 1 && answer.metas[0].id === before[1].id);
ok("nothing of ours is in what Nuvio saves of a title", before.every((m) => /^\d{4}$/.test(m.releaseInfo) && !m.status), before[0]);
const names = (one) => one.metas.map((m) => m.id).join();
{
  // Another level: it is what the list says, until Jiten has said more.
  const easy = await ask({ ...BOTH, rows: { level: 1 } });
  ok("another level is there at once", easy.metas.length > 5 && hard(easy.metas.filter((m) => m.type)).slice(0, 5).every((n) => n < 3) && easy.old && easy.other, hard(easy.metas));
  const later = await ask({ ...BOTH, rows: { harder: 1 } }, true);
  ok("and then a better one", names(later) !== before.map((m) => m.id).join() && !later.other && !later.old);
  // Another account: nobody knows yet what suits it.
  const other = await ask({ keys: { nihongotracker: KEY } });
  ok("with another account the row stays until there is a better one", names(other) === names(later) && other.old && other.other);
  await ask(BOTH, true);
}
{
  await only(app, "easy", BOTH, SEEN, true);
  ok("a row for a difficulty does not care about the level", !(await only(app, "easy", { ...BOTH, rows: { harder: 1, level: 2 } }, SEEN)).old && (await only(app, "easy", { ...BOTH, rows: { kinds: ["film"] } }, SEEN)).other);
}
{
  // What is kept while the rows are made: something of the right level comes long before the best that there is.
  const slow = start();
  const kept = [];
  const store = slow.store.set.bind(slow.store);
  slow.store.set = (name, text) => (kept.push([name, services.asked.length, text.length]), store(name, text));
  services.asked.length = 0;
  const all = own({ ...BOTH, rows: { show: ["both", "level", "seen", "beginner", "easy", "average", "hard", "expert"] } });
  const { rows } = await slow.answer({ do: "rows", own: all, seen: SEEN, fresh: true });
  const first = (id) => kept.find(([name]) => name === `row.${id}`);
  ok("rows for a difficulty need no service", rows.length === 8 && first("easy")[1] <= 5 && first("expert")[1] <= 5, kept.map(([name, n]) => [name, n]));
  ok("the others are there after a few questions", first("both")[1] <= 6 && first("level")[1] <= 6 && first("seen")[1] <= 6, kept.map(([name, n]) => [name, n]));
  ok("all of them need few", services.asked.length < 40, services.asked.length);
  ok("nothing of it is asked twice", new Set(services.asked).size === services.asked.length, services.asked.filter((one, i) => services.asked.indexOf(one) !== i));
  ok("and they are all new", rows.every((r) => r.metas.length > 2 && !r.old && !r.other), rows.map((r) => [r.id, r.metas.length, r.old, r.other]));
}
ok("no key is in what is kept", ![...app.store.values()].some((text) => text.includes(KEY) || text.includes(JITEN_KEY)));
ok("which is not much", [...app.store].filter(([name]) => name !== "list").map(([, text]) => text).join("").length < 60000, [...app.store.values()].join("").length);
clock += 13 * 3600000;
answer = await ask(BOTH);
ok("the next day it is there, and old", answer.metas.length === before.length && answer.old && !answer.other);
services.jitenDown = true;
clock += 4 * 86400000;
answer = await ask(BOTH, true);
ok("trouble does not take it away", answer.metas.length === before.length, answer.metas.length);
ok("and it rests for a while", !answer.old);
clock += 61000;
ok("before it asks again", (await ask(BOTH)).old);
services.asked.length = 0;
answer = await ask({ ...BOTH, rows: { harder: -1 } }, true);
ok("other settings work without Jiten, too", answer.metas.length > 5 && answer.other && !answer.old, [answer.metas.length, answer.old, answer.other]);
ok("which is not asked again and again", services.asked.filter((one) => one.startsWith("/jiten/")).length <= 6, services.asked);
services.jitenDown = false;
answer = await ask(BOTH, true);
ok("another day, another order", names(answer) !== before.map((m) => m.id).join() && answer.metas.length > 25);
{
  const other = start();
  const both = (fresh, seen) => only(other, "both", BOTH, seen, fresh);
  await both(true, []);
  ok("a row is kept, also when nobody has watched anything", (await both(false, [])).old === false);
  ok("it is old as soon as somebody has", (await both(false, SEEN)).old && (await both(false, SEEN)).other && (await both(false, SEEN)).metas.length > 5);
  await both(true, SEEN);
  ok("and the next one is kept again", !(await both(false, SEEN)).old);
}
{
  // Every version draws a row as soon as it is kept, so it has to be right there as well.
  const three = start();
  const said = (await three.answer({ do: "rows", own: own({ ...BOTH, rows: { show: ["both", "level", "seen"] } }), seen: SEEN, fresh: true })).rows.map((one) => one.metas.map((m) => m.id));
  const kept = ["both", "level", "seen"].map((id) => JSON.parse(three.store.get(`row.${id}`)).metas.map((m) => m.id));
  const ahead = said[0].slice(0, 20);
  const last = (ids) => ids.filter((id) => !ahead.includes(id)).concat(ids.filter((id) => ahead.includes(id))).join() === ids.join();
  ok("rows that are alike do not begin with the same titles", said.slice(1).every((ids) => ids.length > 5 && last(ids) && ids.some((id) => ahead.includes(id))), said);
  ok("also where they are kept", kept.join("|") === said.join("|"), kept);
  const alone = (await three.answer({ do: "rows", own: own({ ...BOTH, rows: { show: ["seen"] } }), seen: SEEN, fresh: true })).rows[0].metas;
  ok("without the first one, nothing has to give way", alone.length > 5);
}
{
  // What 0.7.0 has kept.
  const old = start();
  old.store.set("row.both", JSON.stringify({ sign: JSON.stringify(["auto", 0]), at: clock, value: { metas: [{ id: "tt1", name: "x" }] } }));
  ok("a row from the version before does no harm", (await only(old, "both", {}, SEEN)).metas.length > 5);
}
metas = await row("level", { keys: { jiten: "wrong", nihongotracker: KEY } });
ok("a wrong key does not stop Jiten", metas.length > 4 && hard(metas).every((n) => n >= 1.9 && n <= 2.7), hard(metas));
ok("every address was right", !services.wrong.length, services.wrong);

services.end();
console.log(failed ? `${failed} of ${count} checks failed.` : `Everything passed, ${count} checks.`);
process.exitCode = failed ? 1 : 0;
