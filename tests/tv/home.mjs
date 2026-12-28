// The part of check.mjs for what advice.js says in Nuvio's own pages: rows and numbers on the home, what stands next to
// the rating of IMDb, and the settings for them. The services, the addon and all titles are made up.
import { addon } from "./addon.mjs";
import { DECKS, JITEN_KEY } from "./jiten.mjs";
import { tvService } from "./service.mjs";
import { sleep } from "./tv.mjs";
import { KEY, trackers } from "./trackers.mjs";

const shared = (name) => `NuvigoTV.shared(${JSON.stringify(name)})`;
const ROUTER = `${shared("ui/navigation/routerState")}.Router`;
const HOME = `${shared("ui/screens/home/homeScreen")}.HomeScreen`;
const STORE = `${shared("data/local/homeCatalogStore")}.HomeCatalogStore`;
const key = (id) => `media-server-nuvigo-${id}_series_resume`;

let services, source;
/** Runs before the app does: it is not signed in, has an addon, and asks the stand-ins. */
export async function start() {
  services = await trackers();
  source = await addon(services.places.jiten.slice(0, -6));
  const kept = { hasSeenAuthQrOnFirstLaunch: true, skipAuthQrGate: true, installedAddonUrls: [source.address], "nuvigo.study": { trackKey: KEY, jitenKey: JITEN_KEY } };
  return `for (const [name, value] of Object.entries(${JSON.stringify(kept)})) if (localStorage.getItem(name) === null) localStorage.setItem(name, JSON.stringify(value));
    { let places = {}; Object.defineProperty((window.NuvigoTV = {}), "places", { configurable: true, get: () => places, set: (all) => (places = Object.assign(all, ${JSON.stringify(services.places)})) }); }`;
}

/** What the large title shows of the one with the focus, and from when on. Nuvio draws one picture over the other. */
const LARGE = `(() => {
  const home = ${HOME}, card = document.querySelector(".home-modern-hero-card"), id = home.getCurrentFocusedNode()?.dataset.itemId;
  const name = (n) => n?.heroBackdropCanvasSrc || n?.getAttribute("src") || "";
  const ready = card?.dataset.itemId === id && !/is-hero-(meta-enriching|focus-pending)/.test(card.className);
  return { id, ready, text: ready ? card.querySelector(".home-hero-description")?.textContent.trim() ?? "" : "", imdb: /imdb/i.test(card?.querySelector(".home-modern-hero-meta-line")?.innerHTML ?? "") || /imdb/i.test(card?.querySelector(".home-modern-hero-secondary")?.innerHTML ?? ""),
    picture: name(card?.querySelector("img.home-hero-backdrop:not(.home-hero-backdrop-transition-ghost)")), logo: name(card?.querySelector("img.home-hero-logo:not(.home-hero-logo-transition-ghost)")) };
})()`;

