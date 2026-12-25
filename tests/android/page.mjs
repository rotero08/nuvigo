// The page that Nuvigo lays over the player of Nuvio's Android apps, in a browser and with a stand-in for Kotlin.
//
//     node tests/android/page.mjs            CHROMIUM=PATH for another browser than the one of the TV check
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { DICTIONARIES } from "../tv/dictionaries.mjs";
import { KEY, Tv, sleep } from "../tv/tv.mjs";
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
const KOTLIN = `window.said = []; window.last = {}; window.NuvigoApp = { tell(name, json) { const v = JSON.parse(json); if (name === "state") last = v; else said.push([name, v]); }, code: () => "101\\n010\\n101", phone: () => '{"error":"none"}',
  anki(id, json) { const q = JSON.parse(json); asked.push(q); const a = q.action === "state" ? { installed: true, allowed: true, decks: ["Default", "Mining"], notes: [{ name: "Mine", fields: ["Expression", "Sentence", "Kana", "Glossary", "Audio"] }] } : q.action === "add" ? (cards.has(q.fields[q.first ?? Object.keys(q.fields)[0]]) ? { known: true } : (cards.add(Object.values(q.fields)[0]), { added: true })) : {}; setTimeout(() => Nuvigo.answer(id, a), 30); } }; window.asked = []; window.cards = new Set();`;
const tv = await Tv.open({ folder: path.join(made, "page"), chromium: CHROMIUM, files: archives, pictures, before: KOTLIN });
const said = () => tv.js("said.splice(0)");
const press = async (name) => {
  await tv.js(`Nuvigo.key(${KEY[name]}, true, false); Nuvigo.key(${KEY[name]}, false, false); 0`);
  await sleep(120);
};
const state = (test, seconds = 4) => tv.until(`(() => { const s = last; return ${test}; })()`, seconds, test).then(() => true, () => false);
try {
  await tv.until("globalThis.NuvigoTV?.ready", 10, "the study tools");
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
  await tv.until("NuvigoTV.more().length === 4", 3, "the rows for Anki");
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
  await press("ok");
  ok("a short OK still goes on", await state("!s.open"));
  await tv.js(`Nuvigo.line(""); 0`);
  await sleep(400);
  await tv.js(`Nuvigo.clock(200000, true); Nuvigo.line("Only English."); 0`);
  await sleep(500);
  ok("a line without Japanese has no words", (await tv.js("last.words")) === false);
  ok("nothing went wrong in the scripts", !tv.problems.length && !(await tv.js("NuvigoTV.problems ?? null")), [tv.problems, await tv.js("NuvigoTV.problems ?? null")]);
} catch (error) {
  ok("it runs to the end", false, error.message);
  await tv.picture("failed").catch(() => {});
}
await tv.close();
rmSync(made, { recursive: true, force: true });
console.log(failed ? `${failed} are wrong.` : "Everything passed.");
process.exit(failed ? 1 : 0);
