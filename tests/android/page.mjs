// The page that Nuvigo lays over the player of Nuvio's Android apps, in a browser and with a stand-in for Kotlin.
//
//     node tests/android/page.mjs            CHROMIUM=PATH for another browser than the one of the TV check
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { DICTIONARIES } from "../tv/dictionaries.mjs";
import { KEY, Tv, sleep } from "../tv/tv.mjs";
import { KEY as API_KEY, trackers } from "../tv/trackers.mjs";
import { CHROMIUM, LINES, ROOT } from "../tv/video.mjs";

const archives = Object.fromEntries(DICTIONARIES.map(({ id, zip }) => [`/dictionaries/${id}.zip`, zip]));
const made = mkdtempSync(path.join(tmpdir(), "nuvigo-page-"));
const pictures = path.join(ROOT, "target/android-check");
mkdirSync(pictures, { recursive: true });
const build = spawnSync("python3", [path.join(ROOT, "android/build.py"), "page", path.join(made, "page")], { encoding: "utf8" });
if (build.status) throw new Error(build.stderr);

let failed = 0;
const ok = (what, right, seen) => {
  if (!right) failed += 1;
  console.log(`${right ? "ok   " : "WRONG"} ${what}${right ? "" : `: ${JSON.stringify(seen)}`}`);
};
// Kotlin: it keeps the last state, and what was asked of the player.
const KOTLIN = `window.fetch0 = window.fetch.bind(window); window.said = []; window.last = {}; window.NuvigoApp = { tell(name, json) { const v = JSON.parse(json); if (name === "state") last = v; else if (name === "accounts") window.accounts = v; else if (name === "advice") window.advice = v; else if (name === "loaded") window.whole = Boolean(window.NuvigoTV?.inPlayer?.() && window.NuvigoTV.trackingRows); else said.push([name, v]); }, code: () => "101\\n010\\n101", phone: () => '{"error":"none"}',
  ask(id, json) { const { address, method, headers, body } = JSON.parse(json); fetch0(address, { method, headers, body: body || undefined }).then(async (a) => Nuvigo.asked(id, { status: a.status, body: await a.text() }), () => Nuvigo.asked(id, {})); },
  anki(id, json) { const q = JSON.parse(json); asked.push(q); const a = q.action === "state" ? { installed: true, allowed: true, decks: ["Default", "Mining"], notes: [{ name: "Mine", fields: ["Expression", "Sentence", "Kana", "Glossary", "Audio"] }], tags: ["anime::Dr.Stone", "anime::EDEN", "anime::Frieren", "anime::Re:Zero", "anime::Re:Zero::one", "drama::Hana", "leech"] } : q.action === "add" ? (cards.has(q.fields[q.first ?? Object.keys(q.fields)[0]]) ? { known: true } : (cards.add(Object.values(q.fields)[0]), { added: true })) : q.action === "have" ? { have: q.texts.map((text) => cards.has(text)) } : {}; setTimeout(() => Nuvigo.answer(id, a), 30); } }; window.asked = []; window.cards = new Set();`;