/** Addons that take their time. A title of ours has its picture and its text from us, and one that has both in its catalog waits for a moment only. */
async function slow(check, { source, into }) {
  const { tv } = check;
  const late = (ms) => fetch(`${source.address}/late/${ms}`);
  const large = () => tv.js(LARGE);
  const its = (id, kind) => (seen) => seen[kind].includes(`/${kind === "picture" ? "background" : "logo"}/medium/${id}/img`);
  /** Goes to the next title, and says how long it took until it was there as it has to be. */
  const next = async (right, seconds = 8) => {
    const { id } = await large();
    const from = Date.now();
    await tv.key("right");
    let seen = await large();
    while ((seen.id === id || !right(seen)) && Date.now() - from < seconds * 1000) {
      await sleep(25);
      seen = await large();
    }
    return { ...seen, right: seen.id !== id && right(seen), took: Date.now() - from };
  };
  const whole = (seen) => seen.ready && seen.text && its(seen.id, "picture")(seen) && its(seen.id, "logo")(seen);
  /** Goes on until the next title of the row has a picture and a logo, and nobody has asked the addon about it. Only that knows the country. */
  const unknown = async (row) => {
    for (let i = 0; i < 14; i++) {
      const { id } = await large();
      const all = await tv.js(`${HOME}.rows.find((row) => row.homeCatalogKey === ${JSON.stringify(row)}).result.data.items.map((item) => [item.id, Boolean(item.background && item.logo && !item.country)])`);
      if (all[all.findIndex(([one]) => one === id) + 1]?.[1]) return;
      await tv.key("right");
      await sleep(80);
    }
  };

  await late(3000);
  await into(key("easy"));
  const times = [];
  for (let i = 0; i < 3; i++) {
    await unknown(key("easy"));
    const seen = await next(whole);
    times.push(seen.took);
    check.ok("with a slow addon, a title of ours is there at once", seen.right && seen.took < 1600 && !/from=addon/.test(seen.picture + seen.logo), seen);
  }
  const before = await large();
  const until = Date.now() + 6000;
  while (!(await large()).imdb && Date.now() < until) await sleep(50);
  const after = await large();
  check.ok("what the addon knows is added when it comes", !before.imdb && after.imdb && after.id === before.id, [before, after]);
  check.ok("and nothing changes under somebody's eyes", ["text", "picture", "logo"].every((what) => after[what] === before[what]), [before, after]);

  await into("test.addon_series_popular");
  await unknown("test.addon_series_popular");
  const theirs = await next(whole);
  times.push(theirs.took);
  check.ok("one of the addon's own row waits for a moment, and not for all of it", theirs.right && theirs.took < 2300, theirs);

  // The page of a title does not wait for it either. What cannot be reached yet is not shown as if it could.
  const page = () =>
    tv.js(`(() => {
      const shell = document.querySelector("#detail .series-detail-shell"), of = (what) => shell?.querySelector(what), top = (what) => Math.round(of(what)?.getBoundingClientRect().top ?? -1);
      return { waits: Boolean(document.querySelector("#detail .detail-known")), text: of(".detail-synopsis-preview")?.textContent.trim() ?? "", picture: of(".series-detail-backdrop")?.style.backgroundImage ?? "", logo: of(".series-detail-logo")?.src ?? "",
        reach: document.querySelectorAll("#detail .focusable").length, episodes: document.querySelectorAll("#detail .series-episode-card").length, at: [top(".detail-hero-brand"), top(".series-detail-description")] };
    })()`);
  await late(4000);
  await unknown("test.addon_series_popular");
  const { id } = await next(whole);
  const opened = Date.now();
  await tv.key("ok");
  let known = await page();
  while (!known.waits && Date.now() - opened < 3000) {
    await sleep(25);
    known = await page();
  }
  const took = Date.now() - opened;
  await sleep(700); // until its logo has its size
  known = await page();
  check.ok("the page of a title shows what is known of it at once", known.waits && known.text && known.picture.includes(id) && known.logo.includes(id) && took < 1200, { took, ...known });
  check.ok("and nothing there can be pressed yet", !known.reach && !known.episodes, known);
  await tv.picture("page-waits");
  await tv.until(`document.querySelectorAll("#detail .focusable").length > 3`, 12, "the page with its buttons").catch(() => {});
  await sleep(500);
  const done = await page();
  check.ok("the buttons and episodes come with the addon, and the rest stays where it is", !done.waits && done.episodes && done.at.every((y, i) => Math.abs(y - known.at[i]) < 3), [known, done]);
  await tv.picture("page-done");
  await tv.key("back");
  await tv.until(`${ROUTER}.getCurrent() === "home"`, 5, "the home");
  check.page = `the page of a title is there after ${took} ms`;

  await late(0);
  await into(key("level"));
  await unknown(key("level"));
  await next(whole);
  await sleep(1500);
  const quick = await next(whole);
  check.ok("with a quick one, the next title is complete at once", quick.right && quick.imdb && quick.took < 1300, quick);
  check.slow = `with an addon that takes 3 s, a title is there after ${times.join(", ")} ms, and with a quick one after ${quick.took} ms`;
}

