// The page of the study tools in the apps for phones, in a browser of a phone's size and with a stand-in for Kotlin.
//
//     node tests/mobile/page.mjs            CHROMIUM=PATH for another browser than the one of the TV check
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { DICTIONARIES } from "../tv/dictionaries.mjs";
import { Tv, sleep } from "../tv/tv.mjs";
import { CHROMIUM, LINES, ROOT } from "../tv/video.mjs";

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
const KOTLIN = `window.said = []; window.last = {}; window.cards = []; window.NuvigoApp = {
  tell(name, json) { const v = JSON.parse(json); if (name === "state") last = v; else said.push([name, v]); },
  ask(id, json) { const { address, headers } = JSON.parse(json); setTimeout(() => Nuvigo.asked(id, /made-up/.test(headers["x-api-key"] ?? headers["X-API-Key"] ?? headers.Authorization ?? "") ? { status: 200, body: JSON.stringify(/anilist/.test(address) ? { data: { Viewer: { name: "Aki" } } } : { username: "Aki", user: { username: "Aki" } }) } : { status: 401, body: "{}" })); },
  anki(id, json) { const q = JSON.parse(json); cards.push(q); setTimeout(() => Nuvigo.answer(id, q.action === "state" ? { installed: true, allowed: true, decks: ["Mining"], notes: [{ name: "Mine", fields: ["Expression", "Meaning"] }], tags: ["anime::Dr.Stone", "anime::Frieren", "drama::Hana"] } : { added: true })); },
};`;
const SCREENS = { landscape: [851, 393], portrait: [393, 851] };

async function open(query, turn) {
  const [width, height] = SCREENS[turn];
  const tv = await Tv.open({ folder: path.join(made, "page"), chromium: CHROMIUM, files: {}, pictures, before: KOTLIN });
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
const row = (title) => `[...document.querySelectorAll(".nuvigo-row")].find((r) => r.querySelector("b").textContent === ${JSON.stringify(title)})`;

const parts = {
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
      ok("a list of values is the phone's own", (await tv.js(`${list}.options.length`)) === 6);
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
      ok("the tag of cards is a list, with the tags that Anki has", (await tv.js(`[...${tag}.options].map((o) => o.text).join(" ")`)) === "nuvigo anime::{show} drama::{show} nuvigo::{show} {show}", await tv.js(`${tag}?.innerText`));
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
      ok("also when the app was ended in between", (await tv.js("NuvigoTV.settings.trackToken")) === "made-up-token" && !(await tv.js(`said.some(([n]) => n === "open")`)), await tv.js("said"));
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
      const { root } = await tv.send("DOM.getDocument");
      const { nodeId } = await tv.send("DOM.querySelector", { nodeId: root.nodeId, selector: "input[type=file]" });
      await tv.send("DOM.setFileInputFiles", { nodeId, files: DICTIONARIES.map(({ id }) => path.join(made, `${id}.zip`)) });
      await tv.until(`NuvigoTV.dictionaries.length === ${DICTIONARIES.length}`, 30, "the dictionaries");
      ok("then the line is a zone", await state(tv, "s.words && s.zones.length === 1 && s.zones[0][1] > 0.6"), await tv.js("last"));
      const zone = await tv.js("last.zones[0]");
      ok("and the rest of the picture is Nuvio's", zone[3] - zone[1] < 0.35, zone);
      await tv.js("said.length = 0; 0");
      const line = await tv.js(`(() => { const r = document.createRange(); r.selectNodeContents(document.querySelector("#playerHtmlSubtitles .player-html-subtitle-glyphs")); const b = r.getBoundingClientRect(); return [b.left / innerWidth, b.right / innerWidth, (b.top + b.bottom) / 2 / innerHeight]; })()`);
      await press([line[0] + 0.02, line[2]]);
      ok("a tap on a word explains it and stops the video", (await word()) === "食べられなかった" && (await state(tv, "s.open")) && JSON.stringify(await tv.js("said")) === '[["play",false]]', [await word(), await tv.js("said")]);
      ok("then every touch is for the page", JSON.stringify(await tv.js("last.zones")) === "[[0,0,1,1]]");
      const size = await tv.js(`(() => { const r = document.querySelector(".nuvigo-popup").getBoundingClientRect(); return [r.width / innerWidth, r.height / innerHeight, parseFloat(getComputedStyle(document.querySelector(".nuvigo-popup li")).fontSize) * visualViewport.scale, r.top]; })()`);
      ok("the popup has a size for a phone", size[0] < 0.7 && size[1] < 0.72 && size[2] >= 12 && size[3] >= 0, size);
      await tv.picture("word");
      await touch("down", [line[0] + 0.02, line[2]]);
      await touch("move", [line[1] - 0.02, line[2]]);
      const other = await word();
      ok("a finger that moves along the line goes from word to word", other !== "食べられなかった" && other, other);
      await touch("up", [line[1] - 0.02, line[2]]);
      ok("and it stays open", await tv.js("NuvigoTV.state.open"));
      await tv.js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiTag", "anime::{show}"); Nuvigo.video({ id: "tt0000001:1:1", show: "tt0000001", title: "Frieren: Beyond Journey's End", film: false, season: 1, episode: 1, length: 1440, end: null, sound: "ja" }); 0`);
      await press([line[0] + 0.02, line[2]]);
      await press(await at(`document.querySelector(".nuvigo-popup .nuvigo-card")`));
      await sleep(300);
      ok("the button makes a card", /in Anki now/.test(await text(tv, ".nuvigo-said")) && (await tv.js(`cards.filter((q) => q.action === "add").length`)) === 1, await text(tv, ".nuvigo-said"));
      ok("with the show in its tag", (await tv.js(`cards.find((q) => q.action === "add").tag`)) === "anime::Frieren" && /· anime::Frieren$/.test(await text(tv, ".nuvigo-said")), await tv.js("cards"));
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
