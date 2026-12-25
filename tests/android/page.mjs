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
const KOTLIN = `window.said = []; window.last = {}; window.NuvigoApp = { tell(name, json) { const v = JSON.parse(json); if (name === "state") last = v; else said.push([name, v]); } };`;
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
  await tv.js(`Nuvigo.line("Only English."); 0`);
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
