// The page of the study tools in the apps for phones, in a browser of a phone's size and with a stand-in for Kotlin.
//
//     node tests/mobile/page.mjs            CHROMIUM=PATH for another browser than the one of the TV check
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { DICTIONARIES } from "../tv/dictionaries.mjs";
import { Tv, sleep } from "../tv/tv.mjs";
import { CHROMIUM, LINES, ROOT, SHORTER } from "../tv/video.mjs";

const made = mkdtempSync(path.join(tmpdir(), "nuvigo-phone-"));
const pictures = path.join(ROOT, "target/mobile-check");
mkdirSync(pictures, { recursive: true });
const build = spawnSync("python3", [path.join(ROOT, "mobile/build.py"), "page", path.join(made, "page")], { encoding: "utf8" });
if (build.status) throw new Error(build.stderr);
for (const { id, zip } of DICTIONARIES) writeFileSync(path.join(made, `${id}.zip`), typeof zip === "function" ? zip() : zip);

let failed = 0;
const ok = (what, right, seen) => {
  if (!right) failed += 1;
  console.log(`${right ? "ok   " : "WRONG"} ${what}${right ? "" : `: ${JSON.stringify(seen)}`}`);
};
const KOTLIN = `window.said = []; window.last = {}; window.advice = null; window.cards = []; window.there = ["人"]; window.notes = [{ name: "Mine", fields: ["Expression", "Meaning", "Sentence"] }]; window.NuvigoApp = {
  tell(name, json) { const v = JSON.parse(json); if (name === "state") last = v; else if (name === "advice") window.advice = v; else said.push([name, v]); },
  ask(id, json) { const { address, headers } = JSON.parse(json); setTimeout(() => Nuvigo.asked(id, /made-up/.test(headers["x-api-key"] ?? headers["X-API-Key"] ?? headers["X-Api-Key"] ?? headers.Authorization ?? "") ? { status: 200, body: JSON.stringify(/anilist/.test(address) ? { data: { Viewer: { name: "Aki" } } } : /jiten/.test(address) ? { displayName: null } : { username: "Aki", user: { username: "Aki" } }) } : { status: 401, body: "{}" })); },
  anki(id, json) { const q = JSON.parse(json); cards.push(q); setTimeout(() => Nuvigo.answer(id, q.action === "state" ? { installed: true, allowed: true, decks: ["Mining"], notes: window.notes, tags: ["anime::Dr.Stone", "anime::Frieren", "drama::Hana"] } : q.action === "have" ? { have: q.texts.map((text) => there.includes(text)) } : { added: true })); },
};
window.asked = []; window.recording = () => null; {
  const { fetch } = window;
  window.fetch = async (address, options) => {
    const place = String(address).startsWith("/away?") ? decodeURIComponent(String(address).slice(6)) : String(address);
    if (!/^https:\\/\\/(assets\\.languagepod101|raw\\.githubusercontent|(commons|upload)\\.wikimedia)\\./.test(place)) return fetch(address, options);
    asked.push(place);
    const bytes = await recording(place);
    return new Response(bytes, { status: bytes ? 200 : 404 });
  };
}`;
// An iPhone has another way to talk to the app. `links` are those that it has to open.
const IPHONE = `${KOTLIN} window.links = []; { const { tell, ask } = NuvigoApp; delete window.NuvigoApp; window.webkit = { messageHandlers: { nuvigo: { postMessage([what, name, json]) { what === "tell" ? tell(name, json) : what === "ask" ? ask(Number(name), json) : links.push([Number(name), json]); } } } }; }`;
const SCREENS = { landscape: [851, 393], portrait: [393, 851] };

async function open(query, turn, before = KOTLIN, settings = undefined) {
  const [width, height] = SCREENS[turn];
  const tv = await Tv.open({ folder: path.join(made, "page"), chromium: CHROMIUM, files: {}, pictures, before, settings });
  await tv.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: true, screenWidth: width, screenHeight: height, screenOrientation: { type: turn === "portrait" ? "portraitPrimary" : "landscapePrimary", angle: turn === "portrait" ? 0 : 90 } });
  await tv.send("Emulation.setTouchEmulationEnabled", { enabled: true });
  await tv.send("Page.navigate", { url: `${tv.address}/index.html${query}` });
  await sleep(300);
  await tv.until("globalThis.NuvigoTV?.ready !== undefined && globalThis.Nuvigo?.touch", 10, "the study tools");
  await tv.until(`said.some(([name]) => name === "loaded")`, 5, "that it is loaded");
  return tv;
}
const state = (tv, test, seconds = 3) => tv.until(`(() => { const s = last; return ${test}; })()`, seconds, test).then(() => true, () => false);
const text = (tv, what) => tv.js(`document.querySelector(${JSON.stringify(what)})?.innerText ?? ""`);
/** A real tap, as the browser of a phone gets it. */
async function tap(tv, find) {
  const at = await tv.js(`(() => { const n = ${find}; if (!n) return null; n.scrollIntoView({ block: "center" }); const r = n.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  if (!at) throw new Error(`there is no ${find}`);
  await tv.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [at] });
  await tv.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await sleep(200);
}
/** The files of the dictionaries, as somebody picks them on the phone. */
async function pick(tv) {
  const { root } = await tv.send("DOM.getDocument");
  const { nodeId } = await tv.send("DOM.querySelector", { nodeId: root.nodeId, selector: "input[type=file]" });
  await tv.send("DOM.setFileInputFiles", { nodeId, files: DICTIONARIES.map(({ id }) => path.join(made, `${id}.zip`)) });
  await tv.until(`NuvigoTV.dictionaries.length === ${DICTIONARIES.length}`, 30, "the dictionaries");
}
const VIDEO = { id: "tt0000001:1:1", show: "tt0000001", title: "Frieren: Beyond Journey's End", film: false, season: 1, episode: 1, length: 1440, end: null, sound: "ja" };
/** The page over a video, with dictionaries and cards. Places are parts of the picture. */
async function player(turn, before) {
  const tv = await open("", turn, before);
  await tv.js(`document.body.style.background = "#33414e"; Nuvigo.look({ size: ${turn === "portrait" ? 0.026 : 0.07}, bottom: 0.09, color: "#ffffff", bold: false }); Nuvigo.clock(60000, true); Nuvigo.video(${JSON.stringify(VIDEO)}); 0`);
  await pick(tv);
  await tv.js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiTag", "anime::{show}"); 0`);
  const touch = async (kind, [x, y]) => {
    await tv.js(`Nuvigo.touch(${JSON.stringify(kind)}, ${x}, ${y}); 0`);
    await sleep(80);
  };
  const box = (find) => tv.js(`(() => { const r = ${find}?.getBoundingClientRect(); return r && { left: r.left / innerWidth, right: r.right / innerWidth, top: r.top / innerHeight, bottom: r.bottom / innerHeight }; })()`);
  const middle = async (find) => (({ left, right, top, bottom }) => [(left + right) / 2, (top + bottom) / 2])(await box(find));
  return {
    tv, touch, box, middle,
    press: async (place) => (await touch("down", place), await touch("up", place), await sleep(150)),
    /** A quick movement, as a finger makes it: `steps` of a hundredth of a second. */
    swipe: (from, to, steps = 6) => tv.js(`(async () => { const at = (i) => [${from[0]} + ${to[0] - from[0]} * i, ${from[1]} + ${to[1] - from[1]} * i]; Nuvigo.touch("down", ...at(0)); for (let i = 1; i <= ${steps}; i++) { await new Promise((done) => setTimeout(done, 10)); Nuvigo.touch("move", ...at(i / ${steps})); } Nuvigo.touch("up", ...at(1)); })()`),
    /** Shows another line, and waits until its words can be opened. */
    async line(text) {
      await tv.js(`NuvigoTV.close(); Nuvigo.line(${JSON.stringify(text)}); 0`);
      await tv.until("last.words && last.zones.length === 1", 5, "the words of the line");
    },
    /** Where a piece of the line is. */
    spot: (text) => tv.js(`(() => { const node = document.querySelector("#playerHtmlSubtitles .player-html-subtitle-glyphs").firstChild; const at = node.data.indexOf(${JSON.stringify(text)}); const range = document.createRange(); range.setStart(node, at); range.setEnd(node, at + 1); const r = range.getBoundingClientRect(); return [(r.left + r.right) / 2 / innerWidth, (r.top + r.bottom) / 2 / innerHeight]; })()`),
    words: () => tv.js(`[...document.querySelectorAll(".entry .expression")].map((node) => node.textContent).join(" ")`),
  };
}
const POPUP = `document.querySelector(".nuvigo-popup")`;
/** A button beside a word, by what it does. */
const tool = (name, entry = 0) => `document.querySelectorAll(".entry")[${entry}]?.querySelector(".tool[data-do=${name}]")`;
const tools = (tv) => tv.js(`[...document.querySelector(".entry .tools").children].filter((node) => getComputedStyle(node).visibility === "visible").map((node) => node.dataset.do).join(" ")`);
const TOAST = ".nuvigo-popup .nuvigo-toast";
const LINE = `document.querySelector(".nuvigo-line .player-html-subtitle-glyphs")`;
const row = (title) => `[...document.querySelectorAll(".nuvigo-row")].find((r) => r.querySelector("b").textContent === ${JSON.stringify(title)})`;