export async function home(check, { folder, fromPhone, settings }) {
  const { tv } = check;
  const quiet = ["log", "info", "warn"].map((name) => [name, console[name]]);
  for (const [name] of quiet) console[name] = () => {};
  const service = tvService(folder);
  try {
    const look = () =>
      tv.js(`(() => {
        const box = (n) => { if (!n?.firstChild) return null; const range = document.createRange(); range.selectNodeContents(n.firstChild); const r = range.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].map(Math.round); };
        const own = (n) => [...n.childNodes].filter((c) => c.nodeType === 3 || !c.classList?.contains("nuvigo-numbers")).map((c) => c.textContent).join("").trim();
        const text = (where) => document.querySelector(where)?.textContent.trim() ?? "";
        const heads = [...document.querySelectorAll(".home-row-title, .home-grid-section-divider")], numbers = document.querySelector(".nuvigo-numbers"), label = document.querySelector(".nuvigo-rating");
        const cards = (row) => [...document.querySelectorAll('[data-row-key="' + row + '"] .home-content-card')];
        return { page: ${ROUTER}.getCurrent(), at: document.querySelector(".home-content-card.focused, .home-hero-card.focused")?.closest("[data-row-key]")?.dataset.rowKey ?? "", layout: ${HOME}.renderedLayoutMode, rows: heads.map(own), numbers: numbers?.textContent ?? "", first: numbers ? own(numbers.parentElement) : "", all: document.querySelectorAll(".nuvigo-numbers").length, place: box(numbers), title: box(heads[0]),
          own: Object.fromEntries(["both", "level", "seen", "easy"].map((id) => [id, cards("media-server-nuvigo-" + id + "_series_resume").length])),
          names: cards(${JSON.stringify(key("both"))}).slice(0, 8).map((n) => n.dataset.itemTitle), theirs: cards("test.addon_series_popular").slice(0, 3).map((n) => n.dataset.itemTitle),
          hero: text(".home-hero-title-text"), rating: text(".home-hero-card .nuvigo-rating"), detail: text(".detail-meta-row .nuvigo-rating"), beside: [label?.previousElementSibling, label?.previousElementSibling?.previousElementSibling].some((n) => n?.matches?.(".home-hero-imdb, .series-imdb-badge")),
          line: [...document.querySelectorAll(".nuvigo-line-of-title")].map((n) => [...n.children].map((c) => c.textContent).filter(Boolean).join(" / ")).join() };
      })()`);
    /** Waits until the home is as it should be, and says what it was like instead. */
    const see = async (what, right, seconds = 6) => {
      const end = Date.now() + seconds * 1000;
      let seen = await look();
      while (!right(seen) && Date.now() < end) {
        await sleep(60);
        seen = await look();
      }
      check.ok(what, right(seen), seen);
      return seen;
    };
    const go = (page, how = {}) => tv.js(`${ROUTER}.navigate(${JSON.stringify(page)}, ${JSON.stringify(how)}); 0`);
    const asked = (what) => services.asked.filter((url) => url.startsWith(what));
    /** Another page and back, as after a look into the settings. */
    const again = async () => {
      await go("settings");
      await tv.until(`document.querySelector('[data-section="about"]')`, 10, "Nuvio's settings");
      await go("home");
      await tv.until(`document.querySelector(".home-content-card")`, 10, "the home");
    };
    /** Goes with the remote until a title of this row has the focus. */
    const into = async (row) => {
      const there = `Boolean(document.querySelector('[data-row-key="${row}"] .home-content-card.focused'))`;
      for (let i = 0; i < 12 && !(await tv.js(there)); i++) await check.keys(i < 6 ? "up" : "down");
      return tv.js(there);
    };
    const texts = (where) => tv.js(`[...document.querySelectorAll(${JSON.stringify(where)})].map((n) => n.textContent.trim())`);
    const title = DECKS.find((d) => d.deckId === 1021);
    const THEIRS = ["Popular - Series", "New - Series"];

    // Both accounts are connected, and still nothing is on.
    await go("home");
    await see("without a switch the home is Nuvio's", (s) => s.page === "home" && s.rows.length === 2 && !s.rows.some((name) => /Recommended|level/.test(name)) && !s.numbers && !s.rating, 15);
    await go("detail", { itemId: title.imdb, itemType: "series" });
    await tv.until(`document.querySelector(".detail-meta-row")`, 10, "the page of a title");
    await sleep(500);
    await see("and so is the page of a title", (s) => !s.line && !s.detail);
    check.ok("nobody is asked for anything", !["/jiten", "/titles", "/nihongotracker/users/tester", "/nihongotracker/media-recommendations"].some((what) => asked(what).length), services.asked);

    // The settings.
    await go("settings");
    const { to, focus, list } = await settings(check);
    const switches = async () => (await list()).filter(([, on]) => on !== null).map(([name, on]) => `${name}: ${on}`).join();
    await to("Recommendations and stats");
    check.ok("the settings say that it is off", /Off$/.test(await focus()), await focus());
    await check.keys("ok");
    await sleep(300);
    check.ok("three switches, all of them off", (await switches()) === "Recommend what to watch: false,On the home: false,For each title: false", await switches());
    await tv.picture("advice-off");
    await to("Recommend what to watch");
    await check.keys("ok");
    await sleep(300);
    const names = (await list()).map(([name]) => name);
    check.ok("with it come the choices", ["Rows on the home", "Your level", "Difficulty", "Kinds", "Recommended by"].every((name) => names.includes(name)), names);
    await to("On the home");
    await check.keys("ok");
    await to("For each title");
    await check.keys("ok");
    await to("What it says of a title");
    check.ok("a row says what stands there", /Difficulty, how much of it you know$/.test(await focus()), await focus());
    await tv.picture("advice-on");
    await to("Numbers on the home");
    check.ok("and one what the numbers are", /Level, days in a row, hours this week$/.test(await focus()), await focus());
    await check.keys("ok");
    await sleep(300);
    const numbers = await list();
    check.ok("each has a switch on a page of its own", numbers.filter(([, on]) => on).length === 3 && numbers.filter(([, on]) => on === false).map(([name]) => name).join() === "Hours in total,Known words", numbers);
    await tv.picture("advice-numbers");
    await check.keys("back");
    await sleep(300);
    check.ok("Back goes to the row that opened it", (await focus()).startsWith("Numbers on the home"), await focus());
    await to("Rows on the home");
    check.ok("a row says which rows there are", /Recommended for you, For your level$/.test(await focus()), await focus());
    await check.keys("ok");
    await sleep(300);
    const rows = (await list()).filter(([, on]) => on !== null);
    check.ok("each row has a switch, too", rows.length === 8 && rows.map(([, on]) => Number(on)).join("") === "11000000", rows);
    await to("Easy Japanese");
    await check.keys("ok");
    await sleep(200);
    await tv.picture("advice-rows");

    // The home.
    await go("home");
    const all = await see("ours are the first rows, in their order", (s) => s.rows.join() === ["Recommended for you", "For your level", "Easy Japanese", ...THEIRS].join() && s.own.both >= 5 && s.own.level >= 5 && s.own.easy >= 5);
    await see("and whoever has switched them on is taken to the first one", (s) => s.at === key("both"));
    await see("the numbers are at the end of the first title", (s) => s.numbers === "Level 45  ·  21 days in a row  ·  5.4 h this week" && s.first === "Recommended for you" && s.all === 1);
    await sleep(600);
    await tv.picture("advice-home");
    const { place, title: head } = await look();
    check.ok("on the right of the picture, in the same line", place[2] <= 1880 && place[2] > 1700 && place[1] >= head[1] - 4 && place[3] <= head[3] + 4 && place[0] > 700, [place, head]);
    const got = await tv.js(`${HOME}.rows.find((r) => r.homeCatalogKey === ${JSON.stringify(key("both"))}).result.data.items.map((i) => [i.id, i.name, i.poster])`);
    check.ok("each has a name, a picture and an id that addons know", got.length > 30 && got.every(([id, name, poster]) => /^(tt|tmdb:|kitsu:)\d/.test(id) && name && poster), got.slice(0, 4));
    check.ok("nothing for adults, and no later seasons", !got.some(([, name]) => /adult|Season 2|series 2/i.test(name)), got.map(([, name]) => name));

    // Nuvio saves the year with a title, also in the account. Nothing of ours may go with it.
    await tv.js(`${HOME}.openPosterHoldMenu(document.querySelector('[data-row-key="${key("both")}"] .home-content-card'), true); 0`);
    await tv.until(`${HOME}.posterHoldMenu`, 4, "the menu of a poster");
    await sleep(300);
    await tv.picture("advice-menu");
    await check.keys("down");
    await check.keys("ok");
    const library = () => tv.js(`${shared("data/repository/savedLibraryRepository")}.savedLibraryRepository.getAll()`);
    const until = Date.now() + 4000;
    while (!(await library()).length && Date.now() < until) await sleep(100);
    const [saved] = await library();
    check.ok("nothing of it is saved with a title", saved?.contentId === got[0][0] && /^(\d{4})?$/.test(saved.releaseInfo ?? "") && !/Easy|Average|nuvigo/.test(JSON.stringify(saved)), saved);
    await tv.js(`${HOME}.closePosterHoldMenu(); 0`);

    // What Jiten says of every title, next to the rating of IMDb.
    const SAID = /^Jiten\d\.\d (Beginner|Easy|Average|Hard|Expert) · \d+ %$/;
    check.ok("the remote gets into the row", await into(key("both")));
    await see("the large title has it", (s) => SAID.test(s.rating) && s.beside && s.rating.includes(DECKS.find((d) => d.name === s.hero)?.hard.toFixed(1)));
    await sleep(400);
    await tv.picture("advice-focus");
    check.ok("also into those of an addon", await into("test.addon_series_popular"));
    await see("and there every title has it, too", (s) => SAID.test(s.rating) && s.beside && DECKS.slice(20, 44).some((d) => d.name === s.hero && s.rating.includes(d.hard.toFixed(1))));
    await sleep(400);
    await tv.picture("advice-theirs");
    await slow(check, { source, into, see });
    await go("detail", { itemId: title.imdb, itemType: "series" });
    await see("and the page of a title", (s) => /^Jiten2\.2 Average · \d+ %$/.test(s.detail) && s.beside && !s.line);
    await check.set({ titleWords: true, titleTime: true });
    await go("detail", { itemId: title.imdb, itemType: "series", again: 1 });
    await see("with a line for what somebody wants to know besides", (s) => /^[\d,]+ words( \/ [\d.]+ h watched)?$/.test(s.line) && s.detail);
    await sleep(500);
    await tv.picture("advice-title");
    await go("detail", { itemId: "tt0009999", itemType: "series", fallbackTitle: "Nobody knows it" });
    await sleep(700);
    await see("a title that Jiten does not have has nothing", (s) => !s.line && !s.detail);
    await go("home");
    await see("the home is as it was", (s) => s.rows.join() === all.rows.join() && s.names.join() === all.names.join() && s.numbers);
    await tv.until(`${HOME}.loadedHomeRouteInputSignature`, 5, "the home to be loaded");
    check.ok("and Nuvio sees no change in it that would load it again", await tv.js(`${HOME}.loadedHomeRouteInputSignature === ${HOME}.buildHomeRouteInputSignature()`));
    // Back leads to where somebody was, and to a row that they have switched on in between.
    await into("test.addon_series_popular");
    await go("settings");
    await tv.js(`${ROUTER}.back({ skipConsume: true }); 0`);
    await see("Back leads to where somebody was", (s) => s.page === "home" && s.at === "test.addon_series_popular");
    await go("settings");
    await check.set({ adviceHard: true });
    await tv.js(`${ROUTER}.back({ skipConsume: true }); 0`);
    await see("and to a row that they have switched on in between", (s) => s.page === "home" && s.at === key("hard") && s.rows.includes("Hard Japanese"));
    await sleep(400);
    await tv.picture("advice-new");
    await check.set({ adviceHard: false });
    await again();
    await see("without its switch it goes again, and the focus is where one can see it", (s) => s.rows.join() === all.rows.join() && s.at === key("both") && s.title[1] > 0 && s.title[3] < 1080);
    // The row grows while somebody goes to the right.
    await into(key("both"));
    const before = (await look()).own.both;
    for (let i = 0; i < 14; i++) await check.keys("right");
    await see("more of them come at its end", (s) => s.own.both > before, 4);

    // Without the key, then an addon that does not answer any more, and the key again: with nothing but that, while the home is open.
    await check.set({ jitenKey: "", trackKey: "" });
    await again();
    const without = await see("without accounts, what is easy comes first", (s) => s.names.length === 8 && s.names.join() !== all.names.join() && s.names.every((name) => Math.abs(DECKS.find((d) => d.name === name).hard - 1.5) <= 0.55) && !/%/.test(s.rating));
    /** A real TV stands still for almost a second while it draws, and that is just when Nuvio reads what it has kept. */
    const SLOW = `{ const { get } = IDBObjectStore.prototype; IDBObjectStore.prototype.get = function () {
      if (this.name === "snapshots") queueMicrotask(() => { for (const end = performance.now() + 800; performance.now() < end; ); });
      return get.apply(this, arguments);
    }; }`;
    const start = async (before = "") => {
      const { identifier } = await tv.send("Page.addScriptToEvaluateOnNewDocument", { source: before });
      await tv.js("location.reload(); 0");
      await sleep(300);
      await tv.until(`Boolean(globalThis.__NUVIO_SHARED_MODULES__?.["js/ui/navigation/routerState.js"]) && !document.getElementById("nuvio-startup-splash")`, 20, "Nuvio after a restart");
      await tv.send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
      await go("home");
    };
    // The next one is the first start at which Nuvio knows this addon, and then it keeps the rows.
    await start();
    await see("after a restart all of them are there", (s) => s.rows.join() === all.rows.join() && s.names.join() === without.names.join());
    await sleep(500);
    const load = `${HOME}.homeLoadToken`;
    const loads = await tv.js(load);
    await fetch(`${source.address}/silence`);
    let at = Date.now();
    await check.set({ jitenKey: JITEN_KEY, trackKey: KEY });
    await see("with the key, better ones are there at once", (s) => s.names.length === 8 && s.names.join() !== without.names.join() && s.rows.join() === all.rows.join(), 4);
    const byKey = Date.now() - at;
    await see("and how much of a title is known", (s) => SAID.test(s.rating));
    check.ok("Nuvio has loaded nothing for it", (await tv.js(load)) === loads);
    await start();
    at = Date.now();
    await see("and a start does not wait for that addon, neither for ours nor for its own rows of the last time", (s) => s.rows.join() === all.rows.join() && s.own.both >= 5 && s.own.easy >= 5, 1.5);
    check.times = `${check.slow}, ${check.page}, other rows ${byKey} ms after the key, and all of them ${Date.now() - at} ms after a start`;
    await start(SLOW);
    await see("not on a slow TV either", (s) => s.rows.join() === all.rows.join() && s.own.both >= 5 && s.own.easy >= 5, 1.5);
    // After a few seconds Nuvio gives up on it, and would show empty rows.
    await sleep(4500);
    await see("and its rows stay when it does not answer at all", (s) => s.rows.join() === all.rows.join() && s.theirs.length === 3 && s.theirs.every((name) => DECKS.some((d) => d.name === name)), 0.1);
    await fetch(`${source.address}/speech`);

    // Nuvio's settings for the home are for them, too.
    await check.set({ adviceLikely: false, adviceEasy: false });
    await again();
    await see("a row goes with its switch", (s) => s.rows.join() === ["Recommended for you", ...THEIRS].join());
    const order = await tv.js(`${STORE}.get().order`);
    check.ok("ours are a part of Nuvio's order", order.slice(0, 4).join() === ["both", "level", "easy", "hard"].map(key).join() && order.length === 6, order);
    await tv.js(`${STORE}.setOrder(${JSON.stringify([...order.slice(1), order[0]])}, { silentSync: true }); 0`);
    await again();
    await see("somebody moves one to the end, and there it stays", (s) => s.rows.at(-1) === "Recommended for you" && s.rows.length === 3 && s.first === s.rows[0]);
    // Nuvio makes the order for an account from this list, and the home from the one with media servers.
    const sent = await tv.js(`${shared("data/repository/addonRepository")}.addonRepository.getInstalledAddons().then((all) => all.map((one) => one.id))`);
    check.ok("it is no part of what goes to an account", sent.join() === "test.addon", sent);
    await tv.js(`${STORE}.toggleDisabled(${JSON.stringify(key("both"))}, { silentSync: true }); 0`);
    await again();
    await see("hidden there, it is gone", (s) => s.rows.length === 2 && s.numbers);
    await tv.js(`${STORE}.toggleDisabled(${JSON.stringify(key("both"))}, { silentSync: true }); 0`);

    // Coming back, Nuvio shows the home as it was. What was changed in the settings is there all the same.
    await check.set({ statsWeek: false, titleDifficulty: false });
    await again();
    await see("other numbers are there when somebody comes back", (s) => /^Level 45  ·  21 days in a row$/.test(s.numbers));
    await into("test.addon_series_popular");
    await see("and a title says only how much of it is known", (s) => /^Jiten\d+ %$/.test(s.rating));
    await check.set({ titleStats: false, statsWeek: true, titleDifficulty: true });
    await again();
    await see("without the switch for it, a title says nothing of ours", (s) => !s.rating && s.numbers);
    await check.set({ titleStats: true });

    // Two rows, the other layouts, and services that do not answer.
    await check.set({ adviceBoth: false, adviceLikely: true, adviceSeen: true, statsStreak: false, statsWords: true });
    const BELOW = /^(Beginner|Easy|Average|Hard|Expert) \d\.\d · \d+ %$/;
    for (const layout of ["classic", "grid", "modern"]) {
      await tv.js(`${shared("data/local/layoutPreferences")}.LayoutPreferences.set({ homeLayout: ${JSON.stringify(layout)} }); 0`);
      await again();
      const seen = await see(`${layout}: two rows and other numbers`, (s) => s.layout === layout && s.rows[0] === "For your level" && s.rows[1] === "Like what you have watched" && s.own.level >= 5 && s.own.seen >= 5 && /^Level 45  ·  5\.4 h this week  ·  [\d,]+ words$/.test(s.numbers) && /^For your level(\s+from Nuvigo)?$/.test(s.first) && s.all === 1);
      check.ok(`${layout}: they do not touch the title`, seen.place?.[0] > 700 && seen.place[2] < 1900 && seen.place[1] >= seen.title[1] - 4 && seen.place[3] <= seen.title[3] + 4, [seen.place, seen.title]);
      if (layout !== "modern") {
        // This large title is not the one with the focus, but from the rows of the addons.
        await see(`${layout}: the large title has it as well`, (s) => SAID.test(s.rating));
        const right = `[...document.querySelectorAll('[data-row-key="${key("level")}"] .home-poster-subtitle')].map((n) => n.textContent.trim())`;
        await tv.until(`${right}.length >= 5 && ${right}.every((said) => / %$/.test(said))`, 6, "texts below the posters").catch(() => {});
        const below = await tv.js(right);
        check.ok(`${layout}: it stands below the posters`, below.length >= 5 && below.every((said) => BELOW.test(said)), below);
        const cut = await tv.js(`[...document.querySelectorAll(".home-poster-subtitle")].filter((n) => n.scrollWidth > n.clientWidth).map((n) => n.textContent)`);
        check.ok(`${layout}: where it has enough room`, !cut.length, cut);
      }
      await sleep(400);
      await tv.picture(`advice-${layout}`);
      if (layout !== "classic") continue;
      check.ok("the remote gets there, too", await into(key("level")));
      await tv.until(`document.querySelector(".home-poster-expanded-meta .nuvigo-rating")`, 8, "the larger poster").then(() => check.ok("a poster with the focus says it in its line", true), async () => check.ok("a poster with the focus says it in its line", false, await texts(".home-poster-expanded-meta")));
      await tv.picture("advice-larger");
      await tv.js(`${HOME}.openCatalogSeeAllFromNode(document.querySelector('[data-row-key="${key("level")}"] [data-action="openCatalogSeeAll"]')); 0`);
      await tv.until(`document.querySelectorAll(".seeall-card").length > 12`, 6, "all of them").then(() => check.ok("all of them have a page", true), (e) => check.ok("all of them have a page", false, e.message));
      const every = await texts(".seeall-card-year");
      check.ok("which says it as well", every.length > 12 && every.every((text) => BELOW.test(text)), every);
      const lines = await tv.js(`[...document.querySelectorAll(".seeall-card-year")].map((n) => n.getClientRects().length && n.firstChild.getClientRects().length)`);
      check.ok("in one line", lines.every((n) => n === 1), lines.slice(0, 9));
      await sleep(400);
      await tv.picture("advice-all");
      await go("search", { query: "the" });
      // How much of a title somebody knows is asked for when it is drawn.
      await tv.until(`((all) => all.length > 2 && all.every((n) => / %$/.test(n.textContent.trim())))([...document.querySelectorAll(".search-result-date")])`, 8, "what the search has found").catch(() => {});
      const results = await texts(".search-result-date");
      check.ok("search results say it, too", results.length > 2 && results.every((text) => BELOW.test(text)), results);
      await sleep(400);
      await tv.picture("advice-search");
    }
    await check.set({ titlePosters: false });
    await tv.js(`${shared("data/local/layoutPreferences")}.LayoutPreferences.set({ homeLayout: "classic" }); 0`);
    await again();
    await see("without its switch, nothing stands below posters", (s) => s.layout === "classic" && SAID.test(s.rating));
    const years = await texts(`[data-row-key="${key("level")}"] .home-poster-subtitle`);
    check.ok("but the year", years.length >= 5 && years.every((text) => /^\d{4}$/.test(text)), years);
    await tv.js(`${shared("data/local/layoutPreferences")}.LayoutPreferences.set({ homeLayout: "modern" }); 0`);
    services.jitenDown = true;
    services.asked.length = 0;
    await again();
    await see("without the services everything stays", (s) => s.own.level >= 5 && s.own.seen >= 5 && s.numbers);
    services.jitenDown = false;

    // Everything off, and another language.
    await check.set({ language: "de" });
    await again();
    await see("who learns German gets nothing of it", (s) => s.rows.length === 2 && !s.numbers && !s.rating);
    await check.set({ language: "ja" });
    await again();
    await see("and it comes back with Japanese", (s) => s.rows.length === 4 && s.numbers);
    await check.set({ trackKey: "", statsWords: false });
    await again();
    await see("with Jiten alone, the number on the home is that of the words", (s) => /^[\d,]+ words$/.test(s.numbers));
    await check.set({ adviceOn: false, homeStats: false, titleStats: false });
    await again();
    await see("switched off, it is gone", (s) => s.rows.length === 2 && !s.numbers && !s.rating);
    check.ok("nothing has failed on the way", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems ?? []"));

    // The account at Jiten. No phone has a browser as old as that of a TV from 2020.
    await check.set({ jitenKey: "" });
    if (process.env.OLDER) return;
    await tv.js(`NuvigoTV.showAccounts("Jiten"); 0`);
    const phone = await fromPhone(tv, "jiten");
    check.ok("a phone asks for the key of Jiten only", await phone.alone());
    check.ok("a wrong one is not taken", /does not accept this key/.test(await phone.send("jiten-key-0009")) && !(await tv.js("NuvigoTV.settings.jitenKey")));
    check.ok("the right one is", /^Connected/.test(await phone.send(JITEN_KEY)) && (await tv.js("NuvigoTV.settings.jitenKey")) === JITEN_KEY);
    await phone.leave();
    await tv.until(`!document.querySelector(".nuvigo-address")`, 5, "the code to go away");
    check.ok("only what the services know was asked for", !services.wrong.length, services.wrong);
  } finally {
    for (const [name, one] of quiet) console[name] = one;
    service.onStop();
    services.end();
    source.end();
  }
}
