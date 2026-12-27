// The part of check.mjs for what advice.js says in Nuvio's own pages: rows and numbers on the home, a line on the page
// of a title, and the settings for them. The services, the addon and all titles are made up.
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
        const heads = [...document.querySelectorAll(".home-row-title, .home-grid-section-divider")], numbers = document.querySelector(".nuvigo-numbers");
        const cards = (row) => [...document.querySelectorAll('[data-row-key="' + row + '"] .home-content-card')];
        return { page: ${ROUTER}.getCurrent(), layout: ${HOME}.renderedLayoutMode, rows: heads.map(own), numbers: numbers?.textContent ?? "", first: numbers ? own(numbers.parentElement) : "", all: document.querySelectorAll(".nuvigo-numbers").length, place: box(numbers), title: box(heads[0]),
          own: ["both", "level", "seen"].map((id) => cards("media-server-nuvigo-" + id + "_series_resume").length), line: [...document.querySelectorAll(".nuvigo-line-of-title")].map((n) => [...n.children].map((c) => c.textContent).filter(Boolean).join(" / ")).join() };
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
    const title = DECKS.find((d) => d.deckId === 1021);

    // Both accounts are connected, and still nothing is on.
    await go("home");
    await see("without a switch the home is Nuvio's", (s) => s.page === "home" && s.rows.length === 2 && !s.rows.some((name) => /Recommended|level/.test(name)) && !s.numbers, 15);
    await go("detail", { itemId: title.imdb, itemType: "series" });
    await tv.until(`document.querySelector(".detail-meta-row")`, 10, "the page of a title");
    await sleep(500);
    await see("and so is the page of a title", (s) => !s.line);
    check.ok("nobody is asked for anything", !asked("/jiten").length && !asked("/nihongotracker/users/tester").length && !asked("/nihongotracker/media-recommendations").length, services.asked);

    // The settings.
    await go("settings");
    const { to, focus, list } = await settings(check);
    await to("Recommendations and stats");
    check.ok("the settings say that it is off", /Off$/.test(await focus()), await focus());
    await check.keys("ok");
    await sleep(300);
    check.ok("three switches, all of them off", (await list()).filter(([, on]) => on !== null).map(([name, on]) => `${name}: ${on}`).join() === "Recommend what to watch: false,On the home: false,On the page of a title: false", await list());
    await tv.picture("advice-off");
    await to("Recommend what to watch");
    await check.keys("ok");
    await sleep(300);
    const names = (await list()).map(([name]) => name);
    check.ok("with it come the choices", ["Based on", "Your level", "Difficulty", "Kinds", "Recommended by"].every((name) => names.includes(name)), names);
    await to("On the home");
    await check.keys("ok");
    await to("On the page of a title");
    await check.keys("ok");
    await to("Numbers of a title");
    check.ok("a row says what the line is about", /Difficulty, how much of it you know$/.test(await focus()), await focus());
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

    // The home.
    await go("home");
    const both = await see("the recommendations are the first row", (s) => s.rows[0] === "Recommended for you" && s.rows.length === 3 && s.own[0] >= 5);
    await see("the numbers are at the end of its title", (s) => s.numbers === "Level 45  ·  21 days in a row  ·  5.4 h this week" && s.first === "Recommended for you" && s.all === 1);
    await sleep(600);
    await tv.picture("advice-home");
    const { place, title: head } = await look();
    check.ok("on the right of the picture, in the same line", place[2] <= 1880 && place[2] > 1700 && place[1] >= head[1] - 4 && place[3] <= head[3] + 4 && place[0] > 700, [place, head]);
    const got = await tv.js(`${HOME}.rows.find((r) => r.homeCatalogKey === ${JSON.stringify(key("both"))}).result.data.items.map((i) => [i.id, i.name, i.poster, i.nuvigo])`);
    check.ok("each has a name, a picture and an id that addons know", got.length > 30 && got.every(([id, name, poster]) => /^(tt|tmdb:|kitsu:)\d/.test(id) && name && poster), got.slice(0, 4));
    check.ok("and what Jiten says of its difficulty", got.filter(([, , , said]) => /^(\d+ % known|\w+ \d\.\d)$/.test(said)).length > got.length / 2, got.slice(0, 4));
    const texts = (where) => tv.js(`[...document.querySelectorAll(${JSON.stringify(where)})].map((n) => n.textContent.trim())`);
    const SAID = /^\d{4} · \d+ % known$/;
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
    check.ok("nothing of it is saved with a title", saved?.contentId === got[0][0] && /^(\d{4})?$/.test(saved.releaseInfo ?? "") && !/known|nuvigo/.test(JSON.stringify(saved)), saved);
    await tv.js(`${HOME}.closePosterHoldMenu(); 0`);

    // One of them, and all of them.
    await go("detail", { itemId: title.imdb, itemType: "series" });
    await see("the page of a title has one more line", (s) => /^Jiten 2\.2 Average \/ \d+ % known$/.test(s.line));
    await sleep(500);
    await tv.picture("advice-title");
    await go("detail", { itemId: "tt0009999", itemType: "series", fallbackTitle: "Nobody knows it" });
    await sleep(700);
    await see("and one that Jiten does not have has none", (s) => !s.line);
    await go("home");
    await see("the home is as it was", (s) => s.rows.join() === both.rows.join() && s.numbers);
    const loads = () => tv.js(`${HOME}.loadedHomeRouteInputSignature === ${HOME}.buildHomeRouteInputSignature()`);
    await tv.until(`${HOME}.loadedHomeRouteInputSignature`, 5, "the home to be loaded");
    check.ok("and Nuvio sees no change in it that would load it again", await loads());
    // The row grows while somebody goes to the right.
    const there = `Boolean(document.querySelector('[data-row-key="${key("both")}"] .home-content-card.focused'))`;
    for (let i = 0; i < 9 && !(await tv.js(there)); i++) await check.keys(i < 5 ? "up" : "down");
    check.ok("the remote gets into the row", await tv.js(there));
    // This layout has no text below the posters, only the large title above them.
    await tv.until(`/^\\d{4}\\d+ % known$/.test(document.querySelector(".home-modern-hero-meta-group-trailing")?.textContent.replace(/\\s*(24m)?\\s*/, "") ?? "")`, 6, "the line of the large title").then(() => check.ok("the large title says how much of it is known", true), async () => check.ok("the large title says how much of it is known", false, await texts(".home-modern-hero-meta-group")));
    await sleep(400);
    await tv.picture("advice-focus");
    const before = (await look()).own[0];
    for (let i = 0; i < 14; i++) await check.keys("right");
    await see("more of them come at its end", (s) => s.own[0] > before, 4);

    // Nuvio's settings for the home are for them, too.
    const order = await tv.js(`${STORE}.get().order`);
    check.ok("the row is a part of Nuvio's order", order[0] === key("both") && order.length === 3, order);
    await tv.js(`${STORE}.setOrder(${JSON.stringify([...order.slice(1), order[0]])}, { silentSync: true }); 0`);
    await again();
    await see("somebody moves it to the end, and there it stays", (s) => s.rows.at(-1) === "Recommended for you" && s.rows.length === 3 && s.first === s.rows[0]);
    // Nuvio makes the order for an account from this list, and the home from the one with media servers.
    const sent = await tv.js(`${shared("data/repository/addonRepository")}.addonRepository.getInstalledAddons().then((all) => all.map((one) => one.id))`);
    check.ok("it is no part of what goes to an account", sent.join() === "test.addon", sent);
    await tv.js(`${STORE}.toggleDisabled(${JSON.stringify(key("both"))}, { silentSync: true }); 0`);
    await again();
    await see("hidden there, it is gone", (s) => s.rows.length === 2 && s.numbers);
    await tv.js(`${STORE}.toggleDisabled(${JSON.stringify(key("both"))}, { silentSync: true }); 0`);

    // Coming back, Nuvio shows the home as it was. What was changed in the settings is there all the same.
    await check.set({ statsWeek: false });
    await again();
    await see("other numbers are there when somebody comes back", (s) => /^Level 45  ·  21 days in a row$/.test(s.numbers));
    const HEAD = `document.querySelector(".home-modern-hero-meta-group-trailing")?.textContent ?? ""`;
    await check.set({ titlePosters: false, statsWeek: true });
    await again();
    await tv.until(`${HOME}.rows.some((row) => /nuvigo/.test(JSON.stringify(row).slice(0, 300)))`, 6, "our row");
    await tv.until(`!/known/.test(${HEAD})`, 6, "the line without it").then(() => check.ok("without the switch for it, a title says nothing of ours", true), async () => check.ok("without the switch for it, a title says nothing of ours", false, await tv.js(HEAD)));
    await check.set({ titlePosters: true });

    // Two rows, the other layouts, and services that do not answer.
    await check.set({ adviceBy: "each", statsStreak: false, statsWords: true, titleTime: true });
    for (const layout of ["classic", "grid", "modern"]) {
      await tv.js(`${shared("data/local/layoutPreferences")}.LayoutPreferences.set({ homeLayout: ${JSON.stringify(layout)} }); 0`);
      await again();
      const seen = await see(`${layout}: two rows and other numbers`, (s) => s.layout === layout && s.rows[0] === "At your level" && s.rows[1] === "Like what you have watched" && s.own[1] >= 5 && s.own[2] >= 5 && /^Level 45  ·  5\.4 h this week  ·  [\d,]+ words$/.test(s.numbers) && /^At your level(\s+from Nuvigo)?$/.test(s.first) && s.all === 1);
      check.ok(`${layout}: they do not touch the title`, seen.place?.[0] > 700 && seen.place[2] < 1900 && seen.place[1] >= seen.title[1] - 4 && seen.place[3] <= seen.title[3] + 4, [seen.place, seen.title]);
      await sleep(400);
      await tv.picture(`advice-${layout}`);
      if (layout !== "classic") continue;
      const below = await texts(`[data-row-key="${key("level")}"] .home-poster-subtitle`);
      check.ok("there it stands below the posters", below.length >= 5 && below.every((text) => /^\d+ % known$/.test(text)), below);
      const cut = await tv.js(`[...document.querySelectorAll(".home-poster-subtitle")].filter((n) => n.scrollWidth > n.clientWidth).map((n) => n.textContent)`);
      check.ok("where it has enough room", !cut.length, cut);
      await tv.js(`${HOME}.openCatalogSeeAllFromNode(document.querySelector('[data-row-key="${key("level")}"] [data-action="openCatalogSeeAll"]')); 0`);
      await tv.until(`document.querySelectorAll(".seeall-card").length > 20`, 6, "all of them").then(() => check.ok("all of them have a page", true), (e) => check.ok("all of them have a page", false, e.message));
      const all = await texts(".seeall-card-year");
      check.ok("which says the same below them", all.length > 20 && all.every((text) => SAID.test(text)), all.slice(0, 5));
      await sleep(400);
      await tv.picture("advice-all");
    }
    services.jitenDown = true;
    services.asked.length = 0;
    await again();
    await see("without the services everything stays", (s) => s.own[1] >= 5 && s.own[2] >= 5 && s.numbers);
    services.jitenDown = false;

    // Everything off, and another language.
    await check.set({ language: "de" });
    await again();
    await see("who learns German gets nothing of it", (s) => s.rows.length === 2 && !s.numbers);
    await check.set({ language: "ja" });
    await again();
    await see("and it comes back with Japanese", (s) => s.rows.length === 4 && s.numbers);
    await check.set({ trackKey: "", statsWords: false });
    await again();
    await see("with Jiten alone, the number on the home is that of the words", (s) => /^[\d,]+ words$/.test(s.numbers));
    await check.set({ adviceOn: false, homeStats: false, titleStats: false });
    await again();
    await see("switched off, it is gone", (s) => s.rows.length === 2 && !s.numbers);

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