const parts = {
  /** Somebody who has just installed it learns nothing yet, and has Nuvio as it is. */
  async none() {
    let tv = await open("", "landscape", KOTLIN, null);
    try {
      const told = (await tv.js("said")).filter(([name]) => name === "language");
      ok("at the first start no language is learned, and Nuvio hears it", JSON.stringify(told) === '[["language",{"before":"none","now":"none"}]]', told);
      await tv.js(`Nuvigo.look({ size: 0.07, bottom: 0.09, color: "#ffffff", bold: false }); Nuvigo.clock(60000, true); Nuvigo.video(${JSON.stringify(VIDEO)}); Nuvigo.line(${JSON.stringify(LINES[0])}); 0`);
      await sleep(900);
      ok("a line has nothing to tap", await tv.js("!last.words && !last.open && !last.zones?.length"), await tv.js("last"));
      ok("and nothing is loaded", await tv.js(`!NuvigoTV.dictionary && !performance.getEntriesByType("resource").some((r) => /forms-/.test(r.name))`));
      await tv.close();
      tv = await open("?page=main", "portrait", KOTLIN, null);
      await tv.js(`Nuvigo.safe(0.04); Nuvigo.settings("main"); 0`);
      await state(tv, "s.open");
      const few = await text(tv, ".nuvigo-panel");
      ok("the settings have the language and tracking", /Language you learn[^]*Tracking[^]*AniList/.test(few) && !/Dictionaries|Anki\b|Second|NihongoTracker|Recommend|Buttons/.test(few), few);
      await tv.picture("none");
      const list = `${row("Language you learn")}.querySelector("select")`;
      await tv.js(`{ const s = ${list}; s.value = '"ja"'; s.onchange(); } 0`);
      ok("with a language they are all there at once", (await tv.until(`/Dictionaries/.test(document.querySelector(".nuvigo-panel").innerText)`, 3, "the rest of the settings").then(() => true, () => false)));
      ok("nothing went wrong", !tv.problems.length, tv.problems);
    } finally {
      await tv.close();
    }
  },

  async settings() {
    const tv = await open("?page=main", "portrait");
    try {
      await tv.js(`Nuvigo.safe(0.04); Nuvigo.settings("main"); 0`);
      ok("the settings open", (await state(tv, "s.open")) && /Study tools/.test(await text(tv, ".nuvigo-panel")));
      ok("nothing in them is about a remote or a TV", !/remote|\bTV\b|Pointer/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      ok("texts have a size to read", (await tv.js(`parseFloat(getComputedStyle(document.querySelector(".nuvigo-row b")).fontSize) * visualViewport.scale`)) >= 14, await tv.js("[innerWidth, visualViewport.scale]"));
      await tv.picture("settings");
      const pause = await tv.js("NuvigoTV.settings.pause");
      await tap(tv, row("Pause the video"));
      ok("a tap changes a switch", (await tv.js("NuvigoTV.settings.pause")) === !pause);
      await tap(tv, row("Pause the video"));
      const list = `${row("Language you learn")}.querySelector("select")`;
      ok("a list of values is the phone's own", (await tv.js(`${list}.options.length`)) === 7);
      await tv.js(`{ const s = ${list}; s.value = '"de"'; s.onchange(); } 0`);
      ok("and changes the setting", (await tv.js("NuvigoTV.settings.language")) === "de");
      await tv.js(`{ const s = ${list}; s.value = '"ja"'; s.onchange(); } 0`);
      await tap(tv, row("Dictionaries"));
      ok("the page of the dictionaries opens", /There are no dictionaries/.test(await text(tv, ".nuvigo-panel")));
      await tv.picture("dictionaries");

      const { root } = await tv.send("DOM.getDocument");
      const { nodeId } = await tv.send("DOM.querySelector", { nodeId: root.nodeId, selector: "input[type=file]" });
      await tv.send("DOM.setFileInputFiles", { nodeId, files: [path.join(made, `${DICTIONARIES[0].id}.zip`), path.join(ROOT, "Cargo.toml")] });
      await tv.until(`NuvigoTV.dictionaries.length === 1 && NuvigoTV.coming.length === 1 && NuvigoTV.coming[0].problem`, 20, "the files");
      ok("files of the phone are added, and a wrong one says so", /JMdict/.test(await text(tv, ".nuvigo-panel")) && /Cargo\.toml/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tap(tv, row(await tv.js("NuvigoTV.dictionaries[0].id")));
      await tap(tv, row("Delete"));
      ok("deleting asks once more", /Tap again/.test(await text(tv, ".nuvigo-panel")));
      await tap(tv, `document.querySelector(".nuvigo-panel h2")`);
      ok("the title leads back", /Add dictionaries/.test(await text(tv, ".nuvigo-panel")));
      await tap(tv, `document.querySelector(".nuvigo-panel h2")`);

      // The video before this has told which show it is. This window has none.
      await tv.js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiShow", "Dr. STONE"); NuvigoTV.redraw(); 0`);
      await tv.until(row("Tag"), 3, "the rows for Anki");
      const tag = `${row("Tag")}.querySelector("select")`;
      ok("the tag of cards is a list, with the tags that Anki has", (await tv.js(`[...${tag}.options].map((o) => o.text).join(" ")`)) === "nuvigo anime::{show} drama::{show} nuvigo::{show} {show} Write another one…", await tv.js(`${tag}?.innerText`));
      await tv.js(`{ const s = ${tag}; s.value = '"anime::{show}"'; s.onchange(); } 0`);
      ok("and says what the last show gets", /“Dr\. STONE” gets anime::Dr\.Stone\. Tap for another name/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tap(tv, row("Name of this show"));
      await sleep(500);
      ok("a tap lists other names, where they can be seen", await tv.js(`(({ top, bottom }) => top > 0 && bottom <= innerHeight)(${row("Frieren")}.getBoundingClientRect())`), await tv.js(`${row("Frieren")}?.getBoundingClientRect().bottom`));
      await tv.picture("tag-names");
      await tap(tv, row("Dr._STONE"));
      ok("and one of them is taken", /gets anime::Dr\._STONE\./.test(await text(tv, ".nuvigo-panel")) && !(await tv.js(`Boolean(${row("Frieren")})`)), await text(tv, ".nuvigo-panel"));
      await tv.picture("tag");
      ok("these rows are not about a remote either", !/remote|\bTV\b|\bOK\b/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tv.js(`NuvigoTV.set("anki", false); 0`);

      await tv.js(`said.length = 0; Nuvigo.key(10009, true, false); Nuvigo.key(10009, false, false); 0`);
      ok("Back closes the first page", await state(tv, "!s.open"));
      await tv.js(`Nuvigo.settings("tracking"); 0`);
      await tap(tv, row("Connect NihongoTracker"));
      await tv.js(`document.querySelector(".nuvigo-form input").value = "wrong-key-1234"; 0`);
      await tap(tv, `document.querySelector(".nuvigo-form [data-do=send]")`);
      await sleep(300);
      ok("a wrong key is told", /does not accept/.test(await text(tv, ".nuvigo-form")), await text(tv, ".nuvigo-form"));
      await tv.picture("key");
      await tv.js(`document.querySelector(".nuvigo-form input").value = "made-up-key-1234"; 0`);
      await tap(tv, `document.querySelector(".nuvigo-form [data-do=send]")`);
      await tv.until(`!document.querySelector(".nuvigo-form")`, 4, "the form to close");
      ok("the right one connects", (await tv.js("NuvigoTV.settings.trackKey")) === "made-up-key-1234" && /Connected as Aki/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tv.picture("tracking");
      await tv.js(`Nuvigo.key(10009, true, false); said.length = 0; 0`);
      await state(tv, "!s.open");
      await tv.js(`Nuvigo.settings("anilist"); 0`);
      ok("one press on AniList opens the browser", JSON.stringify(await tv.js(`said.filter(([n]) => n === "open")`)) === '[["open","https://delfostdev.github.io/nuvigo/anilist/#to=app"]]', await tv.js("said"));
      await tv.js(`Nuvigo.anilist("made-up-token"); 0`);
      await tv.until(`!document.querySelector(".nuvigo-form")`, 4, "the form to close");
      ok("and its answer connects", (await tv.js("NuvigoTV.settings.trackToken")) === "made-up-token");
      await tv.js(`NuvigoTV.set("trackToken", ""); said.length = 0; Nuvigo.anilist("made-up-token"); 0`);
      await sleep(400);
      const seen = await tv.js("said");
      ok("also when the app was ended in between", (await tv.js("NuvigoTV.settings.trackToken")) === "made-up-token" && !seen.some(([n]) => n === "open"), seen);

      // Recommendations and stats, which Kotlin makes for Nuvio's own pages
      await tv.js(`Nuvigo.key(10009, true, false); Nuvigo.settings("advice"); 0`);
      await sleep(300);
      ok("recommendations and stats are off, also with accounts, and Kotlin gets no key", !(await tv.js(`["adviceOn", "homeStats", "titleStats"].some((key) => NuvigoTV.settings[key])`)) && JSON.stringify(await tv.js("advice")) === "{}", await tv.js("advice"));
      await tv.picture("advice-off");
      await tap(tv, row("Recommend what to watch"));
      await tap(tv, row("On the home"));
      await tap(tv, row("For each title"));
      const wished = (await tv.until(`advice.own?.title.on && advice`, 3, "that Kotlin hears of it").catch(() => null)) ?? {};
      ok("switched on, Kotlin hears the names of the rows and what is wanted", JSON.stringify(wished.rows) === '[{"id":"both","name":"Recommended for you"},{"id":"level","name":"For your level"}]' && wished.own.numbers.on && wished.own.title.posters && wished.own.keys.nihongotracker === "made-up-key-1234", wished);
      ok("nothing there is about a remote or a TV either", !/remote|\bTV\b|\bOK\b/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tap(tv, row("Connect Jiten"));
      ok("the key of Jiten comes from its own page", (await tv.js(`document.querySelector(".nuvigo-form a").href`)) === "https://jiten.moe/settings", await text(tv, ".nuvigo-form"));
      await tv.js(`document.querySelector(".nuvigo-form input").value = "made-up-key-5678"; 0`);
      await tap(tv, `document.querySelector(".nuvigo-form [data-do=send]")`);
      await tv.until(`!document.querySelector(".nuvigo-form")`, 4, "the form to close");
      await tv.until(`/Jiten: Connected/.test(document.querySelector(".nuvigo-panel").innerText)`, 3, "that it is connected").catch(() => {});
      ok("and connects it", (await tv.js("NuvigoTV.settings.jitenKey")) === "made-up-key-5678" && /Jiten: Connected\n/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tv.js(`document.querySelector(".nuvigo-panel").scrollTop = 0; 0`);
      await tv.picture("advice-on");
      await tap(tv, row("Rows on the home"));
      const listed = await text(tv, ".nuvigo-panel");
      ok("there is a row for each difficulty", ["For your level", "Beginner Japanese", "Easy Japanese", "Average Japanese", "Hard Japanese", "Expert Japanese"].every((name) => listed.includes(name)), listed);
      await tv.picture("advice-rows");
      await tv.js(`Nuvigo.key(10009, true, false); 0`);
      await sleep(150);
      await tap(tv, row("Kinds"));
      ok("the kinds of titles have a page", /Anime/.test(await text(tv, ".nuvigo-panel")) && /Dramas/.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tv.js(`for (const key of ["adviceOn", "homeStats", "titleStats"]) NuvigoTV.set(key, false); 0`);
      ok("switched off, Kotlin forgets all of it", await tv.until(`JSON.stringify(advice) === "{}"`, 3, "that").then(() => true, () => false), await tv.js("advice"));
      ok("nothing went wrong in the scripts", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems"));
    } finally {
      await tv.close();
    }
  },

  async popup() {
    const { tv, touch, press, swipe, line, spot, box, middle, words } = await player("landscape");
    try {
      await line(LINES[0]);
      await press(await spot("困"));
      const first = await box(POPUP);
      const below = await box(LINE);
      ok("the popup is in the middle, at the other end of the picture", Math.abs(first.left + first.right - 1) < 0.01 && first.top < 0.05, first);
      ok("and the line stays free", first.bottom < below.top, [first, below]);
      ok("this word is not in Anki", !(await tv.js(`${tool("card")}.dataset.now`)));
      const labels = await tv.js(`[...document.querySelectorAll(".entry:first-child .chips .chip")].map((n) => [n.textContent, n.getBoundingClientRect().height])`);
      ok("its labels have one height, the accent too", labels.length === 4 && labels.every(([, height]) => Math.abs(height - labels[0][1]) < 0.1), labels);
      const accent = await tv.js(`[...document.querySelectorAll(".pitch i")].map((n) => n.textContent + (n.matches(".high") ? "+" : "") + (n.matches(".drop") ? "!" : "")).join(" ")`);
      ok("which has a line over the high part, up to the fall", accent === "こ ま+! る こ+! ま る こ ま+! る こ ま+ る+", accent);
      ok("each dictionary for the accent has a label with its name", labels.slice(2).map(([text]) => text).join() === "Accents こまる 2,Accents B こまる 1 こまる 2 こまる 0", labels);
      await press(await spot("人"));
      await tv.until(`${tool("card")}.dataset.now === "known"`, 3, "that the word is known").catch(() => {});
      ok("one that Anki has shows it", (await tv.js(`${tool("card")}.dataset.now`)) === "known" && (await words()).startsWith("人"), await words());
      ok("the buttons stay in one place", (await box(POPUP)).top === first.top);

      await line(SHORTER[0]);
      await press(await spot("存"));
      ok("every word that was found is an entry", (await words()) === "存分に 存分" && (await tv.js(`document.querySelectorAll(".entry .tool[data-do=card]").length`)) === 2, await words());
      ok("with everything that the dictionaries say", (await tv.js(`[...document.querySelectorAll(".entry")].map((node) => node.querySelectorAll(".definition").length).join(" ")`)) === "1 2");
      await press(await middle(tool("card", 1)));
      await sleep(200);
      const card = await tv.js(`cards.findLast((q) => q.action === "add").fields`);
      ok("a card can be of the shorter one, and marks only that", card.Word === "存分" && card.Sentence === "<b>存分</b>に食べる", card);
      const told = await box(`document.querySelector(${JSON.stringify(TOAST)})`);
      const around = await box(POPUP);
      ok("what became of it is told at the lower end of the popup", /^存分 is in Anki now/.test(await text(tv, TOAST)) && told.bottom < around.bottom && told.top > (around.top + around.bottom) / 2, [told, around, await text(tv, TOAST)]);
      await tv.picture("shorter");

      // A word in a definition takes the place of the other one, with a way back
      const letter = (text) => tv.js(`(() => { for (const li of document.querySelectorAll(".gloss li")) { const node = [...li.childNodes].find((n) => n.nodeType === 3 && n.data.includes(${JSON.stringify(text)})); if (!node) continue; const range = document.createRange(); range.setStart(node, node.data.indexOf(${JSON.stringify(text)})); range.setEnd(node, range.startOffset + 1); const r = range.getBoundingClientRect(); return [(r.left + r.right) / 2 / innerWidth, (r.top + r.bottom) / 2 / innerHeight]; } })()`);
      const way = () => text(tv, ".nuvigo-way");
      await line(LINES[1]);
      await press(await spot("形"));
      const whole = await words();
      await press(await letter("人"));
      ok("a word in a definition opens in the same popup", (await words()).startsWith("人") && (await way()).trim() === "形見 › 人", [whole, await words(), await way()]);
      await tv.picture("inside");
      const head = await box(`document.querySelector(".nuvigo-way")`);
      ok("below the way back to the first", (await box(`document.querySelector(".entry .expression")`)).top >= head.bottom && (await box(`document.querySelector("[data-do=back]")`)).bottom - head.top > 0.08, head);
      const sentence = () => tv.js(`(async () => { const all = NuvigoTV.state.line.text; const mark = document.querySelector(".nuvigo-popup .expression").textContent; const { fields } = await NuvigoTV.draft(NuvigoTV.popup.views()[0]); return [all, mark, fields.Sentence]; })()`);
      const [all, , on] = await sentence();
      ok("its card has the line, with nothing marked that is not there", on === all, on);
      await press(await middle(`document.querySelector("[data-do=back]")`));
      ok("the arrow leads back", (await words()) === whole && !(await way()), [await words(), await way()]);
      await press(await letter("人"));
      await tv.js("Nuvigo.key(10009, true, false); Nuvigo.key(10009, false, false); 0");
      ok("and so does Back", (await words()) === whole && (await tv.js("NuvigoTV.state.open")), await words());
      await tv.js("Nuvigo.key(10009, true, false); Nuvigo.key(10009, false, false); 0");
      ok("once more closes it", await state(tv, "!s.open"));
      await line(LINES[0]);
      await press(await spot("助"));
      const english = await letter("help").catch(() => null);
      if (english) await press(english);
      ok("English in a definition is no word of Japanese", !(await way()), await way());
      await line(SHORTER[0]);

      // The finger in it
      await tv.js(`NuvigoTV.close(); NuvigoTV.set("size", "large"); 0`);
      await press(await spot("存"));
      const scrolled = () => tv.js("NuvigoTV.state.scroll");
      const most = await tv.js("NuvigoTV.state.most * (1 / innerHeight)");
      ok("a long text starts at its top, with a bar beside it", most > 0.1 && !(await scrolled()) && (await tv.js(`!document.querySelector(".nuvigo-bar").hidden`)), most);
      await touch("down", [0.4, 0.5]);
      await touch("move", [0.4, 0.45]);
      await touch("move", [0.4, 0.4]);
      ok("it goes with the finger", Math.abs((await scrolled()) - 0.1 * (await tv.js("innerHeight"))) < 1, await scrolled());
      await touch("move", [0.4, 0.5]);
      await touch("up", [0.4, 0.5]);
      ok("in both directions", (await scrolled()) === 0, await scrolled());
      await swipe([0.4, 0.5], [0.4, 0.44]);
      const let_go = await scrolled();
      await sleep(400);
      ok("and rolls on after a quick movement", (await scrolled()) > let_go + 5, [let_go, await scrolled()]);
      await tv.js("NuvigoTV.scroll(-1, 9999); 0");
      const tall = await tv.js("NuvigoTV.state.most");
      await press(await middle(`document.querySelector(".head")`));
      ok("a tap on the name of a dictionary folds it", (await tv.js(`document.querySelectorAll(".definition.folded").length`)) === 1 && (await tv.js("NuvigoTV.state.most")) < tall, [tall, await tv.js("NuvigoTV.state.most")]);
      await tv.picture("folded");
      await press(await middle(`document.querySelector(".head")`));
      ok("and another one opens it", (await tv.js("NuvigoTV.state.most")) === tall);
      await touch("down", [0.4, 0.3]);
      await touch("move", [0.45, 0.3]);
      await touch("up", [0.45, 0.3]);
      ok("a short way to the side changes nothing", (await tv.js("NuvigoTV.state.open")) && Math.abs((await box(POPUP)).left - first.left) < 0.001, await box(POPUP));
      await swipe([0.4, 0.3], [0.7, 0.32]);
      ok("a long one puts it away", await state(tv, "!s.open"));
      await line(LINES[3]);
      await press(await spot("食"));
      ok("a word opens it again", await state(tv, "s.open"));
      await touch("down", [0.4, 0.3]);
      await touch("up", [0.7, 0.32]);
      ok("a long one also counts when a busy phone only says where it ends", await state(tv, "!s.open"));
      await tv.js(`NuvigoTV.set("size", "medium"); 0`);

      // A second subtitle is at the top
      await tv.js(`NuvigoTV.set("second", true); Nuvigo.tracks("one", ${JSON.stringify([{ id: "inside 1", source: "file", language: "ja", title: "", forced: false, selected: true }, { id: "inside 2", source: "file", language: "en", title: "", forced: false, selected: false }])}); Nuvigo.second("I could not eat, so I am hungry"); 0`);
      await line(LINES[3]);
      await press(await spot("食"));
      const other = await box(`document.querySelector(".nuvigo-second .player-html-subtitle-glyphs")`);
      const lower = await box(POPUP);
      ok("a second subtitle at the top stays free, too", other && other.top < 0.2 && lower.top > other.bottom && lower.bottom < (await box(LINE)).top, [other, lower]);
      await tv.picture("two");
      await tv.js(`NuvigoTV.close(); NuvigoTV.set("second", false); 0`);

      // A line that is hidden until somebody opens its words
      await line("困る");
      const short = await tv.js("last.zones[0]");
      await tv.js(`NuvigoTV.set("showMain", "words"); 0`);
      ok("a hidden line has a wide place for a finger", (await state(tv, "s.away && s.zones.length === 1 && s.zones[0][0] <= 0.15 && s.zones[0][2] >= 0.85")) && short[0] > 0.3, [short, await tv.js("last")]);
      await tv.js(`Nuvigo.line(""); 0`);
      await sleep(300);
      ok("also when it has just gone", await tv.js("last.zones.length === 1 && last.zones[0][2] >= 0.85"), await tv.js("last"));
      await press([0.25, (short[1] + short[3]) / 2]);
      ok("a tap there brings it up, with the popup", (await state(tv, "s.choosing && !s.away")) && (await tv.js(`(() => { const n = document.querySelector(".nuvigo-word.on"); return n.textContent + getComputedStyle(n).visibility; })()`)) === "困るvisible", await tv.js("last"));
      await tv.picture("hidden");
      await tv.js(`NuvigoTV.close(); NuvigoTV.set("showMain", "always"); 0`);

      // The video goes on, and the next line needs the place of this one
      await tv.js(`NuvigoTV.set("pause", false); 0`);
      await line(LINES[0]);
      await press(await spot("困"));
      const before = await box(LINE);
      await tv.js(`Nuvigo.line(${JSON.stringify(LINES[1])}); 0`);
      await sleep(400);
      const [lifted, now] = [await box(LINE), await box(POPUP)];
      ok("it makes room for the line when that goes up", lifted.top < before.top - 0.05 && now.bottom < lifted.top && now.top === first.top, [before, lifted, now]);
      await tv.picture("next-line");
      ok("nothing went wrong in the scripts", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems"));
    } finally {
      await tv.close();
    }
  },

  async buttons() {
    const { tv, press, line, spot, middle } = await player("landscape");
    const now = (name) => tv.js(`${tool(name)}.dataset.now ?? ""`);
    const heard = (name) => tv.js(`said.filter(([n]) => n === ${JSON.stringify(name)}).map(([, value]) => value)`);
    const does = async (name, entry) => press(await middle(tool(name, entry)));
    try {
      await tv.js(`NuvigoTV.set("ankiDeck", "Mining"); NuvigoTV.set("ankiNote", "Mine"); 0`);
      await line(LINES[0]);
      await press(await spot("困"));
      ok("a word has the buttons of the computer version and those of jidoujisho", (await tools(tv)) === "edit kana card hear copy share", await tools(tv));
      const sizes = await tv.js(`[...document.querySelector(".entry .tools").children].map((node) => { const r = node.getBoundingClientRect(); return [r.left, r.right, r.height].map((n) => (n * ${SCREENS.landscape[0]}) / innerWidth); })`);
      ok("each is large enough for a finger, and none lies over another", sizes.every(([left, right, height], i) => right - left >= 44 && height >= 44 && (!i || left >= sizes[i - 1][1] - 0.1)), sizes);
      ok("they are plain signs without a box", (await tv.js(`[...document.querySelectorAll(".entry .tool")].every((node) => getComputedStyle(node).backgroundColor === "rgba(0, 0, 0, 0)" && getComputedStyle(node).borderTopWidth === "0px")`)));
      await tv.picture("buttons");

      // The recording
      await does("hear");
      await tv.until(`document.querySelector(${JSON.stringify(TOAST)})`, 5, "a message").catch(() => {});
      const places = await tv.js("asked.map((place) => new URL(place).host)");
      ok("without a recording it says so, after asking everywhere", /There is no recording of 困る/.test(await text(tv, TOAST)) && places.join() === "assets.languagepod101.com,raw.githubusercontent.com,commons.wikimedia.org" && (await now("hear")) === "", [await text(tv, TOAST), places]);
      const wanted = new URL(await tv.js("asked[0]")).searchParams;
      ok("it is asked for by word and reading", wanted.get("kanji") === "困る" && wanted.get("kana") === "こまる", [...wanted]);
      await tv.js(`asked.length = 0; recording = (place) => new Uint8Array(/languagepod101/.test(place) ? 52288 : 4000).fill(7); 0`);
      await does("hear");
      await tv.until(`said.some(([name]) => name === "hear")`, 5, "the recording").catch(() => {});
      const [sound] = await heard("hear");
      ok("the one that says that there is none is not played, but the next one", sound && Buffer.from(sound, "base64").length === 4000 && (await tv.js("asked.length")) === 2 && (await now("hear")) === "busy", await tv.js("asked"));
      await tv.js(`Nuvigo.heard(500); 0`);
      ok("the speaker shows that it sounds", (await now("hear")) === "on");
      await sleep(600);
      ok("until it ends", (await now("hear")) === "");
      await does("hear");
      ok("it is fetched only once", (await heard("hear")).length === 2 && (await tv.js("asked.length")) === 2, await tv.js("asked"));
      await tv.js(`Nuvigo.heard(0); 0`);
      ok("a phone that cannot play it says so", /cannot play/.test(await text(tv, TOAST)) && (await now("hear")) === "", await text(tv, TOAST));
      await tv.js(`recording = () => new Promise((done) => (window.give = () => done(new Uint8Array(4000)))); 0`);
      await press(await spot("人"));
      await does("hear");
      await press(await spot("困"));
      await tv.js(`document.querySelector(${JSON.stringify(TOAST)})?.remove(); give(); 0`);
      await sleep(200);
      ok("one that comes when another word is open is not played, and nothing is said about it", (await heard("hear")).length === 2 && (await text(tv, TOAST)) === "" && (await now("hear")) === "", [(await heard("hear")).length, await text(tv, TOAST), await now("hear")]);

      // Copying and sharing
      await does("copy");
      ok("the word is copied", (await heard("copy")).join() === "困る" && (await now("copy")) === "done", await heard("copy"));
      await does("share");
      const [{ text: shared, x, y } = {}] = await heard("share");
      ok("and shared with its reading, its meanings and the line", /^困る \(こまる\)\n• to be troubled; .*\n[\s\S]*\n\n困っている人を見ると、助けたくなるんだ。$/.test(shared) && x > 0.5 && y < 0.3, [shared, x, y]);

      // The card
      await does("kana");
      ok("あ stays marked", (await now("kana")) === "on");
      await does("card");
      await sleep(250);
      const card = await tv.js(`cards.findLast((q) => q.action === "add").fields`);
      ok("and the card has the word in kana", card.Expression === "こまる" && /<b>困っている<\/b>/.test(card.Sentence) && (await now("card")) === "known", card);
      ok("a word that Anki has is not changed before", (await tools(tv)) === "kana card hear copy share", await tools(tv));
      await does("card");
      ok("somebody who taps twice stays here", !(await tv.js(`cards.some((q) => q.action === "show")`)));
      await does("kana");
      ok("without あ it is another card, which is not there yet", (await now("card")) === "" && (await tools(tv)).startsWith("edit"), await now("card"));
      await does("kana");
      await sleep(1500);
      await does("card");
      const shows = await tv.js(`cards.findLast((q) => q.action === "show")?.search`);
      ok("later the same button shows the card in Anki", shows === '"note:Mine" "Expression:こまる"', shows);
      await does("kana");

      // Changing it first, in the window of the settings
      await tv.js(`notes[0].fields.push("ExpressionAudio", "Hint", "MiscInfo"); NuvigoTV.lookAtAnki().then(() => (window.looked = true)); 0`);
      await tv.until("window.looked", 3, "the other note type");
      await does("edit");
      await tv.until(`said.some(([name]) => name === "card")`, 5, "the card").catch(() => {});
      const [draft] = await heard("card");
      ok("the pencil hands the card over", draft?.fields.Expression === "困る" && draft.fields.MiscInfo === "Frieren: Beyond Journey's End S1E1" && draft.sound?.field === "ExpressionAudio" && draft.tag === "anime::Frieren" && draft.deck === "Mining" && (await now("edit")) === "", draft && { ...draft, sound: draft.sound?.field });
      const window = await open("?page=main", "portrait");
      try {
        await window.js(`NuvigoTV.set("ankiTag", "anime::{show}"); Nuvigo.card(${JSON.stringify(draft)}); 0`);
        ok("a page has all of its texts", (await state(window, "s.open")) && /困る[\s\S]*to be troubled[\s\S]*助けたくなるんだ[\s\S]*Recording/.test(await text(window, ".nuvigo-draft")), await text(window, ".nuvigo-draft"));
        await window.picture("draft");
        await tap(window, `document.querySelector(".nuvigo-draft [data-do=hear]")`);
        ok("the recording can be heard there", (await window.js(`said.findLast(([name]) => name === "hear")?.[1]`)) === draft.sound.data);
        ok("empty fields wait behind a button", !/Hint/.test(await text(window, ".nuvigo-draft")));
        await tap(window, `document.querySelector(".nuvigo-draft [data-do=more]")`);
        ok("which shows them", /Hint/.test(await text(window, ".nuvigo-draft")));
        await tap(window, `document.querySelectorAll(".nuvigo-draft li [data-do=off]")[1]`);
        await tap(window, `document.querySelector('.nuvigo-draft [data-field="Hint"]')`);
        await window.send("Input.insertText", { text: "a hint & more" });
        // The keyboard comes up in steps, for a text in the middle and for the last one.
        for (const [name, what] of [["a text", `[data-field="Hint"]`], ["the tag", "input"]]) {
          await tap(window, `document.querySelector('.nuvigo-draft ${what}')`);
          const [width, height] = SCREENS.portrait;
          const size = (part) => window.send("Emulation.setDeviceMetricsOverride", { width, height: Math.round(height * part), deviceScaleFactor: 2, mobile: true, screenWidth: width, screenHeight: height });
          for (const part of [0.95, 0.8, 0.6, 0.42]) await size(part), await sleep(60);
          await sleep(200);
          const place = await window.js(`(({ top, bottom }) => [top - document.querySelector(".nuvigo-draft header").getBoundingClientRect().bottom, bottom, innerHeight].map(Math.round))(document.querySelector('.nuvigo-draft ${what}').getBoundingClientRect())`);
          ok(`${name} stays above the keyboard`, place[0] >= 0 && place[1] <= place[2], place);
          await window.picture(`draft-keyboard-${what === "input" ? "tag" : "text"}`);
          await size(1);
          await sleep(100);
        }
        await window.js(`document.querySelector(".nuvigo-draft input").value = "drama::Hana drama"; 0`);
        await window.js(`document.querySelector('.nuvigo-draft [data-field="Expression"]').textContent = ""; 0`);
        await tap(window, `document.querySelector(".nuvigo-draft [data-do=add]")`);
        ok("a card needs its first text", /Expression is what Anki knows a card by/.test(await text(window, ".nuvigo-draft output")) && !(await window.js(`cards.some((q) => q.action === "add")`)));
        await window.js(`document.querySelector('.nuvigo-draft [data-field="Expression"]').textContent = "困る"; 0`);
        await tap(window, `document.querySelector(".nuvigo-draft [data-do=add]")`);
        await window.until(`said.some(([name]) => name === "made")`, 3, "the end").catch(() => {});
        const own = await window.js(`cards.findLast((q) => q.action === "add")`);
        const lists = [draft, own ?? { fields: { Meaning: "" } }].map(({ fields }) => fields.Meaning.match(/<li>/g)?.length);
        ok("the card has the changed texts", own?.fields.Hint === "a hint &amp; more" && own.tag === "drama::Hana_drama" && lists[0] - lists[1] === 1 && !/span|button|contenteditable/.test(own.fields.Meaning) && own.fields.Sentence === draft.fields.Sentence && own.sound?.data === draft.sound.data, own);
        const said = await window.js(`said.findLast(([name]) => name === "made")?.[1]`);
        ok("then the page is gone", (await state(window, "!s.open")) && !(await window.js(`Boolean(document.querySelector(".nuvigo-draft"))`)) && /^困る is in Anki now/.test(said?.text), said);
        await tv.js(`Nuvigo.made(${JSON.stringify(said)}); 0`);
        ok("and the popup knows it", (await now("card")) === "known" && /^困る is in Anki now · drama::Hana_drama$/.test(await text(tv, TOAST)), await text(tv, TOAST));

        await window.js(`said.length = cards.length = 0; Nuvigo.card(${JSON.stringify(draft)}); 0`);
        await tap(window, `document.querySelector(".nuvigo-draft .sound [data-do=off]")`);
        await tap(window, `document.querySelector(".nuvigo-draft [data-do=add]")`);
        await window.until(`said.some(([name]) => name === "made")`, 3, "the end").catch(() => {});
        ok("a card can do without the recording", (await window.js(`cards.findLast((q) => q.action === "add")?.sound`)) === null);
        await window.js(`said.length = cards.length = 0; Nuvigo.card(${JSON.stringify(draft)}); Nuvigo.key(10009, true, false); 0`);
        ok("Back leaves without a card", JSON.stringify(await window.js(`said.filter(([name]) => name === "made")`)) === '[["made",null]]' && !(await window.js("cards.length")) && (await state(window, "!s.open")));
        ok("nothing went wrong in its scripts", !(await window.js("NuvigoTV.problems ?? []")).length, await window.js("NuvigoTV.problems"));
      } finally {
        await window.close();
      }

      // A note type of somebody who learns Japanese, and buttons that somebody does not want
      await tv.js(`window.looked = false; notes[0].fields = ["Expression", "ExpressionFurigana", "ExpressionReading", "ExpressionAudio", "MainDefinition", "Sentence", "SentenceFurigana", "SentenceAudio", "FullDefinition", "Image", "Translation", "PitchPosition", "Frequency", "FreqSort", "*IsSentenceCard"]; NuvigoTV.set("buttonShare", false); NuvigoTV.set("buttonEdit", false); NuvigoTV.lookAtAnki().then(() => (window.looked = true)); 0`);
      await tv.until("window.looked", 3, "the third note type");
      await press(await spot("助"));
      ok("a button can be switched off", (await tools(tv)) === "kana card hear copy", await tools(tv));
      await press(await spot("困"));
      await tv.js(`NuvigoTV.draft(NuvigoTV.state.line.tokens[NuvigoTV.state.at].entries[0]).then((card) => (window.draft = card)); 0`);
      await tv.until("window.draft", 5, "the texts of a card");
      const { fields, sound: spoken } = await tv.js("window.draft");
      ok("each text goes into the field that is meant for it", fields.Expression === "困る" && fields.ExpressionFurigana === "困[こま]る" && fields.ExpressionReading === "こまる" && spoken.field === "ExpressionAudio" && /<li>/.test(fields.MainDefinition) && /<b>/.test(fields.Sentence) && fields.PitchPosition === "[2]" && fields.Frequency === "Everyday 400, Novels 512" && fields.FreqSort === "449", fields);
      ok("and none into the others", Object.keys(fields).length === 8, Object.keys(fields));
      await tv.js(`NuvigoTV.set("anki", false); 0`);
      await press(await spot("助"));
      ok("without cards the others stay", (await tools(tv)) === "hear copy", await tools(tv));

      // Recordings of volunteers, whose names are only a part of the name of a file
      const files = [["Ann-summer-house", "Ann"], ["Bob-Lee-house", "A club"], ["I10-10I-house", "I10-10I"]].map(([name, user], i) => ({ title: `File:LL-Q1860 (eng)-${name}.wav`, index: i + 1, videoinfo: [{ user, url: `https://upload.wikimedia.org/${name}.wav?from=here`, derivatives: name.startsWith("I10") ? [{ type: "audio/mpeg", src: `https://upload.wikimedia.org/${name}.mp3` }] : [] }] }));
      await tv.js(`NuvigoTV.set("language", "en"); asked.length = 0; recording = (place) => (/commons/.test(place) ? ${JSON.stringify(JSON.stringify({ query: { pages: files } }))} : /Lee/.test(place) && new Uint8Array(4000)); NuvigoTV.recording({ word: "house", reading: "" }).then((one) => (window.house = one)); 0`);
      await tv.until("window.house", 5, "the recording of a volunteer").catch(() => {});
      const tried = await tv.js("asked.map((place) => decodeURIComponent(place).split('/').pop())");
      ok("other languages have recordings of volunteers, and never one of another word", tried.length === 3 && tried[1] === "I10-10I-house.mp3" && tried[2] === "Bob-Lee-house.wav" && (await tv.js("house.address")).endsWith("Bob-Lee-house.wav"), tried);
      await tv.js(`NuvigoTV.set("language", "ja"); 0`);
      ok("nothing went wrong in the scripts", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems"));
    } finally {
      await tv.close();
    }
  },

  async upright() {
    const { tv, press, line, spot, box } = await player("portrait");
    try {
      await line(LINES[0]);
      await press(await spot("困"));
      const [popup, below] = [await box(POPUP), await box(LINE)];
      ok("upright, the popup is as wide as the phone and close to the line", popup.right - popup.left > 0.9 && popup.bottom < below.top && below.top - popup.bottom < 0.02, [popup, below]);
      const finger = await tv.js(`Math.min(...[...document.querySelectorAll(".entry .tool")].map((node) => (node.getBoundingClientRect().width * ${SCREENS.portrait[0]}) / innerWidth))`);
      const [word, first] = [await box(`document.querySelector(".entry .expression").firstChild.parentElement`), await box(tool("edit"))];
      ok("all buttons fit beside a word, as wide as a finger needs", finger >= 43 && first.top < word.bottom && (await tools(tv)).split(" ").length === 6, [finger, first, word]);
      await tv.picture("upright");
      // The longest name that a dictionary for the accent could have, and a long word with two accents.
      await tv.js(`NuvigoTV.Dictionary.prototype.accents = async () => [{ list: "とても長い名前の見本日本語発音アクセント新辞典", positions: [2, 0] }]; 0`);
      await line(LINES[0].replace("困", "とても困"));
      await press(await spot("困"));
      const label = await tv.js(`(() => { const [chip, popup] = [".chip.pitch", ".nuvigo-popup"].map((find) => document.querySelector(find).getBoundingClientRect()); return [chip.left - popup.left, popup.right - chip.right, document.querySelector(".chip.pitch").textContent]; })()`);
      ok("a label that is longer than the popup goes on in the next line", label[0] > 0 && label[1] > 0 && label[2].endsWith("こまる 2 こまる 0"), label);
      await tv.picture("upright-long");
      const [width, height] = SCREENS.landscape;
      await tv.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: true, screenWidth: width, screenHeight: height });
      await sleep(700);
      const place = async () => JSON.stringify([await box(POPUP), await tv.js("NuvigoTV.state.most")]);
      const turned = await place();
      await tv.js("NuvigoTV.close(); 0");
      await press(await spot("困"));
      ok("it follows when the phone is turned", turned === (await place()), [turned, await place()]);
    } finally {
      await tv.close();
    }
  },

  async iphone() {
    const link = async () => {
      const [id, address] = (await tv.js("links.pop()")) ?? [];
      const { searchParams, host, pathname } = new URL(address ?? "nothing://");
      return { id, what: host + pathname, about: Object.fromEntries(searchParams) };
    };
    let tv = await open("?page=main", "portrait", IPHONE);
    try {
      await tv.js(`Nuvigo.settings("main"); 0`);
      await tap(tv, row("Make cards"));
      const asked = await link();
      ok("an iPhone asks AnkiMobile for decks and note types", asked.what === "x-callback-url/infoForAdding" && /^nuvigo:\/\/anki\?info=\d+$/.test(asked.about["x-success"]), asked);
      ok("and shows no others until then", !(await tv.js(`Boolean(${row("Deck")})`)));
      const HAS = JSON.stringify({ decks: [{ name: "Default" }, { name: "日本語" }, { name: "日本語::Mining" }], notetypes: [{ name: "Basic", fields: [{ name: "Front" }, { name: "Back" }] }, { name: "Mining", fields: [{ name: "Word" }, { name: "Reading" }, { name: "Meaning" }, { name: "Sentence" }] }] });
      await tv.js(`Nuvigo.ankiMobile.here(); Nuvigo.ankiMobile.back(${JSON.stringify(asked.about["x-success"])}, ${JSON.stringify(HAS)}); 0`);
      await tv.until(row("Deck"), 4, "the rows for Anki").catch(() => {});
      ok("its answer is there, with the note type that fits best", (await tv.js("[NuvigoTV.settings.ankiDeck, NuvigoTV.settings.ankiNote].join()")) === "Default,Mining" && (await tv.js(`[...${row("Deck")}.querySelector("select").options].map((o) => o.text).join()`)) === "Default,日本語,日本語::Mining", await text(tv, ".nuvigo-panel"));
      const tag = `${row("Tag")}.querySelector("select")`;
      await tv.js(`{ const s = ${tag}; s.value = ""; s.onchange(); } 0`);
      await tv.js(`document.querySelector(".nuvigo-form input").value = " アニメ {show} "; 0`);
      await tv.picture("write");
      await tap(tv, `document.querySelector(".nuvigo-form [data-do=take]")`);
      ok("a tag can be typed", (await tv.js("NuvigoTV.settings.ankiTag")) === "アニメ_{show}" && !(await tv.js(`Boolean(document.querySelector(".nuvigo-form"))`)), await tv.js("NuvigoTV.settings.ankiTag"));
      await tv.js(`NuvigoTV.set("ankiShow", "Dr. STONE"); NuvigoTV.redraw(); 0`);
      await tap(tv, row("Name of this show"));
      await tap(tv, row("Write another name"));
      await tv.js(`document.querySelector(".nuvigo-form input").value = "Doctor Stone"; 0`);
      await tap(tv, `document.querySelector(".nuvigo-form [data-do=take]")`);
      ok("and the name of a show", /gets アニメ_Doctor_Stone\./.test(await text(tv, ".nuvigo-panel")), await text(tv, ".nuvigo-panel"));
      await tv.picture("iphone-settings");
      await tap(tv, row("Read the decks again"));
      const again = await link();
      await tv.js(`Nuvigo.ankiMobile.back(${JSON.stringify("nuvigo://anki?info=1")}, null); 0`);
      ok("an answer without anything keeps what was there", again.what === asked.what && (await tv.js(`Boolean(${row("Deck")})`)));
      ok("nothing went wrong in the scripts", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems"));
    } finally {
      await tv.close();
    }

    const over = await player("landscape", `${IPHONE} localStorage.setItem("nuvigo.ankimobile", JSON.stringify({ decks: ["日本語::Mining"], notes: [{ name: "Mining", fields: ["Word", "Meaning", "Sentence"] }] }));`);
    ({ tv } = over);
    const button = tool("card");
    const now = () => tv.js(`${button}.dataset.now ?? ""`);
    try {
      await over.line(LINES[0]);
      await over.press(await over.spot("困"));
      await over.press(await over.middle(button));
      await tv.until("links.length", 3, "the link");
      const made = await link();
      const { type, deck, tags, fldWord, fldMeaning, fldSentence } = made.about;
      ok("the button opens AnkiMobile with the card", made.what === "x-callback-url/addnote" && type === "Mining" && deck === "日本語::Mining" && tags.startsWith("anime::Frieren") && fldWord === "困る" && /<li>to be troubled/.test(fldMeaning) && fldSentence === "<b>困っている</b>人を見ると、助けたくなるんだ。", made);
      ok("and waits", (await now()) === "busy");
      await tv.js(`Nuvigo.ankiMobile.here(); Nuvigo.ankiMobile.back(${JSON.stringify(made.about["x-success"])}, null); 0`);
      await sleep(200);
      ok("it says so when that comes back", (await now()) === "known" && /困る is in Anki now/.test(await text(tv, TOAST)), await text(tv, TOAST));
      await tv.picture("iphone-card");
      await over.press(await over.spot("助"));
      await over.press(await over.middle(button));
      await tv.until("links.length", 3, "the link");
      await link();
      await tv.js(`Nuvigo.ankiMobile.here(); 0`);
      await sleep(2700);
      ok("somebody who comes back by hand hears that it is not known", (await now()) === "" && /No card: AnkiMobile has not said/.test(await text(tv, TOAST)), [await now(), await text(tv, TOAST)]);
      await over.press(await over.middle(button));
      await tv.until("links.length", 3, "the link");
      const { id } = await link();
      await tv.js(`Nuvigo.ankiMobile.missing(${id}); 0`);
      await sleep(200);
      ok("without AnkiMobile it says what is missing", /Needs the app AnkiMobile/.test(await text(tv, TOAST)), await text(tv, TOAST));
      ok("nothing went wrong in the scripts", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems"));
    } finally {
      await tv.close();
    }
  },

  async video() {
    const tv = await open("", "landscape");
    const at = (find) => tv.js(`(() => { const r = ${find}.getBoundingClientRect(); return [(r.left + r.width / 2) / innerWidth, (r.top + r.height / 2) / innerHeight]; })()`);
    const touch = async (kind, [x, y]) => {
      await tv.js(`Nuvigo.touch(${JSON.stringify(kind)}, ${x}, ${y}); 0`);
      await sleep(80);
    };
    const press = async (place) => (await touch("down", place), await touch("up", place), await sleep(200));
    const word = () => tv.js(`[...document.querySelectorAll(".nuvigo-word.on")].map((n) => n.textContent).join("")`);
    try {
      await tv.js(`document.body.style.background = "#33414e"; Nuvigo.look({ size: 0.07, bottom: 0.09, color: "#ffffff", bold: false }); Nuvigo.clock(60000, true); Nuvigo.line(${JSON.stringify(LINES[3])}); 0`);
      ok("without dictionaries the line leads to them", await state(tv, "s.zones.length === 1"), await tv.js("last"));
      await press([0.5, 0.87]);
      ok("in the settings", JSON.stringify(await tv.js(`said.filter(([n]) => n === "settings")`)) === '[["settings","dictionaries"]]', await tv.js("said"));
      await pick(tv);
      ok("then the line is a zone", await state(tv, "s.words && s.zones.length === 1 && s.zones[0][1] > 0.6"), await tv.js("last"));
      const zone = await tv.js("last.zones[0]");
      ok("and the rest of the picture is Nuvio's", zone[3] - zone[1] < 0.35, zone);
      await tv.js("said.length = 0; 0");
      const line = await tv.js(`(() => { const r = document.createRange(); r.selectNodeContents(document.querySelector("#playerHtmlSubtitles .player-html-subtitle-glyphs")); const b = r.getBoundingClientRect(); return [b.left / innerWidth, b.right / innerWidth, (b.top + b.bottom) / 2 / innerHeight]; })()`);
      await press([line[0] + 0.02, line[2]]);
      ok("a tap on a word explains it and stops the video", (await word()) === "食べられなかった" && (await state(tv, "s.open")) && JSON.stringify(await tv.js("said")) === '[["play",false]]', [await word(), await tv.js("said")]);
      ok("then every touch is for the page", JSON.stringify(await tv.js("last.zones")) === "[[0,0,1,1]]");
      const size = await tv.js(`(() => { const r = document.querySelector(".nuvigo-popup").getBoundingClientRect(); return [r.width / innerWidth, r.height / innerHeight, parseFloat(getComputedStyle(document.querySelector(".nuvigo-popup li")).fontSize) * visualViewport.scale, r.top]; })()`);
      ok("the popup has a size for a phone", size[0] < 0.75 && size[1] < 0.8 && size[2] >= 13 && size[3] >= 0, size);
      await tv.picture("word");
      await touch("down", [line[0] + 0.02, line[2]]);
      await touch("move", [line[1] - 0.02, line[2]]);
      const other = await word();
      ok("a finger that moves along the line goes from word to word", other !== "食べられなかった" && other, other);
      await touch("up", [line[1] - 0.02, line[2]]);
      ok("and it stays open", await tv.js("NuvigoTV.state.open"));
      await tv.js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiTag", "anime::{show}"); Nuvigo.video(${JSON.stringify(VIDEO)}); 0`);
      await press([line[0] + 0.02, line[2]]);
      await press(await at(tool("card")));
      await sleep(300);
      ok("the button makes a card", /in Anki now/.test(await text(tv, TOAST)) && (await tv.js(`cards.filter((q) => q.action === "add").length`)) === 1, await text(tv, TOAST));
      ok("with the show in its tag", (await tv.js(`cards.find((q) => q.action === "add").tag`)) === "anime::Frieren" && /· anime::Frieren$/.test(await text(tv, TOAST)), await tv.js("cards"));
      ok("and the settings, a page of their own, know that show", (await tv.js(`JSON.parse(localStorage.getItem("nuvigo.study")).ankiShow`)) === "Frieren: Beyond Journey's End");
      await tv.picture("card");
      await tv.js("said.length = 0; 0");
      await press([0.05, 0.1]);
      ok("a tap elsewhere goes on", (await state(tv, "!s.open")) && JSON.stringify(await tv.js("said")) === '[["play",true]]', await tv.js("said"));
      await tv.js(`Nuvigo.line(""); 0`);
      await tv.js(`NuvigoTV.set("trackKey", "made-up-key-1234"); NuvigoTV.panel.open("log"); 0`);
      ok("the panel for the log takes every touch", await state(tv, "s.zones[0]?.[3] === 1"), await tv.js("last"));
      await tv.picture("log");
      const pressed = await tv.js(`(() => { window.taps = []; const { tap } = NuvigoTV.panel; NuvigoTV.panel.tap = (at, how) => { taps.push(at); }; window.tapBack = () => (NuvigoTV.panel.tap = tap); return [...document.querySelectorAll(".nuvigo-panel .nuvigo-row[data-at]")].length; })()`);
      await press(await at(`[...document.querySelectorAll(".nuvigo-panel .nuvigo-row[data-at]")].at(-1)`));
      ok("a finger presses its rows", pressed > 0 && (await tv.js("taps.length")) === 1, [pressed, await tv.js("taps")]);
      await tv.js("tapBack(); 0");
      await press([0.03, 0.5]);
      ok("and closes it from outside", await tv.js("!NuvigoTV.panel.isOpen()"), await text(tv, ".nuvigo-panel"));
      ok("without a line there is no zone", await state(tv, "!s.zones.length"), await tv.js("last"));
      ok("nothing went wrong in the scripts", !(await tv.js("NuvigoTV.problems ?? []")).length, await tv.js("NuvigoTV.problems"));
    } finally {
      await tv.close();
    }
  },
};
try {
  const wanted = process.argv.slice(2);
  for (const name of wanted.length ? wanted : Object.keys(parts)) await parts[name]().catch((error) => ok(name, false, String(error.stack ?? error).slice(0, 400)));
} finally {
  rmSync(made, { recursive: true, force: true });
}
console.log(failed ? "Something is wrong." : `Everything passed. Pictures: ${pictures}`);
process.exit(failed ? 1 : 0);