const tv = await Tv.open({ folder: path.join(made, "page"), chromium: CHROMIUM, files: archives, pictures, before: KOTLIN });
const said = () => tv.js("said.splice(0)");
const press = async (name) => {
  await tv.js(`Nuvigo.key(${KEY[name]}, true, false); Nuvigo.key(${KEY[name]}, false, false); 0`);
  await sleep(120);
};
const state = (test, seconds = 4) => tv.until(`(() => { const s = last; return ${test}; })()`, seconds, test).then(() => true, () => false);
try {
  await tv.until("globalThis.NuvigoTV?.ready", 10, "the study tools");
  // Kotlin opens a page of the settings as soon as it hears that.
  await tv.until("window.whole !== undefined", 5, "that it is loaded").catch(() => {});
  ok("it says that it is loaded once all of it is there", (await tv.js("window.whole")) === true, await tv.js("String(window.whole)"));
  const rows = `document.querySelectorAll(".nuvigo-panel .nuvigo-row").length > 0`;
  const CONNECTED = `NuvigoTV.set("trackToken", "made-up-token")`;
  for (const [page, before, there] of [["anilist", "0", `/Connect AniList/.test(document.querySelector(".nuvigo-code")?.innerText)`], ["anilist", CONNECTED, rows], ["tracking", "0", rows], ["main", "0", rows]]) {
    await tv.js(`${before}; Nuvigo.settings("${page}"); 0`);
    ok(`the settings open at ${page}${before === CONNECTED ? " when it is connected" : ""}`, (await state("s.open")) && (await tv.js(there)));
    await press("back");
    ok("and Back closes them", await state("!s.open"));
    await tv.js(`NuvigoTV.set("trackToken", ""); 0`);
  }
  ok("without a subtitle no key is taken", await state("s.words === false"), await tv.js("last"));
  await tv.js(`Nuvigo.look({ size: 0.05, bottom: 0.09, color: "#ffffff", bold: false }); Nuvigo.clock(60000, true); Nuvigo.line(${JSON.stringify(LINES[3])}); 0`);
  ok("without a dictionary the key shows how to get one", await state("s.words"), await tv.js("last"));
  await tv.js("NuvigoTV.set('explained', 3); NuvigoTV.set('hints', 3); 0");
  const wrong = await tv.js(`(async () => { const out = []; for (const { id } of ${JSON.stringify(DICTIONARIES)}) { const item = { id, url: location.origin + "/dictionaries/" + encodeURIComponent(id) + ".zip", bytes: 1e6 }; await NuvigoTV.download(item); if (item.problem) out.push(id + ": " + item.problem); } return out; })()`);
  ok("dictionaries can be loaded", !wrong.length, wrong);
  ok("then the line has words", await state("s.words && !s.open"), await tv.js("last"));
  ok("until they are chosen, Nuvio draws the line", (await tv.js(`getComputedStyle(document.getElementById("playerHtmlSubtitles")).visibility`)) === "hidden");
  await said();
  await press("up");
  ok("Up opens them and stops the video", (await state("s.open && s.choosing")) && JSON.stringify(await said()) === '[["play",false]]', await tv.js("last"));
  await tv.until(`document.querySelector(".nuvigo-popup:not(.empty) b")`, 3, "the popup");
  const seen = await tv.js(`(() => { const r = (n) => { const b = n.getBoundingClientRect(); return { top: b.top, bottom: b.bottom }; }; return { word: document.querySelector(".nuvigo-popup b").textContent, on: [...document.querySelectorAll(".nuvigo-word.on")].map((n) => n.textContent).join(""), popup: r(document.querySelector(".nuvigo-popup")), line: r(document.querySelector(".nuvigo-line .player-html-subtitle-glyphs")), size: getComputedStyle(document.querySelector(".nuvigo-line")).fontSize }; })()`);
  ok("the word is marked and explained", seen.on === "食べられなかった" && seen.word === "食べる", seen);
  ok("the popup is above the line, which is where Nuvio draws it", seen.popup.bottom <= seen.line.top && Math.abs(1080 - seen.line.bottom - 97) < 3 && seen.size === "54px", seen);
  await tv.picture("words");
  await press("right");
  ok("right goes to the next word", (await tv.js(`document.querySelector(".nuvigo-word.on").textContent`)) !== "食べられなかった");
  await press("ok");
  ok("OK goes on", (await state("!s.open")) && JSON.stringify(await said()) === '[["play",true]]');
  await tv.js(`Nuvigo.line(""); Nuvigo.clock(65000, true); 0`);
  ok("a line that is just gone can still be opened", await state("s.words"));
  await tv.js(`Nuvigo.clock(95000, true); 0`);
  ok("later it cannot", await state("!s.words"));
  await tv.js(`Nuvigo.settings("main"); 0`);
  ok("the settings open and take every key", await state("s.open && !s.choosing"), await tv.js("last"));
  await tv.picture("settings");
  await press("back");
  ok("Back closes them", await state("!s.open"));
  await tv.js(`Nuvigo.line(${JSON.stringify(LINES[3])}); 0`);
  await state("s.words");
  await tv.js(`Nuvigo.line(""); Nuvigo.track("English"); 0`);
  await sleep(200);
  ok("with another subtitle the lines from before are gone", !(await tv.js("last.words")));
  // ---- Anki ----
  ok("Anki is off at first", !(await tv.js("Boolean(NuvigoTV.settings.anki)")) && !(await tv.js("asked.some((q) => q.action === 'add')")));
  await tv.js(`NuvigoTV.more().find((r) => r.id === "anki").flip(); 0`);
  await tv.until("NuvigoTV.more().length === 5", 3, "the rows for Anki");
  await tv.js(`NuvigoTV.set("ankiDeck", "Mining"); NuvigoTV.set("ankiNote", "Mine"); 0`);
  await tv.js(`Nuvigo.settings("main"); 0`);
  await press("up");
  await tv.picture("anki-settings");
  await press("back");
  await tv.js(`Nuvigo.line(${JSON.stringify(LINES[3])}); 0`);
  await state("s.words");
  await press("up");
  await state("s.choosing");
  const hold = async () => {
    await tv.js(`Nuvigo.key(13, true, false); 0`);
    await sleep(600);
    await tv.js(`Nuvigo.key(13, true, true); Nuvigo.key(13, false, false); 0`);
    await sleep(250);
  };
  await hold();
  const made = await tv.js(`asked.filter((q) => q.action === "add")`);
  ok("holding OK makes one card", made.length === 1 && made[0].deck === "Mining" && made[0].note === "Mine", made);
  const f = made[0]?.fields ?? {};
  ok("each text is in its field", f.Expression === "食べる" && f.Sentence?.startsWith("<b>食べられなかった</b>ので") && f.Kana === "たべる" && /<li>/.test(f.Glossary) && !("Audio" in f), f);
  ok("it says so and stays open", (await tv.js(`document.querySelector(".nuvigo-said")?.textContent`)) === "食べる is in Anki now" && (await tv.js("last.open")));
  await tv.picture("card");
  await hold();
  ok("the same word is not added twice", (await tv.js(`document.querySelector(".nuvigo-said")?.textContent`)) === "食べる is in Anki already");
  await tv.js(`{ const { anki } = NuvigoApp, wait = setTimeout; NuvigoApp.anki = () => {}; globalThis.setTimeout = (f, ms) => wait(f, ms === 20000 ? 50 : ms); globalThis.back = () => { NuvigoApp.anki = anki; globalThis.setTimeout = wait; }; } 0`);
  await hold();
  const silent = await tv.js(`document.querySelector(".nuvigo-said")?.textContent`);
  await tv.js("back(); 0");
  await hold();
  ok("an AnkiDroid that does not answer is told, and the next card works", silent === "No card: AnkiDroid does not answer" && (await tv.js(`document.querySelector(".nuvigo-said")?.textContent`)) === "食べる is in Anki already", silent);

  // The tag of a card, which can name the show
  const row = (id) => `NuvigoTV.more().find((r) => (r.key ?? r.id) === "${id}")`;
  const shows = (title) => tv.js(`Nuvigo.video(${JSON.stringify(title && { id: "tt0000001:1:1", show: "tt0000001", title, film: false, season: 1, episode: 1, length: 1440, end: null, sound: "ja" })}); 0`);
  const card = async () => (await hold(), tv.js(`({ tag: asked.filter((q) => q.action === "add").pop().tag, said: document.querySelector(".nuvigo-said")?.textContent })`));
  ok("cards have one tag for all at first", made[0]?.tag === "nuvigo", made[0]);
  const choices = await tv.js(`${row("ankiTag")}.values.map(([tag]) => tag)`);
  ok("it can name the show, first where Anki has the most of them", JSON.stringify(choices) === JSON.stringify(["nuvigo", "anime::{show}", "anime::Re:Zero::{show}", "drama::{show}", "nuvigo::{show}", "{show}"]), choices);
  await tv.js(`NuvigoTV.set("ankiTag", "anime::{show}"); 0`);
  // The same cases as in src/tags.rs.
  for (const [title, tag] of [["Dr. STONE", "anime::Dr.Stone"], ["Frieren: Beyond Journey's End", "anime::Frieren"], ["Re:ZERO", "anime::Re:Zero"], ["Eden of the East", "anime::Eden_of_the_East"], ['One　\u2800 "Two" :: x', "anime::One_Two_:_x"]]) {
    await shows(title);
    const about = await tv.js(`${row("ankiShow")}.about ?? NuvigoTV.more().at(-1).about`);
    ok(`${title} gets ${tag}`, about.startsWith(`“${title}” gets ${tag}. `), about);
  }
  await shows("Frieren: Beyond Journey's End");
  await press("right");
  const named = await card();
  ok("a card says which show it is from, with the tag that Anki has", named.tag === "anime::Frieren" && / is in Anki now · anime::Frieren$/.test(named.said), named);
  await tv.picture("card-tag");
  await press("ok");
  await state("!s.open");
  await tv.js(`Nuvigo.settings("main"); 0`);
  await press("up");
  const chosen = () => tv.js(`document.querySelector(".nuvigo-panel .nuvigo-row.on").innerText`);
  ok("the last row is the name of the show", /^Name of this show[^]*gets anime::Frieren\./.test(await chosen()), await chosen());
  await press("ok");
  const listed = await tv.js(`[...document.querySelectorAll(".nuvigo-panel .nuvigo-row")].map((r) => r.innerText.replace(/\\s+/g, " ")).slice(-5)`);
  ok("OK lists others below it: the whole name, and those that Anki has", JSON.stringify(listed) === JSON.stringify(["Frieren ✓", "Frieren:_Beyond_Journey's_End", "Dr.Stone", "EDEN", "Re:Zero"]), listed);
  ok("and goes to the one in use, which can be seen", (await chosen()).startsWith("Frieren") && (await tv.js(`(({ top, bottom }) => top >= 0 && bottom < innerHeight + 1)(document.querySelector(".nuvigo-panel .nuvigo-row.on").getBoundingClientRect())`)), [await chosen(), await tv.js(`(({ top, bottom }) => [top, bottom, innerHeight])(document.querySelector(".nuvigo-panel .nuvigo-row.on").getBoundingClientRect())`)]);
  await tv.picture("tag-names");
  await press("down");
  await press("ok");
  ok("one of them is taken, and the list closes", /^Name of this show[^]*gets anime::Frieren:_Beyond_Journey's_End\./.test(await chosen()), await chosen());
  await tv.picture("tag-settings");
  await press("back");
  await state("!s.open");
  await press("up");
  await state("s.choosing");
  await press("right");
  await press("right");
  const other = await card();
  ok("and used for the next card", other.tag === "anime::Frieren:_Beyond_Journey's_End", other);
  await tv.js(`NuvigoTV.set("ankiNames", []); 0`);
  ok("a tag that this app has made is known, too", (await tv.js(`${row("ankiShow")}.about`)).includes("gets anime::Frieren:_Beyond_Journey's_End."), await tv.js(`${row("ankiShow")}.about`));
  await shows(null);
  await press("right");
  const nameless = await card();
  ok("a video without a name gives no tag", nameless.tag === "" && / is in Anki (now|already)$/.test(nameless.said), nameless);
  await tv.js(`NuvigoTV.set("ankiTag", "nuvigo"); 0`);
  await press("ok");
  ok("a short OK still goes on", await state("!s.open"));

  // The button, which shows that there can be a card
  const button = () => tv.js(`(() => { const node = document.querySelector(".nuvigo-add"); return node && getComputedStyle(node).visibility === "visible" ? node.className.replace("nuvigo-add", "").trim() || "there" : ""; })()`);
  /** The letters of the popup that are below it. */
  const hidden = () => tv.js(`(() => {
    const own = document.querySelector(".nuvigo-add").getBoundingClientRect();
    const walk = document.createTreeWalker(document.querySelector(".nuvigo-body"), NodeFilter.SHOW_TEXT);
    let out = "";
    for (let node; (node = walk.nextNode()); ) {
      for (let i = 0; i < node.length; i++) {
        const range = document.createRange();
        range.setStart(node, i);
        range.setEnd(node, i + 1);
        const r = range.getBoundingClientRect();
        if (r.width && r.right > own.left && r.left < own.right && r.bottom > own.top + 2 && r.top < own.bottom - 2) out += node.data[i];
      }
    }
    return out;
  })()`);
  const count = () => tv.js(`asked.filter((q) => q.action === "add").length`);
  await tv.js(`NuvigoTV.set("hints", 0); Nuvigo.line(${JSON.stringify(LINES[0])}); 0`);
  await state("s.words");
  await press("up");
  await state("s.choosing");
  await sleep(500);
  ok("the popup has a button for cards", (await button()) === "there", await button());
  ok("that hides nothing", !(await hidden()), await hidden());
  ok("and the first times the keys say how to reach it", /▲ Anki$/.test(await tv.js(`document.querySelector(".nuvigo-hint")?.innerText.trim()`)), await tv.js(`document.querySelector(".nuvigo-hint")?.innerText`));
  await tv.picture("button");
  await press("up");
  ok("Up leads to it", (await button()) === "on", await button());
  await tv.picture("button-marked");
  await press("down");
  ok("and Down back", (await button()) === "there", await button());
  const before = await count();
  await press("up");
  await press("ok");
  await sleep(250);
  ok("OK on it makes a card and closes nothing", (await count()) === before + 1 && (await tv.js("last.open")) && / is in Anki now$/.test(await tv.js(`document.querySelector(".nuvigo-said")?.textContent`)), [before, await count()]);
  ok("then it shows that there is one, and is left", (await button()) === "known", await button());
  await tv.picture("button-known");
  await press("right");
  await press("left");
  await tv.js(`Nuvigo.line(${JSON.stringify(LINES[3])}); 0`);
  await press("ok");
  await state("!s.open && s.words");
  await press("up");
  await sleep(600);
  ok("a word that Anki has is known at once", (await button()) === "known" && (await count()) === before + 1, await button());
  await tv.js(`NuvigoTV.set("size", "large"); NuvigoTV.set("meanings", 8); 0`);
  await press("ok");
  await tv.js(`Nuvigo.line(${JSON.stringify(LINES[2])}); 0`);
  await state("!s.open && s.words");
  await press("up");
  for (let i = 0; i < 5 && !(await tv.js("NuvigoTV.state.most > 0")); i++) await press("right");
  await press("down");
  ok("it goes with the start of a long text", (await button()) === "" && (await tv.js("NuvigoTV.state.scroll > 0")), await button());
  await press("up");
  ok("to which Up leads first", (await button()) === "there" && !(await tv.js("NuvigoTV.state.scroll")), await button());
  await tv.js(`NuvigoTV.set("size", "medium"); NuvigoTV.set("meanings", 3); NuvigoTV.set("hints", 3); 0`);
  await press("ok");
  ok("with cards switched off there is none", await (async () => {
    await tv.js(`NuvigoTV.set("anki", false); 0`);
    await state("!s.open && s.words");
    await press("up");
    await state("s.choosing");
    const there = await button();
    await press("ok");
    await tv.js(`NuvigoTV.set("anki", true); 0`);
    return !there;
  })());
  await tv.js(`Nuvigo.line(""); 0`);
  await sleep(400);
  await tv.js(`Nuvigo.clock(200000, true); Nuvigo.line("Only English."); 0`);
  await sleep(500);
  ok("a line without Japanese has no words", (await tv.js("last.words")) === false);

  // Two subtitles
  const place = (node) => tv.js(`(() => { const box = document.getElementById("${node}"); const b = box.querySelector(".player-html-subtitle-glyphs")?.getBoundingClientRect(); return b && getComputedStyle(box).visibility === "visible" ? (b.top < 540 ? "top" : "bottom") : "none"; })()`);
  const both = async () => `${await place("playerHtmlSubtitles")} ${await place("nuvigoSecondSubtitles")}`;
  const tracks = (first) => tv.js(`Nuvigo.tracks("one", ${JSON.stringify([
    { id: "inside 3", source: "file", language: "ja", title: "Japanese", forced: false },
    { id: "inside 4", source: "file", language: "en", title: "Signs", forced: false },
    { id: "inside 5", source: "file", language: "en", title: "English", forced: false },
    { id: "addon a", source: "addon", language: "en", title: "English, A", forced: false },
    { id: "addon b", source: "addon", language: "ja", title: "Japanese, B", forced: false },
  ].map((t) => ({ ...t, selected: t.id === first })))}); 0`);
  const wish = async () => (await said()).filter(([name]) => name === "second").pop()?.[1];
  await said();
  await tracks("inside 3");
  await tv.js(`Nuvigo.clock(300000, true); Nuvigo.line(${JSON.stringify(LINES[3])}); 0`);
  ok("without the setting there is no second subtitle", !(await wish())?.id && (await both()) === "none none");
  await tv.js("NuvigoTV.set('second', true); 0");
  ok("the second one is the dialogue in the file", (await wish())?.id === "inside 5");
  await tv.js(`Nuvigo.second("I could not eat"); 0`);
  ok("it is at the top, and Nuvio draws the first one", (await both()) === "none top" && (await state("!s.first")), await both());
  await tv.picture("two");
  await tv.js("NuvigoTV.set('original', 'top'); 0");
  ok("they change places, and we draw both", (await both()) === "top bottom" && (await state("s.first")), await both());
  await tv.js("Nuvigo.covered(true); 0");
  ok("they make room for Nuvio's own controls", (await both()) === "none none", await both());
  await tv.js("Nuvigo.covered(true, true); 0");
  ok("also for those that leave the top free, as Nuvio draws its own line then", (await both()) === "none none", await both());
  await tv.js("Nuvigo.covered(false, false); 0");
  await press("up");
  await state("s.choosing");
  ok("words are those of the Japanese one, at the top", (await tv.js(`document.querySelector(".nuvigo-word.on").textContent`)) === "食べられなかった" && (await tv.js(`document.querySelector(".nuvigo-word.on").getBoundingClientRect().top`)) < 540);
  await tv.picture("two-words");
  await press("back");
  await state("!s.open");
  await tv.js("NuvigoTV.set('original', 'bottom'); Nuvigo.covered(true, true); 0");
  ok("a line at the top is free of those controls", (await both()) === "none top", await both());
  await tv.js("Nuvigo.covered(false, false); 0");
  await said();
  await tv.js("NuvigoTV.nextSecond(); 0");
  ok("another version can be taken", (await wish())?.id === "inside 4");
  await tv.js("NuvigoTV.nextSecond(); 0");
  ok("the one of an addon, too", (await wish())?.id === "addon a");
  await tv.js(`Nuvigo.secondFailed("addon a"); 0`);
  ok("one that cannot be read is passed over", (await wish())?.id === "inside 5");
  await tv.js(`Nuvigo.settings("main"); 0`);
  await state("s.open");
  for (let i = 0; i < 30 && !/^Its delay/.test(await tv.js(`document.querySelector(".nuvigo-panel .nuvigo-row.on").textContent`)); i++) await press("down");
  await said();
  await press("right");
  await press("right");
  ok("its delay changes with left and right", (await wish())?.delay === 200 && (await tv.js(`document.querySelector(".nuvigo-panel .nuvigo-row.on .nuvigo-value").textContent`)) === "+0.2 s");
  await tv.picture("two-settings");
  await press("ok");
  ok("and OK takes it back", (await wish())?.delay === 0);
  await press("back");
  await state("!s.open");
  await said();
  await tracks("inside 5");
  ok("beside an English one, the Japanese one is chosen by itself", (await wish())?.id === "inside 3");
  await tv.js(`Nuvigo.line("I could not eat"); Nuvigo.clock(400000, true); Nuvigo.second(${JSON.stringify(LINES[3])}); 0`);
  ok("and has the words", await state("s.words && !s.away"));
  await press("up");
  ok("and they open there", (await state("s.choosing")) && (await tv.js(`document.querySelector(".nuvigo-word.on")?.textContent`)) === "食べられなかった" && (await tv.js(`document.querySelector(".nuvigo-word.on").getBoundingClientRect().top`)) < 540);
  await press("back");
  await state("!s.open");

  // Lines that are out of sight until their words are opened
  await tv.js(`NuvigoTV.set("showSecond", "words"); 0`);
  ok("the second one can be hidden", (await tv.until(`getComputedStyle(document.getElementById("nuvigoSecondSubtitles")).visibility === "hidden"`, 2, "that").catch(() => false)) && (await state("s.words && !s.away")), await both());
  await press("up");
  ok("the key for words brings it up", (await state("s.choosing")) && (await tv.js(`(() => { const n = document.querySelector(".nuvigo-word.on"); return n.textContent + getComputedStyle(n).visibility; })()`)) === "食べられなかったvisible");
  await press("back");
  await state("!s.open");
  await tv.js(`NuvigoTV.set("showMain", "words"); 0`);
  ok("so can the main one, which Nuvio draws", await state("s.away"), await tv.js("last"));
  await press("up");
  ok("with the words both are there", await state("s.choosing && !s.away"), await tv.js("last"));
  await press("back");
  ok("and gone after that", await state("!s.open && s.away"), await tv.js("last"));
  await tv.js(`NuvigoTV.set("showMain", "paused"); Nuvigo.clock(400500, false); 0`);
  ok("or a line comes when the video waits", await state("!s.away"), await tv.js("last"));
  await tv.js(`Nuvigo.clock(400500, true); 0`);
  ok("until it goes on", await state("s.away"), await tv.js("last"));
  await tv.js(`Nuvigo.settings("main"); 0`);
  ok("nothing is hidden while the settings are open", await state("s.open && !s.away"), await tv.js("last"));
  await press("back");
  await tv.js(`NuvigoTV.set("showMain", "always"); NuvigoTV.set("showSecond", "always"); 0`);
  await state("!s.open && !s.away");

  await tv.js(`NuvigoTV.set("secondLanguage", "ja"); 0`);
  await tracks("inside 3");
  ok("the language that is learned is no translation of itself, so it is the one of the meanings", (await wish())?.id === "inside 5", await wish());
  await tv.js(`NuvigoTV.set("secondLanguage", "en"); 0`);

  // What was watched, in NihongoTracker
  const own = await trackers();
  await tv.js(`Object.assign(NuvigoTV.places, ${JSON.stringify(own.places)}); NuvigoTV.set("trackKey", "${API_KEY}"); 0`);
  ok("Kotlin hears which accounts are connected", await tv.until(`accounts?.nihongotracker?.on === true && accounts.anilist.on === false`, 3, "the accounts").catch(() => false), await tv.js("accounts"));

  // Recommendations and stats, which Kotlin makes for Nuvio's own pages
  await sleep(300);
  ok("while they are off, Kotlin gets nothing for them, and no key", JSON.stringify(await tv.js("advice")) === "{}", await tv.js("advice"));
  await tv.js(`Nuvigo.settings("advice"); 0`);
  await state("s.open");
  await tv.picture("advice-off");
  await tv.js(`for (const [key, value] of [["adviceOn", true], ["adviceBoth", false], ["adviceSeen", true], ["adviceHard", true], ["homeStats", true], ["titleStats", true], ["adviceDramas", false], ["statsWords", false]]) NuvigoTV.set(key, value); NuvigoTV.redraw(); 0`);
  await tv.until("advice.rows?.length === 3 && advice.own.title.on", 3, "the rows").catch(() => {});
  const { own: wished, rows: heard } = await tv.js("advice");
  ok("switched on, it hears the rows and their names", JSON.stringify(heard) === JSON.stringify([{ id: "level", name: "For your level" }, { id: "seen", name: "Like what you have watched" }, { id: "hard", name: "Hard Japanese" }]), heard);
  ok("and what is to be in them", wished?.keys.nihongotracker === API_KEY && wished.rows.kinds.join() === "anime,film" && wished.numbers.show.join() === "level,streak,week" && wished.title.show.join() === "difficulty,known" && wished.title.posters === true, wished);
  await tv.picture("advice-on");
  await tv.js(`for (const key of ["adviceOn", "homeStats", "titleStats"]) NuvigoTV.set(key, false); 0`);
  ok("switched off, it forgets all of it", await tv.until(`JSON.stringify(advice) === "{}"`, 3, "that").then(() => true, () => false), await tv.js("advice"));
  await press("back");
  await state("!s.open");

  ok("the player has no button for logs at first", await state("s.log === false"), await tv.js("last"));
  await tv.js(`NuvigoTV.set("trackButton", true); 0`);
  ok("and one with the setting", await state("s.log === true"), await tv.js("last"));
  const plays = (at, speed = 1) => tv.js(`Nuvigo.video({ id: "tt0000001:2:3", show: "tt0000001", title: "Test series", film: false, season: 2, episode: 3, length: 1440, end: 0.92, sound: "ja" }); Nuvigo.clock(${at * 1000}, true, ${speed}); 0`);
  await plays(0, 150);
  await sleep(10500);
  for (let i = 0; i < 80 && !own.logs.size; i++) await sleep(50);
  const [log] = own.logs.values();
  ok("an episode is logged when its outro starts, through Kotlin", own.sent.length === 1 && log?.mediaId === "102" && log.episodes === 1, [own.sent, own.wrong]);
  await tv.js(`Nuvigo.settings("log"); 0`);
  await state("s.open");
  ok("the page of the button says that it is logged", /Test series, episode 3[^]*logged already/.test(await tv.js(`document.querySelector(".nuvigo-panel").innerText`)), await tv.js(`document.querySelector(".nuvigo-panel").innerText`));
  await tv.picture("log");
  await press("back");
  await state("!s.open");
  await tv.js("Nuvigo.video(null); Nuvigo.clock(500000, true); 0");
  own.end();
  await said();
  await tv.js(`NuvigoTV.set("language", "de"); 0`);
  const told = (await said()).filter(([name]) => name === "language");
  await tv.js(`NuvigoTV.set("choose", "always"); NuvigoTV.set("choose", "original"); 0`);
  const learner = (await said()).filter(([name]) => name === "choice").map(([, { language, choose }]) => `${language} ${choose}`);
  ok("and when a subtitle in it is chosen", learner.join() === "de always,de original", learner);
  ok("Nuvio hears which language is learned, for its choice of subtitles", JSON.stringify(told) === '[["language",{"before":"ja","now":"de"}]]', told);
  ok("then a Japanese line has no words", await state("!s.words"), await tv.js("last"));
  await tv.js(`NuvigoTV.set("second", true); NuvigoTV.set("language", "none"); 0`);
  const without = await said();
  ok("without a language Nuvio takes its own", JSON.stringify(without.filter(([name]) => name === "language")) === '[["language",{"before":"de","now":"none"}]]', without);
  ok("and nothing is looked up or drawn by us", (await state("!s.words && !s.open && !s.first")) && (await tv.js("!NuvigoTV.second.id && !NuvigoTV.dictionary.using.main")), await tv.js("last"));
  await tv.js(`Nuvigo.settings("main"); 0`);
  await state("s.open");
  const few = await tv.js(`document.querySelector(".nuvigo-panel").innerText`);
  ok("the settings have the language and tracking", /Language you learn[^]*None[^]*Tracking[^]*AniList/.test(few) && !/Dictionaries|Anki\b|Second|NihongoTracker|Recommend/.test(few), few);
  await tv.picture("none");
  ok("nothing went wrong in the scripts", !tv.problems.length && !(await tv.js("NuvigoTV.problems ?? null")), [tv.problems, await tv.js("NuvigoTV.problems ?? null")]);
} catch (error) {
  ok("it runs to the end", false, error.message);
  await tv.picture("failed").catch(() => {});
}
await tv.close();
rmSync(made, { recursive: true, force: true });
console.log(failed ? `${failed} are wrong.` : "Everything passed.");
process.exit(failed ? 1 : 0);
