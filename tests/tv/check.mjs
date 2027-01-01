// The proof for the TV version: the app from the package that tv/build.py has made, in a stand-in for the TV,
// used with the buttons of the remote, a mouse and a phone.
//   node tests/tv/check.mjs               every part, about a minute
//   node tests/tv/check.mjs words phone   only these
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { LG, Tv, sleep } from "./tv.mjs";
import { KEY, TOKEN, anilistWeb, trackers } from "./trackers.mjs";
import { DICTIONARIES, OTHERS } from "./dictionaries.mjs";
import { CHINESE, CHROMIUM, ENGLISH, GERMAN, INSIDE, LINES, PICTURES, SHORTER, at, files, play, unpacked } from "./video.mjs";
import { SERVICE, tvService } from "./service.mjs";
import { home, start } from "./home.mjs";

const say = console.log.bind(console);
mkdirSync(PICTURES, { recursive: true });
const folder = await unpacked();
const ROUTER = `__NUVIO_SHARED_MODULES__["js/ui/navigation/routerState.js"].Router`;

/** What can be seen and what the TV does. */
const LOOK = `(() => {
  const s = NuvigoTV.state, p = NuvigoTV.player(), box = (n) => { const r = n?.getBoundingClientRect(); return r && { left: r.left, top: r.top, right: r.right, bottom: r.bottom }; };
  return {
    open: s.open, tv: __tv.state, controls: Boolean(p?.controlsVisible), route: ${ROUTER}.getCurrent(),
    word: (s.words?.[s.at] ?? []).map((n) => n.textContent).join(""), popup: s.popup?.innerText ?? "", scrolls: s.most > 4,
    box: box(s.popup), line: s.open ? box(s.words?.[s.at]?.[0]?.closest(".ASS-dialogue, .player-html-subtitle-glyphs")) : null,
    left: document.querySelectorAll(".nuvigo-words").length, panel: Boolean(document.querySelector(".nuvigo-panel")),
  };
})()`;

class Check {
  constructor(name, tv) {
    Object.assign(this, { name, tv, passed: 0, failed: [] });
  }

  ok(what, right, seen) {
    if (right) this.passed += 1;
    else this.failed.push(`${this.name}: ${what}${seen === undefined ? "" : `, but ${JSON.stringify(seen).slice(0, 600)}`}`);
  }

  look() {
    return this.tv.js(LOOK);
  }

  /** Waits until the screen is as it should be, and says what it was like instead. */
  async see(what, right, seconds = 2) {
    const end = Date.now() + seconds * 1000;
    let seen = await this.look();
    while (!right(seen) && Date.now() < end) {
      await sleep(30);
      seen = await this.look();
    }
    this.ok(what, right(seen), seen);
    return seen;
  }

  async keys(names) {
    for (const key of names.split(" ")) {
      const [name, held] = key.split("*");
      await this.tv.key(name, Number(held ?? 0));
      await sleep(45);
    }
  }

  /** Goes to a line of the video, which then stays for a while. */
  async line(i, later = 0.3, lines = LINES) {
    const { tv } = this;
    await tv.js(`NuvigoTV.close({ resume: true }); __tv.speed = 0.04; __tv.at = ${(at(i) + later) * 1000}; __tv.since = Date.now(); if (__tv.state !== "PLAYING") NuvigoTV.player().togglePause({ focusControls: false }); NuvigoTV.player().setControlsVisible(false); 0`);
    await tv.until(`NuvigoTV.lines.at(-1)?.text.startsWith(${JSON.stringify(lines[i].slice(0, 6).split("\n")[0])}) && NuvigoTV.lines.at(-1).gone === undefined && NuvigoTV.lines.at(-1).tokens && !NuvigoTV.player().controlsVisible && __tv.state === "PLAYING"`, 6, `line ${i}`);
  }

  async set(values) {
    await this.tv.js(`Promise.all(Object.entries(${JSON.stringify(values)}).map(([key, value]) => NuvigoTV.set(key, value))).then(() => 0)`);
  }
}

const EACH_LINE = (at(1) - at(0)) * 1000;
const above = (s) => s.box && s.line && s.box.bottom <= s.line.top + 2 && s.box.top >= 0 && s.box.left >= 0 && s.box.right <= 1920;

const parts = {
  /** The remote: the word that is marked, the popup, and what the video does. */
  async words(check) {
    const { tv } = check;
    await check.line(0);
    const split = await tv.js(`NuvigoTV.lines.at(-1).tokens.map((t) => t.text).join("|")`);
    check.ok("the line is split into its words", split === "困っている|人|を|見る|と|助けたく|なる|んだ", split);

    await check.keys("up");
    const first = await check.see("up pauses and shows the first word", (s) => s.open && s.tv === "PAUSED" && !s.controls && s.word === "困っている" && s.popup.includes("困る"));
    check.ok("the popup has the meaning and how common the word is", /to be troubled/.test(first.popup) && /Everyday\s*400/.test(first.popup), first.popup);
    check.ok("the popup is above the line and fits", above(first) && !first.scrolls, first);
    const pitch = await tv.js(`[...document.querySelectorAll(".nuvigo-popup .reading > *")].map((n) => n.textContent + (n.classList.contains("high") ? "+" : "") + (n.classList.contains("drop") ? "!" : "")).join(" ")`);
    check.ok("the reading shows its accent", pitch === "こ ま+! る 2", pitch);
    const line = await tv.js(`["top", "left", "borderTopWidth"].map((name) => parseFloat(getComputedStyle(document.querySelector(".nuvigo-popup .reading i.high"), "::before")[name]))`);
    check.ok("with a line above the high part", line[0] < 0 && line[1] === 0 && line[2] > 0, line);
    await tv.picture("word");

    const seen = [];
    for (let i = 0; i < 5; i++) {
      await check.keys("right");
      seen.push((await check.look()).word);
    }
    check.ok("right goes on, passes over particles and starts again", seen.join("|") === "人|見る|助けたく|なる|困っている", seen);
    await check.keys("right*12");
    await check.see("holding right stops at the last word", (s) => s.word === "なる");
    await check.keys("left");
    await check.see("left goes back", (s) => s.word === "助けたく");

    for (const [name, key] of [["OK", "ok"], ["Back", "back"], ["Play/Pause", "toggle"], ["Play", "play"]]) {
      await check.line(0);
      await check.keys(`up ${key}`);
      await sleep(350);
      await check.see(`${name} goes on with the video`, (s) => !s.open && !s.left && s.tv === "PLAYING" && !s.controls && s.route === "player");
    }

    await check.line(1);
    await check.line(2);
    await check.keys("up");
    const two = await check.see("a subtitle of two lines", (s) => s.word === "お前" && s.popup.includes("you"));
    check.ok("the popup covers none of the two lines", above(two), two);
    await check.keys("left");
    await check.see("left of the first word is the line before", (s) => s.word === "形見" && s.tv === "PAUSED");
    await check.keys("right");
    await check.see("and right comes back", (s) => s.word === "お前");

    await check.line(0);
    await tv.js(`__tv.at = ${(at(0) + 3.4) * 1000}; __tv.since = Date.now(); 0`);
    await tv.until(`NuvigoTV.lines.at(-1).gone`, 3, "the line to go");
    await check.keys("up");
    await check.see("a line that has just gone can still be opened", (s) => s.open && s.word === "困っている");
    await check.keys("ok");
    await tv.js(`NuvigoTV.lines.at(-1).gone -= 60; 0`);
    await check.line(0);
    await check.keys("up");
    await check.see("a line that is said again can be opened", (s) => s.open && s.word === "困っている");

    await check.line(0);
    await tv.js(`__tv.at = ${(at(4) + 0.3) * 1000}; __tv.since = Date.now(); 0`);
    await tv.until(`NuvigoTV.lines.at(-1).gone`, 3, "the English line");
    await tv.js(`NuvigoTV.lines.length = 0`);
    await check.keys("up");
    await check.see("without a Japanese line up is Nuvio's own", (s) => !s.open && s.controls);

    await check.line(0);
    await check.keys("ok");
    await check.see("OK shows Nuvio's controls", (s) => s.controls && s.tv === "PAUSED" && !s.open);
    await check.keys("up up");
    await check.see("up from the progress bar opens the words", (s) => s.open && !s.controls && s.word === "困っている");
    await check.keys("back");
    await sleep(350);
    await check.see("a video that was paused before stays paused", (s) => !s.open && s.tv === "PAUSED" && s.controls);
    await check.keys("back");
    await check.line(0);
    await check.keys("ok right right ok");
    await check.see("the button in the player opens the words", (s) => s.open && s.word === "困っている" && !s.controls);
    await check.keys("up up left ok");
  },

  /** Subtitles with a design of their own, and a sign at the top. */
  async ass(check) {
    const { tv } = check;
    await check.line(2);
    const drawn = await tv.js(`document.querySelectorAll("#playerAssSubtitles .ASS-dialogue").length`);
    check.ok("the sign and the line are drawn", drawn === 2, drawn);
    await check.keys("up");
    const first = await check.see("up marks the first word of what is said", (s) => s.open && s.word === "お前");
    check.ok("the popup stays with the line, not with the sign", above(first) && first.box.top > 300, first);
    await check.keys("right right right right right");
    await check.see("words on both sides of a line break are apart", (s) => s.word === "こと");
    await check.keys("right*14");
    const sign = await check.see("the sign has words too", (s) => s.word === "前" && s.popup.includes("front"));
    check.ok("the popup is under the sign", sign.box && sign.box.top >= sign.line.bottom - 2, sign);

    // A song that is drawn syllable by syllable.
    await check.keys("ok");
    const looked = await tv.js(`(async () => {
      const { dictionary, lines } = NuvigoTV, { split } = dictionary, box = document.getElementById("playerAssSubtitles");
      const node = box.querySelector(".ASS-dialogue").cloneNode(true);
      let count = 0;
      dictionary.split = function () { count += 1; return split.apply(this, arguments); };
      box.append(node);
      for (let i = 1; i <= 20; i++) { node.textContent = "桜の花が咲く道を歩いてゆけば君に会える".slice(0, i); await new Promise((done) => setTimeout(done, 60)); }
      const during = count;
      await new Promise((done) => setTimeout(done, 500));
      const out = [during, count, lines.at(-1).text.includes("君に会える"), Boolean(lines.at(-1).tokens)];
      dictionary.split = split;
      node.remove();
      return out;
    })()`);
    check.ok("text that changes all the time is looked up when it stays", looked[0] === 0 && looked[1] === 1 && looked[2] && looked[3], looked);

    // Nuvio draws it higher while its controls are there.
    const top = (where) => tv.js(`[...document.querySelectorAll("${where} .ASS-dialogue")].at(-1).getBoundingClientRect().top`);
    await tv.js(`NuvigoTV.player().setControlsVisible(true); __tv.speed = 1; __tv.at = ${(at(3) - 0.3) * 1000}; __tv.since = Date.now(); 0`);
    await tv.until(`NuvigoTV.lines.at(-1).text.startsWith("食べ") && Object.assign(__tv, { at: __tv.at + (Date.now() - __tv.since) * __tv.speed, since: Date.now(), speed: 0.04 })`, 4, "the next line");
    await sleep(300);
    const high = await top("#playerAssSubtitles");
    await tv.js("NuvigoTV.player().setControlsVisible(false); 0");
    await sleep(600);
    const low = await top("#playerAssSubtitles");
    await check.keys("up");
    await check.see("its words", (s) => s.open && s.word === "食べられなかった");
    check.ok("the marked line is where the line was", high < low - 20 && Math.abs((await top(".nuvigo-line")) - low) < 1, [high, low, await top(".nuvigo-line")]);

    // Two lines that are two texts, the lower one first in the file.
    await check.keys("ok");
    await check.line(5);
    const order = await tv.js(`NuvigoTV.lines.at(-1).text`);
    check.ok("two texts above each other are read from top to bottom", order === "魔王を倒すまでは、\n国に帰れない", order);
    await check.keys("up");
    await check.see("the first word is in the upper one", (s) => s.word === "魔王");
    for (const word of ["国", "魔王"]) {
      for (let i = 0; i < 8 && (await check.look()).word !== word; i++) await check.keys(word === "国" ? "right" : "left");
      check.ok(`the arrows get to ${word}`, (await check.look()).word === word, await check.look());
      const free = await tv.js(`(() => { const box = NuvigoTV.state.popup.getBoundingClientRect(); return [box.bottom, ...[...document.querySelectorAll(".nuvigo-line .ASS-dialogue")].map((n) => n.getBoundingClientRect().top)]; })()`);
      check.ok(`the popup of ${word} is clear of both`, free.length === 3 && free.slice(1).every((top) => top > free[0] - 14), free);
    }
  },

  /** A second subtitle at the other end of the picture. */
  async two(check) {
    const { tv } = check;
    const PLACES = `(() => {
      const of = (where) => { const all = [...document.querySelectorAll(where)].filter((n) => n.textContent.trim() && getComputedStyle(n).visibility !== "hidden").map((n) => n.getBoundingClientRect()).filter((r) => r.height); return all.length ? { top: Math.min(...all.map((r) => r.top)), bottom: Math.max(...all.map((r) => r.bottom)), left: Math.min(...all.map((r) => r.left)), right: Math.max(...all.map((r) => r.right)) } : null; };
      const G = ".player-html-subtitle-glyphs", second = document.querySelector(".nuvigo-second");
      return { said: second && !second.classList.contains("hidden") ? second.querySelector(G)?.textContent : "", second: of(".nuvigo-second " + G), main: of("#playerHtmlSubtitles " + G), held: of(".nuvigo-line " + G), box: of(".nuvigo-popup:not(.empty)"), word: (NuvigoTV.state.words?.[NuvigoTV.state.at] ?? []).map((n) => n.textContent).join(""), last: NuvigoTV.lines.at(-1)?.text, id: NuvigoTV.second.id };
    })()`;
    const places = async (what, right, seconds = 3) => {
      const end = Date.now() + seconds * 1000;
      let seen = await tv.js(PLACES);
      while (!right(seen) && Date.now() < end) {
        await sleep(40);
        seen = await tv.js(PLACES);
      }
      check.ok(what, right(seen), seen);
      return seen;
    };
    const low = (r) => r && r.top > 700 && r.bottom <= 1080;
    const high = (r) => r && r.bottom < 380 && r.top >= 0;
    const apart = (a, b) => !a || !b || a.bottom <= b.top + 2 || b.bottom <= a.top + 2 || a.right <= b.left || b.right <= a.left;

    await check.line(0);
    await sleep(700);
    await places("there is none unless somebody wants it", (s) => !s.id && !s.second && low(s.main));
    await check.set({ second: true });
    await places("the English line is at the top, the original one at the bottom", (s) => s.said === ENGLISH[0] && high(s.second) && low(s.main));
    await check.line(3);
    await places("it goes on with the video", (s) => s.said === ENGLISH[3]);
    await tv.picture("two");
    const looks = await tv.js(`["#playerHtmlSubtitles", ".nuvigo-second"].map((w) => { const c = getComputedStyle(document.querySelector(w + " .player-html-subtitle-glyphs")); return [c.fontSize, c.color, c.fontFamily].join("|"); })`);
    check.ok("both look the same", looks[0] === looks[1], looks);
    await check.keys("up");
    await places("only the Japanese line has words, and the popup covers neither", (s) => s.word === "食べられなかった" && s.last === LINES[3] && s.box && apart(s.box, s.held) && apart(s.box, s.second));
    await check.keys("ok");

    await check.set({ original: "top" });
    await places("they change places", (s) => high(s.main) && low(s.second));
    await check.keys("up");
    await places("the popup is under the line at the top", (s) => s.word === "食べられなかった" && high(s.held) && s.box?.top >= s.held.bottom - 2 && apart(s.box, s.second));
    await tv.picture("two-swapped");
    await check.keys("ok");

    // The line that is read makes room for the next one, downwards.
    await check.set({ pause: false });
    await check.line(0);
    await check.keys("up");
    await places("a word is open while the video goes on", (s) => s.held && s.box);
    await tv.js(`__tv.at = ${(at(1) + 0.3) * 1000}; __tv.since = Date.now(); 0`);
    await places("the next line comes above the one that is read", (s) => s.last === LINES[1] && s.main && s.held && s.main.bottom <= s.held.top + 2 && s.box.top >= s.held.bottom - 2);
    await check.keys("ok");
    await check.set({ pause: true });

    await check.line(3);
    await tv.js("NuvigoTV.nextSecond(); 0");
    await places("another version of the same language", (s) => s.said === `Again: ${ENGLISH[3]}`);
    await check.set({ secondLanguage: "fr" });
    await places("an empty file is passed over, and the original goes back to its place", (s) => !s.id && !s.second && low(s.main));
    await check.set({ secondLanguage: "ja" });
    await places("the language that is learned is no translation of itself, so it is the one of the meanings", (s) => s.said === ENGLISH[3] && low(s.second));
    await check.set({ secondLanguage: "fr" });
    await places("and there is none again", (s) => !s.id && !s.second && low(s.main));
    await check.set({ secondLanguage: "en" });
    await places("it comes back", (s) => s.said === ENGLISH[3] && low(s.second));
    await check.set({ second: false });
    await places("and goes when it is switched off", (s) => !s.id && !s.second && low(s.main));
    tv.problems = tv.problems.filter((p) => !p.includes("the subtitle is empty"));
  },

  /** Lines that are out of sight until their words are opened, or until the video waits. */
  async hidden(check) {
    const { tv } = check;
    const SEEN = `(() => {
      const G = ".player-html-subtitle-glyphs", there = (where) => [...document.querySelectorAll(where)].filter((n) => getComputedStyle(n).visibility !== "hidden" && n.getClientRects().length).map((n) => n.textContent).join("|");
      return { main: there("#playerHtmlSubtitles " + G), second: there(".nuvigo-second:not(.nuvigo-line) " + G), held: there(".nuvigo-line " + G), word: (NuvigoTV.state.words?.[NuvigoTV.state.at] ?? []).map((n) => n.textContent).join(""), popup: Boolean(document.querySelector(".nuvigo-popup:not(.empty)")) };
    })()`;
    const see = async (what, right, seconds = 3) => {
      const end = Date.now() + seconds * 1000;
      let s = await tv.js(SEEN);
      while (!right(s) && Date.now() < end) {
        await sleep(40);
        s = await tv.js(SEEN);
      }
      check.ok(what, right(s), s);
    };
    const said = LINES[3];
    await check.line(3);
    await see("a subtitle is there at first", (s) => s.main === said);
    await check.set({ showMain: "words" });
    await see("the main one can be hidden", (s) => !s.main && !s.held);
    await tv.picture("hidden");
    await check.keys("up");
    await see("the button brings it up, with the popup", (s) => s.held === said && s.word === "食べられなかった" && s.popup);
    await tv.picture("hidden-words");
    await check.keys("ok");
    await see("and it goes again", (s) => !s.main && !s.held && !s.popup);

    await check.set({ second: true, showSecond: "words" });
    await tv.until("NuvigoTV.second.id", 4, "the second subtitle");
    await sleep(700);
    await see("both can be hidden", (s) => !s.main && !s.second);
    await check.keys("up");
    await see("both come up with the words", (s) => s.held === said && s.second === ENGLISH[3] && s.popup);
    await check.keys("ok");
    await see("and go together", (s) => !s.main && !s.second && !s.held);

    await check.set({ showMain: "always", showSecond: "paused" });
    await see("only one of them can be hidden", (s) => s.main === said && !s.second);
    await tv.js("NuvigoTV.player().togglePause({ focusControls: false }); 0");
    await see("while the video waits it is there", (s) => s.second === ENGLISH[3]);
    await tv.js("NuvigoTV.player().togglePause({ focusControls: false }); 0");
    await see("and then it is gone", (s) => !s.second);
    await tv.js("NuvigoTV.player().openSubtitleDialog(); 0");
    await see("Nuvio's menu for subtitles shows them", (s) => s.main === said);
    await check.keys("back");

    // The words are in the second one.
    await check.set({ showMain: "always", showSecond: "words" });
    await tv.js(`NuvigoTV.player().selectFirstSubtitleOptionForLanguage("en", { focusOptions: false })`);
    await check.line(3);
    await see("the second one is Japanese, and hidden", (s) => s.main === ENGLISH[3] && !s.second && !s.held);
    await check.keys("up");
    await see("the button brings that one up", (s) => s.held === said && s.word === "食べられなかった" && s.popup && s.main === ENGLISH[3]);
    await tv.picture("hidden-second");
    await check.keys("ok");

    // Nothing is hidden that could not come back.
    await check.set({ second: false, showMain: "words" });
    await see("a subtitle without words is never hidden", (s) => s.main === ENGLISH[3]);
    await tv.js(`NuvigoTV.player().selectFirstSubtitleOptionForLanguage("ja", { focusOptions: false })`);
    await check.line(3);
    await see("one with words is", (s) => !s.main);
    await check.set({ button: "off" });
    await see("but not when there is no button for them", (s) => s.main === said);
    await check.set({ button: "up", showMain: "always", showSecond: "always" });
  },

  /** Both subtitles are inside of the file, and there is one of an addon too. */
  async menu(check) {
    await chooseMain(check);
  },

  async menuass(check) {
    await chooseMain(check);
  },

  async twofile(check) {
    const { tv } = check;
    const asked = [];
    const time = (s) => new Date(s * 1000).toISOString().slice(11, 23);
    let late = 0; // seconds in the video whose piece never comes
    const service = createServer((ask, answer) => {
      const q = new URL(ask.url, "http://x").searchParams;
      const [from, to] = [Number(q.get("startSeconds")), Number(q.get("endSeconds"))];
      if (late && from === late) return;
      asked.push([ask.url.split("?")[0], q.get("trackOrdinal"), from, to, q.get("url")]);
      const lines = Array.from({ length: 300 }, (_, i) => [i * 4 + 1, `Inside, line ${i + 1}.`]).filter(([at]) => at + 3 > from && at < to);
      answer.writeHead(200, { "content-type": "application/json", "access-control-allow-origin": "*" });
      answer.end(JSON.stringify({ returnValue: true, windowStartSeconds: from, windowEndSeconds: to, body: `WEBVTT\n\n${lines.map(([at, text]) => `${time(at)} --> ${time(at + 3)}\n${text}\n`).join("\n")}` }));
    });
    await new Promise((done) => service.listen(2715, "127.0.0.1", done));
    try {
      const said = (text, seconds = 3) => tv.until(`document.querySelector(".nuvigo-second .player-html-subtitle-glyphs")?.textContent === ${JSON.stringify(text)}`, seconds, text).then(() => true, () => false);
      await tv.js(`{ const { TizenEngineFsService: s } = __NUVIO_SHARED_MODULES__["js/platform/tizen/tizenEngineFsService.js"]; s.ensureStarted = async () => ({ status: "success" }); s.getLocalBaseUrls = () => ["http://127.0.0.1:2710"]; } 0`);
      await tv.js(`__tv.at = 1300; __tv.since = Date.now(); __tv.speed = 0.04; NuvigoTV.player().embeddedSubtitleTracks = []; NuvigoTV.set("second", true); 0`);
      await sleep(1500);
      check.ok("it waits until Nuvio has looked into the file", (await tv.js("NuvigoTV.second.id")) === "", await tv.js("NuvigoTV.second.title"));
      await tv.js(`{ const p = NuvigoTV.player(); p.embeddedSubtitleTracks = [["ja", 0], ["en", 1]].map(([language, i]) => ({ embeddedTrackIndex: i, sourceTrackId: i + 3, sourceTrackOrdinal: i, codec: "S_TEXT/UTF8", language })); p.invalidateTrackDialogCaches(); } 0`);
      check.ok("the track in the file is taken, not the one of the addon", await said("Inside, line 1."), await tv.js("NuvigoTV.second.title"));
      await sleep(700);
      const [first, next] = asked;
      check.ok("a short piece of the file is read first, and then the one after it", first[0] === "/embedded-text" && first[1] === "1" && first[2] <= 1 && first[3] - first[2] === 15 && first[4].endsWith("/video.mkv") && next?.[2] === first[3] && next[3] - next[2] === 60 && asked.length === 2, asked);
      await tv.js("__tv.at = 601300; __tv.since = Date.now(); 0");
      check.ok("after a jump the piece there is read", (await said("Inside, line 151.")) && asked[2][2] === 601, asked);
      await sleep(1200);
      const before = asked.length;
      await tv.js("__tv.at = 625300; __tv.since = Date.now(); 0");
      check.ok("the next one is there already, and nothing is read again", (await said("Inside, line 157.", 1)) && before === 4 && asked.length === 4, asked);
      await tv.js("__tv.at = 661300; __tv.since = Date.now(); 0");
      check.ok("lines go on over the ends of the pieces", (await said("Inside, line 166.", 1)) && (await sleep(800), asked.length === 5) && asked[4][2] === asked[3][3], asked);
      late = 901;
      await tv.js("__tv.at = 901300; __tv.since = Date.now(); 0");
      await sleep(1000);
      await tv.js("__tv.at = 1001300; __tv.since = Date.now(); 0");
      check.ok("a piece that does not come holds up nothing after the next jump", await said("Inside, line 251.", 2), asked);
    } finally {
      service.close();
      service.closeAllConnections();
    }
  },

  /** Two subtitles where the first one has a design of its own. */
  async twoass(check) {
    const { tv } = check;
    const PLACES = `(() => { const r = (n) => { const b = n.getBoundingClientRect(); return [Math.round(b.top), Math.round(b.bottom)]; }; const second = document.querySelector(".nuvigo-second .player-html-subtitle-glyphs"); return { main: [...document.querySelectorAll("#playerAssSubtitles .ASS-dialogue")].map((n) => [n.textContent.slice(0, 3), ...r(n)]), second: second ? r(second) : null }; })()`;
    const clear = (s) => s.second && s.main.every(([, top, bottom]) => bottom <= s.second[0] + 4 || top >= s.second[1] - 4);
    await check.set({ second: true });
    await check.line(2);
    await tv.until(`document.querySelector(".nuvigo-second .player-html-subtitle-glyphs")`, 4, "the second subtitle");
    await sleep(600);
    let s = await tv.js(PLACES);
    check.ok("it is at the top and clear of the sign there", clear(s) && s.second[1] < 420, s);
    await tv.picture("two-styled");
    await check.set({ original: "top" });
    await sleep(700);
    s = await tv.js(PLACES);
    check.ok("the line goes to the top, the second one to the bottom", s.main.every(([, , bottom]) => bottom < 420) && s.second[0] > 700, s);
    await check.keys("up");
    const seen = await check.see("its words open there", (l) => l.open && l.word && l.box);
    check.ok("the popup is under the line", seen.box && seen.box.top >= seen.line.bottom - 4, seen);
    await check.keys("ok");
    await check.line(5);
    await sleep(900);
    s = await tv.js(PLACES);
    const [a, b] = s.main;
    check.ok("two texts of one line stay above each other", s.main.length === 2 && Math.min(a[1], b[1]) < 100 && (a[2] <= b[1] + 6 || b[2] <= a[1] + 6) && Math.max(a[2], b[2]) < 420, s);
  },

  /** The TV starts only at the next key picture, here one every ten seconds. */
  async jumps(check) {
    const { tv } = check;
    await tv.js("__tv.keys = 10000; __tv.speed = 1; 0");
    const set = await tv.js(`__tv.calls.filter(([name]) => name === "setBufferingParam").map(([, given]) => given.join(" "))`);
    check.ok("a source opens with a small buffer", set.some((s) => /RESUME .* 2$/.test(s)) && set.some((s) => /PLAY .* 2$/.test(s)), set);
    const place = (seconds) => tv.js(`__tv.at = ${seconds * 1000}; __tv.since = Date.now(); NuvigoTV.player().setControlsVisible(false); 0`);
    const now = () => tv.js("__tv.now() / 1000");
    await place(243);
    await sleep(400);
    for (const most of [231.5, 222.5]) {
      await check.keys("left");
      await sleep(900);
      const seen = await now();
      check.ok("back goes back", seen <= most && seen > most - 13, seen);
    }
    await place(243);
    await sleep(400);
    await check.keys("right");
    await sleep(900);
    const seen = await now();
    check.ok("forward goes forward", seen >= 253 && seen < 263, seen);
  },

  /** What the TV leaves out of the sound after a pause is there, because it goes back while the words are read. */
  async sound(check) {
    const { tv } = check;
    check.ok("the line is only played again for who wants it", !(await tv.js("NuvigoTV.settings.again")));
    await tv.js("NuvigoTV.set('again', true); 0");
    for (const [name, wait] of [["read", 900], ["closed at once", 0]]) {
      await tv.js("__tv.keys = 2500; 0");
      await check.line(2, 1.6);
      await tv.js("__tv.speed = 1; __tv.calls.length = 0; 0");
      await check.keys("up");
      await tv.until(`__tv.state === "PAUSED" && NuvigoTV.state.open`, 2, "the video to wait");
      const line = await tv.js("NuvigoTV.state.line.text");
      await sleep(wait);
      const stood = (await tv.js("NuvigoTV.state.line.start")) + 1.6;
      check.ok(`${name}: the words of the line stay, and the video does not move`, (await tv.js("NuvigoTV.state.line?.text")) === line && (await tv.js(`__tv.state === "PAUSED" && !__tv.calls.some(([name]) => name === "seekTo")`)));
      const began = Date.now();
      await check.keys("back");
      await tv.until(`__tv.state === "PLAYING"`, 3, "the video to go on");
      const took = Date.now() - began;
      const from = await tv.js(`__tv.at / 1000`);
      check.ok(`${name}: it goes on from an earlier place`, from <= stood - 0.3 && from > stood - 8, [from, stood]);
      check.ok("and soon", took < 1500, took);
      await check.see(`${name}: without the controls`, (s) => !s.open && !s.controls);
    }
    // Somebody who had paused the video themselves finds it as it was.
    await tv.js("__tv.keys = 0; 0");
    await check.line(2);
    await tv.js("NuvigoTV.player().togglePause({ focusControls: false }); NuvigoTV.player().setControlsVisible(false); __tv.calls.length = 0; NuvigoTV.open(); 0");
    await sleep(400);
    await check.keys("back");
    await sleep(300);
    check.ok("a video that was waiting already stays where it is", (await tv.js(`__tv.state === "PAUSED" && !__tv.calls.some(([name]) => name === "seekTo")`)));
  },

  /** Somebody who learns nothing has Nuvio as it is, and nothing is loaded for them. */
  async none(check) {
    const { tv } = check;
    await tv.until("NuvigoTV.ready", 10, "the study tools");
    const preferred = () => tv.js(`NuvigoTV.shared("data/local/playerSettingsStore").PlayerSettingsStore.get().subtitleStyle.preferredLanguage`);
    check.ok("it is the first choice", (await tv.js("NuvigoTV.settings.language")) === "none");
    check.ok("nothing is loaded", await tv.js(`!NuvigoTV.dictionary && !performance.getEntriesByType("resource").some((r) => /forms-|jiten|nihongo/i.test(r.name))`), await tv.js(`[Boolean(NuvigoTV.dictionary), ...performance.getEntriesByType("resource").map((r) => r.name).filter((n) => /forms-|jiten|nihongo/i.test(n))]`));
    check.ok("Nuvio chooses its own subtitles", (await preferred()) === "en", await preferred());
    await tv.js("NuvigoTV.player().setControlsVisible(false); 0");
    await check.keys("up");
    await check.see("up is Nuvio's own", (s) => !s.open && !s.panel && s.controls);
    const buttons = await tv.js("NuvigoTV.player().getControlDefinitions().map((c) => c.action).filter((a) => /nuvigo/.test(a))");
    check.ok("there is no button of ours", !buttons.length, buttons);
    await tv.js("NuvigoTV.player().openSubtitleDialog(); 0");
    await sleep(300);
    check.ok("and Nuvio's menu has no second subtitle", await tv.js(`NuvigoTV.player().subtitleDialogVisible && !document.querySelector(".nuvigo-tabs")`));
    await tv.picture("menu");
    await tv.js("NuvigoTV.player().closeSubtitleDialog?.(); 0");
    await check.keys("back");
    const rows = () => tv.js(`(NuvigoTV.panel.open(), [...document.querySelectorAll(".nuvigo-panel h3, .nuvigo-panel .nuvigo-row")].map((n) => n.innerText.split(String.fromCharCode(10))[0]).join("|"))`);
    const few = await rows();
    check.ok("the settings have the language and what is left", /Language you learn/.test(few) && /Tracking/.test(few) && !/Dictionaries|Second subtitle|Recommendations/.test(few), few);
    await tv.picture("settings");
    await tv.js("NuvigoTV.panel.close(); 0");

    // Everything comes with a language, without a restart.
    await check.set({ language: "ja" });
    const problems = await tv.js(`(async () => { const item = { id: "JMdict", url: location.origin + "/dictionaries/JMdict.zip", bytes: 1e6 }; await NuvigoTV.download(item); NuvigoTV.set("hints", 3); return item.problem ?? ""; })()`);
    check.ok("a dictionary can be added", !problems, problems);
    check.ok("Nuvio chooses the subtitles of the language", (await preferred()) === "ja", await preferred());
    // The next video begins with them. In this one somebody chooses them.
    await tv.js(`{ const p = NuvigoTV.player(); p.applySubtitleEntry(p.collectSubtitleOptionItems().find((o) => o.languageKey === "ja").entry); } 0`);
    await tv.until("NuvigoTV.lines.at(-1)?.tokens", 6, "the first line of a subtitle that was switched on");
    await sleep(500);
    await check.line(0);
    await check.keys("up");
    await check.see("up opens the words now", (s) => s.open && s.word === "困っている");
    await check.set({ language: "none" });
    await check.see("and without a language they are gone", (s) => !s.open);
    await tv.js(`if (__tv.state !== "PLAYING") NuvigoTV.player().togglePause({ focusControls: false }); NuvigoTV.player().setControlsVisible(false); 0`);
    await sleep(800);
    await check.keys("up");
    await check.see("up is Nuvio's own again", (s) => !s.open && s.controls);
    check.ok("so are the subtitles", (await preferred()) === "en", await preferred());

    const again = async () => {
      await tv.js("location.reload(); 0");
      await sleep(300);
      await tv.until("globalThis.NuvigoTV?.ready", 15, "the app to start again");
      return tv.js("NuvigoTV.settings.language");
    };
    check.ok("that stays after a restart, whatever dictionaries there are", (await again()) === "none");
    await tv.js(`localStorage.removeItem("nuvigo.study"); 0`);
    check.ok("dictionaries from before there was a choice are Japanese", (await again()) === "ja");
    await tv.js(`localStorage.setItem("nuvigo.study", '{"skip":true}'); 0`);
    check.ok("and so are settings", (await again()) === "ja");
  },

  /** A dictionary that has only the shorter word tells what it knows: 存分 for 存分に. */
  async shorter(check) {
    const { tv } = check;
    const sections = () => tv.js(`[...document.querySelectorAll(".nuvigo-popup section")].map((n) => [n.querySelector("header b").textContent, [...n.querySelectorAll(".dictionary")].map((d) => d.textContent).join("+")].join(": ")).join(" | ")`);
    const others = () => tv.js(`[...document.querySelectorAll(".nuvigo-popup .other b")].map((n) => n.textContent).join("|")`);
    const wanted = [
      ["存分に", "存分に: JMdict | 存分: 見本国語辞典", "", "思いのまま"],
      ["一緒に", "一緒に: JMdict+見本国語辞典", "一緒", "ともに"],
      ["持って来る", "持って来る: JMdict | 持つ: 見本国語辞典", "", "手に取る"],
    ];
    for (const [i, [word, entries, lines, text]] of wanted.entries()) {
      await check.line(i, 0.3, SHORTER);
      await check.keys("up");
      const seen = await check.see(`${word} is one word`, (s) => s.word === word && s.popup.includes(text));
      check.ok(`${word} with what each dictionary has`, (await sections()) === entries, await sections());
      check.ok(`and ${lines || "nothing"} in a line`, (await others()) === lines, await others());
      check.ok("the popup fits", above(seen) && !seen.scrolls, seen);
      if (!i) await tv.picture("shorter");
    }
    // 上 is read in another way in 上がる, so it is no part of it.
    await check.line(3, 0.3, SHORTER);
    await check.keys("up right");
    await check.see("上がる stays alone", (s) => s.word === "上がる");
    check.ok("without 上", (await sections()) === "上がる: JMdict" && !(await others()).includes("上"), [await sections(), await others()]);
    // With the bilingual one switched off there is still something to read.
    await check.keys("ok");
    await tv.js(`NuvigoTV.changeDictionaries((all) => all.map((d) => (d.id === "JMdict" ? { ...d, on: false } : d))).then(() => 0)`);
    await check.line(1, 0.3, SHORTER);
    await check.line(0, 0.3, SHORTER);
    await check.keys("up");
    await check.see("存分 stands for 存分に", (s) => s.word === "存分に" && s.popup.includes("思いのまま"));
    check.ok("as the entry itself", (await sections()) === "存分: 見本国語辞典", await sections());
  },

  /** Styled subtitles after a jump back, with the remote and in one go. */
  async back(check) {
    const { tv } = check;
    const drawn = () => tv.js(`[...document.querySelectorAll("#playerAssSubtitles .ASS-dialogue")].map((n) => n.textContent)`);
    const go = (seconds) => tv.js(`(() => { const p = NuvigoTV.player(); p.setControlsVisible(false); p.suppressControlsForHiddenSeek(); p.seekPlaybackSeconds(${seconds}, { jump: true }); })()`);
    await tv.js("__tv.speed = 1; 0");
    for (const [from, to] of [[7, 0], [5, 3], [3, 1]]) {
      await go(at(from) + 1);
      await sleep(700);
      check.ok(`line ${from} is there`, (await drawn()).some((text) => LINES[from].startsWith(text.slice(0, 4))), await drawn());
      await go(at(to) + 0.5);
      await sleep(700);
      check.ok(`line ${to} is there after a jump back`, (await drawn()).some((text) => LINES[to].startsWith(text.slice(0, 4))), await drawn());
      check.ok("and once", (await drawn()).length === 1, await drawn());
    }
    await sleep(EACH_LINE);
    check.ok("the next line comes after it", (await drawn()).some((text) => LINES[2].startsWith(text.slice(0, 4))), await drawn());
  },

  /** The video goes on while words are looked up. */
  async running(check) {
    const { tv } = check;
    const jump = (i) => tv.js(`__tv.at = ${(at(i) + 0.3) * 1000}; __tv.since = Date.now(); 0`);
    const rows = () => tv.js(`(() => {
      const of = (where) => [...document.querySelectorAll(where + " .ASS-dialogue")].filter((n) => getComputedStyle(n).visibility !== "hidden").map((n) => n.getBoundingClientRect()).filter((r) => r.top > 400);
      const most = (list, name, pick) => (list.length ? pick(...list.map((r) => r[name])) : null);
      const held = of(".nuvigo-line"), live = of("#playerAssSubtitles");
      return { held: most(held, "bottom", Math.max), top: most(held, "top", Math.min), live: most(live, "top", Math.min), box: NuvigoTV.state.popup?.getBoundingClientRect().bottom, text: NuvigoTV.state.line?.text };
    })()`);
    await check.set({ pause: false });
    await check.line(1);
    await check.keys("up right");
    await check.see("the words open and the video goes on", (s) => s.open && s.tv === "PLAYING" && s.word === "剣");
    await sleep(300);
    check.ok("the line is there once", (await rows()).live === null && (await tv.js("__tv.state")) === "PLAYING", await rows());
    await jump(3);
    await tv.until(`NuvigoTV.lines.at(-1).text.startsWith("食べ")`, 4, "the next line");
    await sleep(120);
    const both = await rows();
    check.ok("the next line has its place, the marked one is above it, and the popup above both", both.live && both.held <= both.live + 14 && both.box <= both.top + 14 && both.text.startsWith("この剣"), both);
    check.ok("the word stays", (await check.look()).word === "剣");
    await tv.picture("running");
    await check.keys("right right right right");
    await check.see("after the last word comes the next line", (s) => s.word === "食べられなかった");
    const next = await rows();
    check.ok("which is in its own place again", next.live === null && Math.abs(next.top - both.live) < 2, [both, next]);
    await check.keys("toggle");
    await check.see("Play/Pause pauses and the popup stays", (s) => s.open && s.tv === "PAUSED" && !s.controls);
    await check.keys("toggle");
    await check.see("and goes on", (s) => s.open && s.tv === "PLAYING" && !s.controls);
    await check.keys("ok");
    await check.see("OK closes it", (s) => !s.open && !s.left && s.tv === "PLAYING" && !s.controls);
    check.ok("the subtitles are Nuvio's again", !(await tv.js(`document.documentElement.className.includes("nuvigo-")`)));
  },

  /** Subtitles that the TV's own player reads from the file. */
  async inside(check) {
    const { tv } = check;
    const drawn = () => tv.js(`[...document.querySelectorAll("#playerHtmlSubtitles:not(.hidden) .player-html-subtitle-glyphs")].map((n) => n.textContent)`);
    // As the arrow keys do it: Nuvio's controls stay away.
    const go = (seconds) => tv.js(`(() => { const p = NuvigoTV.player(); p.setControlsVisible(false); p.suppressControlsForHiddenSeek(); p.seekPlaybackSeconds(${seconds}); })()`);
    await tv.until(`NuvigoTV.lines.length`, 8, "a line from the TV's player");
    await go(at(1) - 0.5);
    await tv.until(`NuvigoTV.lines.at(-1).text.startsWith("この剣") && NuvigoTV.lines.at(-1).tokens`, 4, "the second line");
    const text = await drawn();
    check.ok("the zero at the end is not a line of its own", text.length === 1 && text[0] === LINES[1], text);
    await check.keys("up right");
    await check.see("its words can be chosen, also right after a jump", (s) => s.open && s.word === "剣" && s.tv === "PAUSED");
    await sleep(3600);
    await check.keys("ok");
    await sleep(250);
    check.ok("it is still there after a long pause", (await drawn()).length === 1, await drawn());
    const gone = await tv.until(`!document.querySelector("#playerHtmlSubtitles:not(.hidden) .player-html-subtitle-glyphs") && __tv.at + Date.now() - __tv.since`, 4, "the end of the line").catch((error) => error.message);
    check.ok("and goes when the video is past it", gone > (at(1) + 2.8) * 1000 && gone < (at(1) + 3.6) * 1000, gone);
    await go(at(2) - 0.5);
    await tv.until(`NuvigoTV.lines.at(-1).text.startsWith("お前")`, 4, "the third line");
    await go(at(0) + 3.2);
    await sleep(500);
    check.ok("it goes when the video jumps back", (await drawn()).length === 0, await drawn());
    await tv.js(`NuvigoTV.player().togglePause(); 0`);
    await sleep(300);
  },

  /** Every setting changes what it says. */
  async settings(check) {
    const { tv } = check;
    const start = { button: "up", start: "first", skip: true, again: false, pointer: "off", size: "medium", meanings: 3 };
    const size = async () => tv.js(`(() => { const s = NuvigoTV.state.popup; return s ? parseFloat(getComputedStyle(s.querySelector("li, .other")).fontSize) : 0; })()`);
    const with_ = async (values, keys) => {
      await tv.js("NuvigoTV.close({ resume: true }); 0");
      await check.set({ ...start, ...values });
      await check.line(0);
      if (keys) await check.keys(keys);
    };
    await with_({ button: "down" }, "down");
    await check.see("button: down opens the words", (s) => s.open);
    await with_({ button: "down" }, "up");
    await check.see("button: up is Nuvio's own again", (s) => !s.open && s.controls);
    await with_({ button: "off" }, "up");
    await check.see("button: none leaves both to Nuvio", (s) => !s.open && s.controls);
    await with_({ start: "rare" }, "up");
    await check.see("start: with the rarest word", (s) => s.word === "困っている" || s.word === "助けたく");
    await with_({ skip: false }, "up right right");
    await check.see("skip: particles are words too", (s) => s.word === "を");
    await with_({ again: true });
    for (const [keys, jumps] of LG ? [[0, 1]] : [[0, 1], [2500, 2]]) {
      await check.line(2);
      const said = await tv.js(`__tv.keys = ${keys}; __tv.calls.length = 0; NuvigoTV.lines.at(-1).start`);
      await check.keys("up");
      await check.see("again: the words are open", (s) => s.open && s.tv === "PAUSED" && !s.controls && s.popup);
      await sleep(500);
      check.ok("again: the video does not move meanwhile", await tv.js(`__tv.state === "PAUSED" && !__tv.calls.some(([name]) => name === "seekTo")`));
      const stood = await tv.js("__tv.now() / 1000");
      await check.keys("ok");
      await tv.until(`__tv.calls.some(([name]) => name === "play")`, 4, "the video to go on");
      const [from, times] = await tv.js(`[__tv.now() / 1000, __tv.calls.filter(([name]) => name === "seekTo").length]`);
      check.ok(`again: from an earlier place, with a key picture ${keys ? "now and then" : "everywhere"}`, from < (keys ? stood : said) && from > said - 4 && times <= jumps, [said, stood, from, times]);
      await check.see("again: the video goes on", (s) => !s.open && s.tv === "PLAYING" && !s.controls);
    }
    await tv.js("__tv.keys = 0");
    const sizes = [];
    for (const name of ["small", "medium", "large"]) {
      await with_({ size: name }, "up");
      sizes.push(await size());
      const s = await check.look();
      check.ok(`size: ${name} fits`, above(s) && !s.scrolls, s);
    }
    check.ok("size: each is larger than the one before", sizes[0] < sizes[1] && sizes[1] < sizes[2], sizes);
    // The dictionaries.
    const shown = () => tv.js(`[...document.querySelectorAll(".nuvigo-popup .chip.dictionary")].map((n) => n.textContent).join()`);
    const use = async (...ids) => {
      await tv.js(`NuvigoTV.changeDictionaries((all) => all.map((d) => ({ ...d, on: ${JSON.stringify(ids)}.includes(d.id) }))).then(() => 0)`);
      await sleep(150);
    };
    const every = await tv.js("NuvigoTV.dictionaries.map((d) => d.id)");
    await with_({}, "up");
    check.ok("both dictionaries explain the word, in their order", (await shown()) === "JMdict,見本国語辞典", await shown());
    await use("JMdict", "Everyday", "Accents");
    check.ok("a popup that is open follows", (await shown()) === "JMdict" && (await check.look()).word === "困っている", await shown());
    await use("見本国語辞典", "Everyday", "Accents");
    await with_({}, "up");
    const alone = await check.look();
    check.ok("without JMdict the Japanese one finds the words", (await shown()) === "見本国語辞典" && !/troubled/.test(alone.popup) && alone.popup.startsWith("こまる") && above(alone), alone);
    await tv.js(`NuvigoTV.changeDictionaries((all) => { window.kept = all[0]; return all.slice(1); }).then(() => 0)`);
    await with_({}, "up right");
    check.ok("it also does when it is the only one", (await shown()) === "見本国語辞典" && (await check.look()).word !== "", await check.look());
    const bare = await tv.js("NuvigoTV.lines.at(-1).tokens.map((t) => t.text).join()");
    check.ok("and finds conjugated words", bare.startsWith("困っている,人") && bare.includes("見る"), bare);
    await tv.js(`NuvigoTV.download({ id: "JMdict", url: location.origin + "/dictionaries/JMdict.zip", bytes: 1e6 }).then(() => NuvigoTV.changeDictionaries((all) => [all.at(-1), ...all.slice(0, -1)])).then(() => 0)`);
    await use(...every);
    await with_({}, "up");
    const often = () => tv.js(`[...document.querySelectorAll(".nuvigo-popup .chip.frequency")].map((n) => n.textContent.split(" ")[0]).join()`);
    check.ok("two frequency lists", (await often()) === "Everyday,Novels", await often());
    await use(...every.filter((id) => id !== "Accents" && id !== "Everyday"));
    await with_({}, "up");
    const other = await tv.js(`[...document.querySelectorAll(".nuvigo-popup .reading i")].map((n) => n.className).join("|")`);
    check.ok("the next one for the accent when the first is off", other.startsWith("high drop"), other);
    check.ok("and one frequency list", (await often()) === "Novels", await often());
    await use("JMdict");
    await with_({ meanings: 1 }, "up");
    const less = await tv.js(`["li", ".high", ".chips"].map((n) => document.querySelectorAll(".nuvigo-popup section " + n).length)`);
    check.ok("meanings, pitch and frequency can be left out", less.join() === "1,0,0", less);
    await use(...every);

    // The panel next to the video.
    await with_({}, "ok");
    await tv.until(`document.activeElement?.dataset?.action === "playPause"`, 2, "the controls");
    for (let i = 0; i < 9 && (await tv.js(`document.activeElement?.dataset?.action`)) !== "nuvigoSettings"; i++) await check.keys("right");
    // Nuvio 2.0.0 took a picture away that our button had borrowed, and the button was empty.
    const signs = await tv.js(`Promise.all([...document.querySelectorAll(".player-control-btn")].map(async (button) => {
      const sign = button.querySelector(".player-control-icon"), from = sign?.src || sign?.style.webkitMaskImage.replace(/^url\\(["']?|["']?\\)$/g, "");
      const image = Object.assign(new Image(), { src: from });
      return button.dataset.action + (from && (await image.decode().then(() => image.naturalWidth, () => 0)) ? "" : " has no picture");
    }))`);
    check.ok("every button in the player has its picture", signs.includes("nuvigoWords") && signs.includes("nuvigoSettings") && !signs.some((s) => s.includes("no picture")), signs);
    await tv.picture("buttons");
    await check.keys("ok");
    await check.see("the button in the player opens the settings", (s) => s.panel && !s.controls);
    await check.keys("down down down down ok");
    const kept = await tv.js(`JSON.parse(localStorage.getItem("nuvigo.study")).skip`);
    check.ok("OK changes a setting, which is kept", kept === false, kept);
    await check.keys("right");
    check.ok("right does as well", (await tv.js(`NuvigoTV.settings.skip`)) === true);
    await tv.picture("panel");
    const place = () => tv.js(`(() => { const [panel, row] = [".nuvigo-panel", ".nuvigo-panel .nuvigo-row.on"].map((n) => document.querySelector(n).getBoundingClientRect()); return [panel.top, innerWidth - panel.right, innerHeight - panel.bottom, row.top, innerHeight - row.bottom].map(Math.round); })()`);
    const right = (seen) => seen.slice(0, 3).join() === "0,0,0" && seen[3] >= 0 && seen[4] >= 0;
    check.ok("it stays at the right edge", right(await place()), await place());
    await check.keys("up up up up up up");
    check.ok("also with the last rows, which it scrolls to", right(await place()) && (await tv.js(`document.querySelector(".nuvigo-panel").scrollTop`)) > 0, await place());
    await check.keys("down down down down down down");
    await check.keys("up up up ok");
    const title = () => tv.js(`document.querySelector(".nuvigo-panel h2")?.textContent`);
    check.ok("the dictionaries have their own page", (await title()) === "Dictionaries", await title());
    await tv.picture("panel-dictionaries");
    await check.keys("down ok down down ok");
    await sleep(200);
    check.ok("one is moved down", (await tv.js("NuvigoTV.dictionaries[0].id")) === "見本国語辞典" || (await tv.js(`NuvigoTV.dictionaries.filter((d) => d.kind === "words").map((d) => d.id).join()`)) === "見本国語辞典,JMdict", await tv.js("NuvigoTV.dictionaries.map((d) => d.id)"));
    await tv.picture("panel-one");
    await check.keys("up ok");
    await sleep(200);
    check.ok("and up again", (await tv.js(`NuvigoTV.dictionaries.filter((d) => d.kind === "words")[0].id`)) === "JMdict");
    await check.keys("back");
    check.ok("Back goes to the page before", (await title()) === "Dictionaries", await title());
    await check.keys("back back");
    await sleep(200);
    await check.see("Back closes only the settings", (s) => !s.panel && s.route === "player" && s.tv === "PAUSED");
  },

  /** The section in Nuvio's settings. */
  async page(check) {
    const { tv } = check;
    await tv.js(`${ROUTER}.navigate("settings"); 0`);
    await tv.until(`document.querySelector('[data-section="about"]')`, 10, "Nuvio's settings");
    await sleep(400);
    const sections = await tv.js(`[...document.querySelectorAll("[data-section]")].map((n) => n.dataset.section)`);
    check.ok("it is the one before About", sections.at(-2) === "nuvigo" && sections.length > 8, sections);
    for (let i = 0; i < 25 && (await tv.js(`document.activeElement?.dataset?.section`)) !== "nuvigo"; i++) await check.keys("down");
    await check.keys("right down down down down");
    const focus = () => tv.js(`document.activeElement?.innerText.replace(/\\s+/g, " ") ?? ""`);
    check.ok("the remote gets to a switch", (await focus()).startsWith("Skip particles"), await focus());
    await check.keys("ok");
    await sleep(250);
    check.ok("OK turns it off", (await tv.js(`NuvigoTV.settings.skip`)) === false);
    check.ok("and stays on it", (await focus()).startsWith("Skip particles"), await focus());
    await check.keys("up up ok");
    await sleep(350);
    await check.keys("down ok");
    await sleep(350);
    check.ok("a list has the choices", (await tv.js(`NuvigoTV.settings.button`)) === "down", await tv.js(`NuvigoTV.settings`));
    check.ok("the row shows the new value", /Down/.test(await focus()), await focus());
    await tv.picture("page");
    await check.keys("up ok");
    await sleep(300);
    const text = await tv.js(`document.body.innerText`);
    check.ok("the page of the dictionaries lists all of them", DICTIONARIES.every(({ id }) => text.includes(id)), text);
    await tv.picture("page-dictionaries");
    const order = (kind) => tv.js(`NuvigoTV.dictionaries.filter((d) => d.kind === "${kind}").map((d) => (d.on ? "" : "-") + d.id).join()`);
    const to = async (name) => {
      for (let i = 0; i < 20 && !(await focus()).startsWith(name); i++) await check.keys("down");
      check.ok(`the remote gets to ${name}`, (await focus()).startsWith(name), await focus());
    };
    await to("Novels");
    await check.keys("ok");
    await sleep(300);
    await tv.picture("page-one");
    await to("Move up");
    await check.keys("ok");
    await sleep(400);
    check.ok("Move up changes the order", (await order("frequency")) === "Novels,Everyday", await order("frequency"));
    check.ok("and stays there", (await focus()).startsWith("Move up"), await focus());
    await check.keys("up ok");
    await sleep(400);
    check.ok("a switch turns it off", (await order("frequency")) === "-Novels,Everyday", await order("frequency"));
    await to("Delete");
    await check.keys("ok");
    await sleep(300);
    check.ok("Delete asks first", (await focus()).startsWith("Press OK again") && (await order("frequency")).includes("Novels"), await focus());
    await check.keys("ok");
    await sleep(500);
    check.ok("then it is gone", (await order("frequency")) === "Everyday" && !(await tv.js("document.body.innerText")).includes("Novels"), await order("frequency"));
    const left = await tv.js(`new Promise((done) => { const o = indexedDB.open("nuvigo_dictionaries"); o.onsuccess = () => { const r = o.result.transaction("files").objectStore("files").getAllKeys(); r.onsuccess = () => done([...new Set(r.result.map((k) => k.split("/")[0]))].length - 1); }; })`);
    check.ok("with its files", left === DICTIONARIES.length - 1, left);
    await check.keys("back");
    await sleep(300);
    check.ok("Back goes to the first page", /Choosing words/i.test(await tv.js("document.body.innerText")) && (await focus()).startsWith("Dictionaries"), await focus());
    await check.keys("left up");
    await sleep(300);
    check.ok("the section above is Nuvio's again", /Advanced/.test(await tv.js(`document.querySelector(".settings-content, .settings-panel, main, body").innerText`)));
  },

  /** Nuvio's own page for tracking: AniList is one of its services, and the trackers of the study tools are below. */
  async services(check) {
    const { tv } = check;
    const quiet = ["log", "info", "warn"].map((name) => [name, console[name]]);
    for (const [name] of quiet) console[name] = () => {};
    const service = tvService(folder);
    const own = await trackers();
    try {
      await tv.until(SERVICE, 8, "Nuvio's service");
      await tv.js(`Object.assign(NuvigoTV.places, ${JSON.stringify(own.places)}); ${ROUTER}.navigate("settings"); 0`);
      await tv.until(`document.querySelector('[data-section="trakt"]')`, 10, "Nuvio's settings");
      await sleep(400);
      const focus = () => tv.js(`document.activeElement?.innerText.replace(/\\s+/g, " ") ?? ""`);
      const to = async (name, key = "down") => {
        for (let i = 0; i < 30 && !(await focus()).startsWith(name); i++) await check.keys(key);
        check.ok(`the remote gets to ${name}`, (await focus()).startsWith(name), await focus());
      };
      for (let i = 0; i < 25 && (await tv.js(`document.activeElement?.dataset?.section`)) !== "trakt"; i++) await check.keys("down");
      await check.keys("right");
      await to("AniList");
      const cards = () => tv.js(`[...document.querySelectorAll(".settings-trakt-card-title")].map((n) => n.textContent)`);
      check.ok("AniList comes after Nuvio's services, and then the trackers of the study tools", (await cards()).slice(0, 3).join() === "Accounts,Study tool trackers,When it counts, for NihongoTracker and AniList", await cards());
      check.ok("it is not connected", /Not connected/.test(await focus()), await focus());
      await tv.picture("services");
      await check.keys("ok");
      const seen = [];
      await tv.until(`document.querySelector(".nuvigo-address")?.textContent.includes(":")`, 8, "the code after one press");
      await tv.picture("connect-anilist");
      const typed = await tv.js(`document.querySelector(".nuvigo-address").textContent`);
      const phone = await tv.page(`http://${typed.replace(/^[^:]+/, "127.0.0.1")}`, anilistWeb(seen));
      const said = await phone.until(`document.querySelector("#anilist output")?.textContent.startsWith("Connected") && document.querySelector("#anilist output").textContent`, 12, "the phone to come back from AniList").catch(async (e) => `${e.message}: ${await phone.js("location.href + document.body.innerText")}`);
      check.ok("a phone goes to AniList and back by itself, and the TV is connected", /as lister/.test(said) && (await tv.js("NuvigoTV.settings.trackToken")) === TOKEN, [said, seen]);
      check.ok("the key does not stay in the address", !(await phone.js("location.href")).includes(TOKEN), await phone.js("location.href"));
      check.ok("and is in no request to the web", !seen.some((address) => address.includes(TOKEN)), seen);
      await phone.leave();
      await tv.until(`!document.querySelector(".nuvigo-address")`, 5, "the code to go away").then(() => check.ok("the code goes away by itself", true), (e) => check.ok("the code goes away by itself", false, e.message));
      await sleep(400);
      const shown = () => tv.js(`document.querySelector(".settings-tracking-panel")?.innerText ?? ""`);
      check.ok("the page says whose list it is", /AniList\s+Connected as lister\s+Connected/.test(await shown()), await shown());
      check.ok("the remote stays with it", (await focus()).startsWith("AniList"), await focus());
      await tv.picture("services-connected");
      await to("Connect NihongoTracker");
      await check.keys("ok");
      const logs = await fromPhone(tv, "nihongotracker");
      check.ok("NihongoTracker is connected with its key", /as tester/.test(await logs.send(KEY)));
      await logs.leave();
      await tv.until(`!document.querySelector(".nuvigo-address")`, 5, "the code to go away");
      await sleep(400);
      check.ok("the remote stays there, too", (await focus()).startsWith("Log in NihongoTracker"), await focus());
      await to("Private logs");
      await check.keys("ok");
      await sleep(300);
      check.ok("its switches work there", (await tv.js("NuvigoTV.settings.trackPrivate")) === true && (await focus()).startsWith("Private logs"), await focus());
      await tv.picture("services-study");
      await to("If the outro is not known");
      await check.keys("ok");
      await sleep(400);
      await check.keys("up ok");
      await sleep(400);
      check.ok("and its lists", (await tv.js("NuvigoTV.settings.trackPercent")) === 85, await tv.js("NuvigoTV.settings.trackPercent"));
      await to("AniList", "up");
      await check.keys("ok");
      await sleep(400);
      await tv.picture("services-disconnect");
      check.ok("another press asks before it disconnects", (await focus()) === "Cancel", await focus());
      await check.keys("up ok");
      await sleep(500);
      check.ok("AniList can be disconnected", (await tv.js("NuvigoTV.settings.trackToken")) === "" && /^AniList.*Not connected/.test(await focus()), await focus());
      // The same on the page of the study tools, without AniList.
      await check.keys("left");
      for (let i = 0; i < 25 && (await tv.js(`document.activeElement?.dataset?.section`)) !== "nuvigo"; i++) await check.keys("down");
      await check.keys("right");
      await to("Tracking");
      await check.keys("ok");
      await sleep(400);
      const page = await tv.js(`document.body.innerText`);
      check.ok("the study tools have the same page, without the account of AniList", /Log in NihongoTracker/.test(page) && !/Connect AniList/.test(page), page);
      await tv.picture("services-page");
      check.ok("nothing else was asked for", !own.wrong.length, own.wrong);
      // A mistake of ours leaves Nuvio's page as it is.
      await tv.js(`NuvigoTV.anilistState = NuvigoTV.trackingRows = () => { throw new Error("on purpose"); }; 0`);
      const without = await tv.js(`${ROUTER}.getCurrentScreen().renderTrackingSection()`);
      check.ok("a mistake of ours leaves Nuvio's page as it is", without.includes("MDBList") && !without.includes("Study tool"), without.slice(0, 300));
      tv.problems.length = 0;
    } finally {
      own.end();
      service.onStop();
      for (const [name, fn] of quiet) console[name] = fn;
    }
  },

  home: (check) => home(check, { folder, fromPhone, settings }),

  /** German instead of Japanese: the words, their forms, and what else follows the language. */
  async german(check) {
    const { tv } = check;
    const prefers = () => tv.js(`__NUVIO_SHARED_MODULES__["js/data/local/playerSettingsStore.js"].PlayerSettingsStore.get().subtitleStyle.preferredLanguage`);
    check.ok("Nuvio prefers Japanese subtitles at first", (await prefers()) === "ja", await prefers());
    await tv.js(`__tv.at = ${at(0) * 1000 + 300}; __tv.speed = 0.04; __tv.since = Date.now(); 0`);
    await sleep(500);
    await check.keys("up");
    await check.see("with Japanese a German line has no words", (s) => !s.open);
    await check.keys("back");
    await check.set({ language: "de" });
    check.ok("then Nuvio prefers German ones", (await prefers()) === "de", await prefers());
    await tv.until(`NuvigoTV.dictionary.using.main?.id === "Wiktionary de-en"`, 5, "the German dictionary");
    await tv.js(`NuvigoTV.player().selectFirstSubtitleOptionForLanguage("de", { focusOptions: false })`);
    await check.line(1, 0.3, GERMAN);
    await check.line(0, 0.3, GERMAN);
    const split = await tv.js(`NuvigoTV.lines.at(-1).tokens.map((t) => t.text).join("|")`);
    check.ok("the line is split at its spaces", split === "Er|ging|gestern|mit|Freunden|aus", split);
    await check.keys("up");
    const first = await check.see("the verb is found with its part at the end, and small words are passed over", (s) => s.open && /ausgehen/.test(s.popup) && /to go out/.test(s.popup) && s.word === "ging");
    check.ok("the popup says what kind of word and form it is, and has the verb alone below", /verb/.test(first.popup) && /preterite/.test(first.popup) && /gehen verb to go/.test(first.popup.replace(/\s+/g, " ")) && above(first), first);
    await tv.picture("german");
    await check.keys("right right");
    await check.see("a noun has its gender", (s) => s.word === "Freunden" && /noun, masculine/.test(s.popup) && /dative plural/.test(s.popup));
    await check.keys("ok");
    await tv.js(`NuvigoTV.panel.open("dictionaries"); 0`);
    await sleep(300);
    const page = await tv.js(`document.querySelector(".nuvigo-panel").innerText`);
    check.ok("the page has the German one, and the others at the end", /Wiktionary de-en[^]*For other languages[^]*JMdict[^]*CC-CEDICT/i.test(page), page);
    await tv.picture("german-dictionaries");
    await check.keys("back back");
    await check.set({ language: "en" });
    await sleep(400);
    check.ok("with English there are no words in German, and a free one is offered", !(await tv.js(`Boolean(NuvigoTV.current())`)) && (await tv.js(`NuvigoTV.freeDictionaries().map((d) => d.id).join()`)) === "Wiktionary simple English");
    const all = await tv.js(`(() => { const out = []; for (const of of Object.keys(NuvigoTV.languages)) { NuvigoTV.settings.language = of; for (const [to] of NuvigoTV.explainedIn()) { NuvigoTV.settings.explainedIn = to; out.push([of, to, ...NuvigoTV.freeDictionaries().map((d) => d.id)].join(" ")); } } return out; })()`);
    check.ok("every language has one to offer for each explanation", all.length > 80 && all.every((text) => text.split(" ").length > 2) && all.includes("ja de JMdict German JMnedict") && all.includes("zh en CC-CEDICT Wiktionary zh-en Wiktionary zh-zh") && all.includes("de en Wiktionary de-en"), all);
  },

  async chinese(check) {
    const { tv } = check;
    await check.set({ language: "zh" });
    await tv.until(`NuvigoTV.dictionary.using.main?.id === "CC-CEDICT"`, 5, "the Chinese dictionary");
    await check.line(1, 0.3, CHINESE);
    const le = await tv.js(`NuvigoTV.lines.at(-1).tokens.at(-1).entries.map((e) => e.reading).join("|")`);
    check.ok("a particle has its usual reading first", le === "le|liǎo", le);
    await check.line(0, 0.3, CHINESE);
    const split = await tv.js(`NuvigoTV.lines.at(-1).tokens.map((t) => t.text).join("|")`);
    check.ok("the line is split into its words", split === "我们|在|学习|中文", split);
    await check.keys("up right"); // 在 is passed over
    const seen = await check.see("the popup has pinyin above the word", (s) => s.word === "学习" && /xuéxí/.test(s.popup) && /to learn/.test(s.popup));
    check.ok("and is above the line", above(seen), seen);
    await tv.picture("chinese");
  },

  /** A mouse over the words. */
  async mouse(check) {
    const { tv } = check;
    const move = (x, y) => tv.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
    const place = (text) => tv.js(`(() => {
      const line = NuvigoTV.state.copy ?? NuvigoTV.lines.at(-1).box, walk = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode(); n; n = walk.nextNode()) { const i = n.data.indexOf(${JSON.stringify(text)}); if (i < 0) continue;
        const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 1); const b = r.getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; }
    })()`);
    await check.line(0);
    await move(...(await place("見")));
    await sleep(250);
    await check.see("without the setting a pointer does nothing", (s) => !s.open && s.tv === "PLAYING");
    await check.set({ pointer: "mouse" });
    await move(5, 5);
    await check.line(0);
    await move(...(await place("見")));
    await check.see("over a word the video waits and its popup is there", (s) => s.open && s.word === "見る" && s.tv === "PAUSED");
    await move(...(await place("助")));
    await check.see("the next word", (s) => s.word === "助けたく");
    await move(5, 5);
    await check.see("it goes on when the pointer has left", (s) => !s.open && s.tv === "PLAYING", 3);
  },

  /** A phone that shows the words, through the service of Nuvio that runs on the TV. */
  async phone(check) {
    const { tv } = check;
    const quiet = ["log", "info", "warn"].map((name) => [name, console[name]]);
    for (const [name] of quiet) console[name] = () => {};
    const service = tvService(folder);
    try {
      await tv.until(SERVICE, 8, "Nuvio's service");
      await check.line(0);
      await check.set({ pointer: "phone" });
      await tv.js(`NuvigoTV.showPhone(); 0`);
      const address = await tv.until(`document.querySelector(".nuvigo-code small")?.textContent`, 10, "the address for the phone");
      await sleep(300);
      const code = await tv.js(`(() => { const c = document.querySelector(".nuvigo-code canvas"); const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let dark = 0; for (let i = 0; i < d.length; i += 4) dark += d[i] < 90 && d[i + 3] > 200; return dark / (d.length / 4); })()`);
      check.ok("the code to scan is drawn", code > 0.15 && code < 0.7, code);
      await tv.picture("code");
      await check.keys("back");
      check.ok("Back takes the code away", !(await tv.js(`Boolean(document.querySelector(".nuvigo-code"))`)) && (await check.look()).route === "player");

      const phone = await tv.page(address.replace(/\/\/[^:]+:/, "//127.0.0.1:"));
      await check.line(0);
      const shown = await phone.until(`document.querySelectorAll("#line b").length === 8 && document.getElementById("line").textContent`, 6, "the words on the phone");
      check.ok("the phone shows the line", shown === LINES[0], shown);
      await phone.js(`[...document.querySelectorAll("#line b")].find((n) => n.textContent === "助けたく").click()`);
      await check.see("a word that is tapped opens on the TV", (s) => s.open && s.word === "助けたく" && s.tv === "PAUSED", 3);
      const marked = await phone.until(`document.querySelector("#line b.on")?.textContent`, 3, "the mark on the phone");
      check.ok("and is marked on the phone", marked === "助けたく", marked);
      await phone.js(`document.getElementById("go").click()`);
      await check.see("Continue goes on", (s) => !s.open && s.tv === "PLAYING", 3);
      await phone.js(`[...document.querySelectorAll("#line b")].find((n) => n.textContent === "を").click()`);
      await check.see("a particle can be tapped too", (s) => s.open && s.word === "を", 3);
      await phone.until(`!document.getElementById("go").disabled`, 3, "the button on the phone");
      await phone.js(`document.getElementById("go").click()`);
      await check.see("and Continue goes on again", (s) => !s.open && s.tv === "PLAYING", 3);
      const drag = (type, x, y) => phone.js(`(() => { const pad = document.getElementById("pad"); const t = new Touch({ identifier: 1, target: pad, clientX: ${x}, clientY: ${y} }); pad.dispatchEvent(new TouchEvent("${type}", { touches: "${type}" === "touchend" ? [] : [t], changedTouches: [t], bubbles: true, cancelable: true })); })()`);
      await drag("touchstart", 100, 300);
      for (let i = 1; i < 6; i++) await drag("touchmove", 100 + i * 4, 300);
      await drag("touchend", 120, 300);
      const dot = await tv.until(`((x) => x > 985 && x)(document.querySelector(".nuvigo-dot")?.getBoundingClientRect().left)`, 3, "the pointer on the TV").catch((error) => error.message);
      check.ok("dragging moves a pointer on the TV", typeof dot === "number", dot);
      await phone.leave();
    } finally {
      service.onStop();
      for (const [name, own] of quiet) console[name] = own;
    }
  },

  /** Nuvigo comes without dictionaries. */
  async adding(check) {
    const { tv } = check;
    const quiet = ["log", "info", "warn"].map((name) => [name, console[name]]);
    for (const [name] of quiet) console[name] = () => {};
    const service = tvService(folder);
    const list = () => tv.js("NuvigoTV.dictionaries.map((d) => d.id).join()");
    try {
      await tv.until(SERVICE, 8, "Nuvio's service");
      const line = () => tv.js(`NuvigoTV.player().setControlsVisible(false); __tv.speed = 0.04; __tv.at = 1300; __tv.since = Date.now(); if (__tv.state !== "PLAYING") NuvigoTV.player().togglePause({ focusControls: false }); 0`).then(() => sleep(300));
      await line();
      check.ok("there are none", (await list()) === "", await list());
      await check.keys("up");
      const text = () => tv.js(`document.querySelector(".nuvigo-panel")?.innerText ?? ""`);
      await check.see("up opens the page for them, and the video waits", (s) => s.panel && s.tv === "PAUSED" && !s.controls);
      check.ok("it says what to do", /no dictionaries for Japanese yet/.test(await text()) && /JMdict/.test(await text()), await text());
      await tv.picture("none");
      await check.keys("back");
      await sleep(200);
      const main = await text();
      await check.keys("back");
      await check.see("Back leaves it, and the video goes on", (s) => !s.panel && s.tv === "PLAYING");
      check.ok("by way of the first page", /Study tools/.test(main), main);

      // One that the TV downloads.
      await tv.js(`Object.assign(NuvigoTV.freeDictionaries()[0], { url: location.origin + "/missing.zip" }); 0`);
      await line();
      await check.keys("up down down down ok"); // past the language, "Add" and what it is explained in
      await tv.until(`/the download failed/.test(document.querySelector(".nuvigo-panel").innerText)`, 5, "the reason why a download failed");
      await tv.js(`Object.assign(NuvigoTV.freeDictionaries()[0], { url: location.origin + "/dictionaries/JMdict.zip" }); 0`);
      await check.keys("ok");
      await tv.until(`NuvigoTV.dictionaries.length === 1 && !/Download/.test(document.querySelector(".nuvigo-panel").innerText.split("JMnedict")[0].split("Free")[1] ?? "")`, 8, "the download");
      check.ok("a free one is downloaded", (await list()) === "JMdict", await list());
      await check.keys("back back");
      await line();
      await check.keys("up");
      await check.see("and explains the words at once", (s) => s.open && s.word === "困っている" && /to be troubled/.test(s.popup));
      await check.keys("ok");

      // One from a phone or a computer.
      await tv.js("NuvigoTV.showAdd(); 0");
      const typed = await tv.until(`(document.querySelector(".nuvigo-address")?.textContent.includes(":")) && document.querySelector(".nuvigo-address").textContent`, 8, "the address");
      check.ok("the address is short enough to type", /^[\d.]+:\d+\/[a-z]{5}$/.test(typed), typed);
      await sleep(200);
      await tv.picture("add");
      if (process.env.OLDER) return; // from here on it is about the phone, which is no older than others
      const page = await tv.page(`http://${typed.replace(/^[^:]+/, "127.0.0.1")}`);
      await page.until(`document.querySelector("#list")?.innerText === "JMdict"`, 6, "the page to say what the TV has");
      const choose = (items) => page.js(`(() => {
        const all = new DataTransfer();
        for (const [name, text] of ${JSON.stringify(items)}) all.items.add(new File([Uint8Array.from(atob(text), (c) => c.charCodeAt(0))], name));
        const input = document.getElementById("files");
        input.files = all.files;
        input.dispatchEvent(new Event("change"));
      })()`);
      const free = await page.js(`[...document.querySelectorAll("#free a")].map((a) => a.textContent + " " + a.href.split("/").pop()).join()`);
      check.ok("the page has links to the free ones", free === "JMdict JMdict.zip,JMnedict JMnedict.zip", free);
      const rest = DICTIONARIES.filter(({ id }) => id !== "JMdict");
      await choose([...rest.map(({ id, zip }) => [`${id}.zip`, zip.toString("base64")]), ["holiday.zip", Buffer.from("nothing of use").toString("base64")]]);
      const notes = await page.until(`!document.querySelector("progress") && document.querySelectorAll("#jobs li").length === ${rest.length + 1} && document.getElementById("jobs").innerText`, 15, "all files to be sent");
      check.ok("the page says which ones are on the TV", rest.every(({ id }) => notes.includes(`${id} is on the TV`)), notes);
      check.ok("and what is wrong with a file", /not a \.zip/.test(notes), notes);
      check.ok("the TV has them in this order", (await list()) === DICTIONARIES.map(({ id }) => id).join(), await list());
      await choose([[`again.zip`, rest[0].zip.toString("base64")]]);
      await page.until(`document.querySelectorAll("#jobs li").length === ${rest.length + 2} && !document.querySelector("progress")`, 8, "the same file again");
      check.ok("a newer edition takes the place of the old one", (await list()) === DICTIONARIES.map(({ id }) => id).join(), await list());
      await page.leave();
      await check.keys("ok");
      check.ok("OK closes the instructions", !(await tv.js(`Boolean(document.querySelector(".nuvigo-add"))`)));

      // Half of a file, as if the phone was gone.
      await tv.js(`NuvigoTV.store.receive(5).then((r) => r.put("k0", new Uint8Array(5))).then(() => 0)`);
      await tv.js("location.reload(); 0");
      await sleep(300);
      await tv.until("globalThis.NuvigoTV?.ready", 15, "the app to start again");
      check.ok("they are there after a restart", (await list()) === DICTIONARIES.map(({ id }) => id).join(), await list());
      const lost = await tv.js(`NuvigoTV.store.tidy().then(() => new Promise((done) => { const o = indexedDB.open("nuvigo_dictionaries"); o.onsuccess = () => { const r = o.result.transaction("files").objectStore("files").getAllKeys(); r.onsuccess = () => done(new Set(r.result.map((k) => k.split("/")[0])).size - 1); }; }))`);
      check.ok("what did not arrive completely is cleared away", lost === DICTIONARIES.length, lost);
    } finally {
      service.onStop();
      for (const [name, own] of quiet) console[name] = own;
    }
  },

  /** Logs in NihongoTracker and AniList, with stand-ins for both. */
  async tracking(check) {
    const { tv } = check;
    const quiet = ["log", "info", "warn"].map((name) => [name, console[name]]);
    for (const [name] of quiet) console[name] = () => {};
    const service = tvService(folder);
    const own = await trackers();
    const until = async (right, seconds = 6) => {
      for (let i = 0; i < seconds * 20 && !right(); i++) await sleep(50);
      return Boolean(right());
    };
    const text = () => tv.js(`document.querySelector(".nuvigo-panel")?.innerText ?? ""`);
    const note = () => tv.js(`document.querySelector(".nuvigo-notes")?.textContent ?? ""`);
    // 24 minutes in some seconds. The outro starts at 22.
    const plays = (id, more, at) => tv.js(`(() => { const p = NuvigoTV.player(); Object.assign(p.params, ${JSON.stringify({ season: null, episode: null, ...more })}, { itemId: ${JSON.stringify(id.split(":").slice(0, id.startsWith("tt") ? 1 : 2).join(":"))}, videoId: ${JSON.stringify(id)} }); p.skipIntervals = [{ type: "ed", startTime: 1325, endTime: 1410 }]; __tv.speed = 0; __tv.at = ${at * 1000}; __tv.since = Date.now(); })(); 0`);
    const run = async (from, to, speed = 120) => {
      await tv.js(`__tv.at = ${from * 1000}; __tv.since = Date.now(); __tv.speed = ${speed}; 0`);
      await tv.until(`__tv.at + (Date.now() - __tv.since) * __tv.speed >= ${to * 1000}`, 25, "the video");
      await tv.js(`__tv.at = ${to * 1000}; __tv.since = Date.now(); __tv.speed = 0; 0`);
      await sleep(2300);
    };
    try {
      await tv.until(SERVICE, 8, "Nuvio's service");
      await tv.js(`Object.assign(NuvigoTV.places, ${JSON.stringify(own.places)}); { const { watching } = NuvigoTV; NuvigoTV.watching = () => { const v = watching(); return v && { ...v, speed: __tv.speed || 1 }; }; } if (__tv.state !== "PLAYING") NuvigoTV.player().togglePause({ focusControls: false }); 0`);

      // The key comes from a phone.
      await tv.js(`NuvigoTV.showAccounts("NihongoTracker"); 0`);
      const phone = await fromPhone(tv, "nihongotracker");
      const wrong = await phone.send("a-wrong-key");
      check.ok("a wrong key is refused", /does not accept/.test(wrong) && !(await tv.js("NuvigoTV.settings.trackKey")), wrong);
      const right = await phone.send(KEY);
      check.ok("the right one is taken, with the name of the account", /as tester/.test(right) && (await tv.js("NuvigoTV.settings.trackKey")) === KEY, right);
      await phone.leave();
      await check.keys("ok");
      await tv.js(`NuvigoTV.set("trackToken", "${TOKEN}"); 0`);

      // An episode that is watched to its outro.
      await plays("tt0000001:2:3", { itemType: "series", season: 2, episode: 3, playerTitle: "Test series" }, 0);
      await run(0, 1290);
      check.ok("nothing is logged before the outro", !own.sent.length && !own.list[102], [own.sent, own.list]);
      await run(1290, 1330);
      check.ok("the episode is logged when its outro starts", await until(() => own.logs.size === 1), [own.sent, own.wrong, await tv.js("NuvigoTV.watching()")]);
      const [log] = own.logs.values();
      check.ok("with what NihongoTracker wants to know", log?.type === "anime" && log.mediaId === "102" && log.description === "作品2" && log.episodes === 1 && log.time <= 23 && log.private === false && log.mediaData.contentId === "102", log);
      check.ok("AniList has the episode of the right season", (await until(() => own.list[102]?.progress === 3)) && own.list[102].status === "CURRENT", own.list);
      await run(1330, 1400);
      check.ok("it is logged once", own.sent.length === 1, own.sent);

      // Only its end, and then by hand.
      await plays("tt0000001:2:4", { itemType: "series", season: 2, episode: 4, playerTitle: "Test series" }, 0);
      await run(0, 200, 60); // for longer than the two seconds between two looks, or its start is not seen
      await run(1340, 1380, 20);
      check.ok("a jump to the end is no episode", own.sent.length === 1 && own.list[102].progress === 3, [own.sent, own.list]);
      const buttons = () => tv.js(`NuvigoTV.player().getControlDefinitions().map((c) => c.action).join()`);
      check.ok("the player has no button for it at first", !(await buttons()).includes("nuvigoLog"));
      await tv.js(`NuvigoTV.set("trackButton", true); 0`);
      check.ok("and one with the setting", (await buttons()).includes("nuvigoLog"), await buttons());
      await tv.js(`NuvigoTV.player().performControlAction("nuvigoLog"); 0`);
      check.ok("it shows what can be logged", /Test series, episode 4[^]*What you have watched\s*Nothing new yet[^]*The whole episode\s*24 min/.test(await text()), await text());
      await tv.picture("log");
      own.down = true;
      await check.keys("down ok");
      check.ok("without a connection the log waits", (await until(() => own.sent.length === 2 && own.list[102].progress === 4)) && own.logs.size === 1 && !(await text()), own.sent);
      check.ok("which the TV says", Boolean(await tv.until(`/kept and sent later/.test(document.querySelector(".nuvigo-notes")?.textContent)`, 3, "the message").catch(() => false)), await note());
      own.down = false;
      await tv.js(`NuvigoTV.panel.open("tracking"); 0`);
      await tv.until(`/tester/.test(document.querySelector(".nuvigo-panel").innerText)`, 4, "the name of the account").then(() => check.ok("the settings say whose account it is", true), async () => check.ok("the settings say whose account it is", false, await text()));
      await tv.picture("tracking");
      await check.keys("up ok");
      check.ok("Send again sends it under the same name", (await until(() => own.logs.size === 2)) && own.sent[1] === own.sent[2], own.sent);
      await tv.js("NuvigoTV.panel.close(); 0");

      // What is no anime, and what is no episode.
      await plays("tmdb:129", { itemType: "movie", playerTitle: "Film" }, 100);
      await sleep(2300);
      await tv.js("NuvigoTV.logNow(true); 0");
      check.ok("a film has its own kind of log", (await until(() => own.logs.size === 3)) && [...own.logs.values()][2].type === "movie" && [...own.logs.values()][2].mediaId === "m129", [...own.logs.values()][2]);
      await sleep(300);
      await plays("tt0000001:2:5", { itemType: "series", season: 2, episode: 5, playerTitle: "Test series" }, 0);
      await tv.js("__tv.duration = 60000; 0");
      await run(0, 58, 8);
      check.ok("a short clip in the place of the video is no episode", own.sent.length === 4 && own.list[102].progress === 4, own.sent);

      const change = (entry, episode, total) => tv.js(`NuvigoTV.listChange(${JSON.stringify(entry)}, ${episode}, ${total}, 1)`);
      check.ok("nothing is taken back in the list", (await change({ status: "COMPLETED", progress: 12 }, 3, 12)) === null && (await change({ status: "CURRENT", progress: 7 }, 7, 12)) === null);
      check.ok("the last episode ends a series, also one that is watched again", JSON.stringify([await change({ status: "CURRENT", progress: 11 }, 12, 12), await change({ status: "REPEATING", progress: 11, repeat: 1 }, 12, 12)]) === '[{"progress":12,"status":"COMPLETED","completedAt":1},{"progress":12,"status":"COMPLETED","repeat":2}]');
      await tv.js("location.reload(); 0");
      await sleep(300);
      await tv.until("globalThis.NuvigoTV?.ready", 15, "the app to start again");
      const kept = await tv.js(`[NuvigoTV.settings.trackKey, JSON.parse(localStorage.getItem("nuvigo.tracking")).viewings["tt0000001:2:3"].NihongoTracker]`);
      check.ok("all of it is there after a restart", kept[0] === KEY && kept[1] === true, kept);
      check.ok("nothing else was asked for", !own.wrong.length, own.wrong);
    } finally {
      own.end();
      service.onStop();
      for (const [name, fn] of quiet) console[name] = fn;
    }
  },

  /** Links from another app, such as a home screen that shows what was watched last. */
  async links(check) {
    const { tv } = check;
    const link = (url) => tv.js(`__tv.control = { data: [{ key: "contentTarget", value: [${JSON.stringify(url)}] }] }; document.dispatchEvent(new Event("visibilitychange")); 0`);
    await tv.js(`(() => { const r = ${ROUTER}; window.went = []; const { navigate } = r; r.navigate = function (route, params) { went.push([route, params]); return navigate.apply(this, arguments); }; })()`);
    await tv.js(`${ROUTER}.navigate("home"); 0`);
    await sleep(300);
    await tv.js("went.length = 0");
    await link("nuvio://detail/series/tt0000002?play=1&s=1&e=3&pos=754000&dur=2820000&t=1700000000001");
    const [route, params] = (await tv.until(`went.find(([route]) => route === "detail")`, 4, "the link to open").catch(() => null)) ?? [];
    check.ok("a card resumes the episode where it was left", route === "detail" && params.autoOpenContinueWatching && params.returnHomeOnBack && params.resumeSeason === 1 && params.resumeEpisode === 3 && params.resumeProgressMs === 754000 && params.resumeDurationMs === 2820000, params);
    await tv.js("went.length = 0");
    await link("nuvio://detail/series/tt0000002?play=1&s=1&e=3&pos=754000&dur=2820000&t=1700000000001");
    await sleep(1300);
    check.ok("the same press is not opened twice", !(await tv.js(`went.some(([route]) => route === "detail")`)), await tv.js("went"));
    await link("nuvio://detail/series/tt0000002?play=1&s=1&e=3&pos=754000&dur=2820000&t=1700000000002");
    check.ok("a new press for the title that is open works", Boolean(await tv.until(`went.find(([route]) => route === "detail")`, 4, "the link").catch(() => null)));
    check.ok("it is remembered over a restart", (await tv.js(`Object.values(localStorage).some((v) => v.includes("1700000000002"))`)));
  },

  /** Whatever is missing, Nuvio plays and its keys work. */
  async trouble(check) {
    const { tv } = check;
    check.ok("a dictionary that cannot be read is said", (await tv.until(`NuvigoTV.problems?.join()`, 5, "the problem").catch(() => "")).includes("words"), await tv.js("NuvigoTV.problems"));
    await tv.js(`NuvigoTV.player().setControlsVisible(false); 0`);
    await sleep(200);
    await check.keys("up");
    await check.see("the video plays and up is Nuvio's own", (s) => !s.open && s.controls && s.tv === "PLAYING");
    await check.keys("ok");
    await check.see("so is OK", (s) => s.tv === "PAUSED");
    await tv.js(`${ROUTER}.navigate("settings"); 0`);
    await tv.until(`document.querySelector('[data-section="nuvigo"]')`, 10, "Nuvio's settings");
    await tv.js(`Object.defineProperty(NuvigoTV, "settings", { get() { throw new Error("changed"); } }); 0`);
    for (let i = 0; i < 25 && (await tv.js(`document.activeElement?.dataset?.section`)) !== "nuvigo"; i++) await check.keys("down");
    check.ok("a page of ours that fails says so", /do not work with this version/.test(await tv.js("document.body.innerText")));
    await check.keys("down");
    const next = await tv.until(`document.activeElement?.dataset?.section === "about" && /About/.test(document.body.innerText)`, 2, "the section below").catch((error) => error.message);
    check.ok("and leaves the others", next === true, next);
  },

  /** How long the keys take with a processor that is six times as slow as this one. */
  async speed(check) {
    const { tv } = check;
    await check.line(0);
    await tv.send("Emulation.setCPUThrottlingRate", { rate: 6 });
    await tv.js(`(() => { const { split } = NuvigoTV.dictionary; window.looked = []; NuvigoTV.dictionary.split = async function (line) { const t = performance.now(); const out = await split.call(this, line); looked.push(Math.round(performance.now() - t)); return out; }; })()`);
    const times = [];
    for (const key of ["up", "right", "right", "right", "right", "left", "left"]) {
      await tv.js(`(() => {
        const was = NuvigoTV.state.popup?.innerHTML;
        window.done = 0;
        const seen = () => { const now = NuvigoTV.state.popup?.innerHTML; if (now && now !== was) requestAnimationFrame(() => (done = performance.now())); else requestAnimationFrame(seen); };
        requestAnimationFrame(seen);
        window.start = performance.now();
      })()`);
      await tv.key(key);
      times.push(Math.round(await tv.until("done && done - start", 4, "the popup")));
      await sleep(150);
    }
    check.ok(`the popup is there at once (${times.join(", ")} ms)`, times[0] < 250 && Math.max(...times.slice(1)) < 120, times);
    for (const i of [1, 2, 3, 5]) await check.line(i);
    const split = await tv.js("looked");
    check.ok(`lines are looked up long before a key is pressed (${split.join(", ")} ms)`, Math.max(...split) < 900, split);
    check.times = `popup ${times.join(", ")} ms; line ${split.join(", ")} ms, with a processor six times as slow`;
  },
};

/** Nuvio's menu for both subtitles, their delays, and which of them has the words. */
async function chooseMain(check) {
  const { tv, name } = check;
  const SEEN = `(() => {
    const text = (where) => { const n = document.querySelector(where); return n && !n.classList.contains("hidden") ? (n.querySelector(".player-html-subtitle-glyphs") ?? n).textContent.trim() : ""; };
    const s = NuvigoTV.state, p = NuvigoTV.player(), d = document.querySelector(".player-subtitle-overlay-grid")?.parentElement;
    const chosen = d && [...d.querySelectorAll(".player-subtitle-options-rail .selected .player-dialog-item-main, .player-subtitle-language-rail .selected .player-dialog-item-main")].map((n) => n.firstChild.textContent);
    return { main: text("#playerHtmlSubtitles") || text("#playerAssSubtitles"), second: text(".nuvigo-second:not(.nuvigo-line)"), open: s.open, word: (s.words?.[s.at] ?? []).map((n) => n.textContent).join(""), popup: Boolean(s.popup && !s.popup.classList.contains("empty")),
      controls: p.controlsVisible, dialog: p.subtitleDialogVisible, tab: d?.querySelector(".nuvigo-tab.on")?.textContent, onTabs: Boolean(d?.querySelector(".nuvigo-tab.focused")), chosen, rail: p.subtitleFocusedRail,
      bar: document.querySelector(".nuvigo-which .on")?.textContent, value: document.querySelector(".player-subtitle-delay-value")?.textContent, delays: [p.subtitleDelayMs || 0, NuvigoTV.second.delay], sync: Boolean(document.querySelector('[data-subtitle-delay-focus="sync"]')), track: NuvigoTV.second.id };
  })()`;
  const see = async (what, right, seconds = 4) => {
    const end = Date.now() + seconds * 1000;
    let s = await tv.js(SEEN);
    while (!right(s) && Date.now() < end) {
      await sleep(40);
      s = await tv.js(SEEN);
    }
    check.ok(what, right(s), s);
    return s;
  };
  const main = (language) => tv.js(`NuvigoTV.player().selectFirstSubtitleOptionForLanguage("${language}", { focusOptions: false })`);
  const menu = () => tv.js("NuvigoTV.player().openSubtitleDialog(); 0");
  const still = (i, later = 0.3) => tv.js(`__tv.speed = 0.02; __tv.at = ${(at(i) + later) * 1000}; __tv.since = Date.now(); if (__tv.state !== "PLAYING") NuvigoTV.player().togglePause({ focusControls: false }); NuvigoTV.player().setControlsVisible(false); 0`);

  /** Goes to a language of the marked tab, and takes it. */
  const language = async (start) => {
    const index = await tv.js(`(() => { const p = NuvigoTV.player(); return [...document.querySelectorAll(".player-subtitle-language-rail .player-dialog-item")].findIndex((n) => ${start}.test(n.dataset.subtitleKey)) - p.subtitleLanguageRailIndex; })()`);
    await check.keys(Array(Math.abs(index)).fill(index > 0 ? "down" : "up").concat("ok").join(" "));
  };

  // The mistake: English is chosen, and Up opened the Japanese line from before.
  await check.line(3);
  await main("en");
  await see("the main one is English now", (s) => s.main === ENGLISH[3] && !s.second);
  await check.keys("up");
  await sleep(400);
  await see("Up opens no line of the subtitle from before", (s) => !s.open && s.controls);

  // Words belong to the language that is learned, so that one is there with a translation.
  await still(3);
  await check.set({ second: true, secondLanguage: "en" });
  await see("the second one is Japanese by itself", (s) => s.second.startsWith("食べ") && s.main === ENGLISH[3]);

  // The second one in the menu.
  await still(3);
  await menu();
  await see("the menu has both, and starts with the main one", (s) => s.dialog && s.tab === "Main" && s.chosen.includes("English"));
  for (let i = 0; i < 8 && !(await tv.js(SEEN)).onTabs; i++) await check.keys("up");
  await see("Up goes to the two names", (s) => s.onTabs);
  await tv.picture(`${name}-main`);
  await check.keys("right");
  await see("the second one is marked there", (s) => s.tab === "Second" && s.onTabs && s.chosen.includes("Japanese"));
  await check.keys("down");
  if ((await tv.js(SEEN)).rail === "options") await check.keys("left");
  await language("/off/");
  await see("it can be taken away", (s) => !s.track && !s.second && s.main === ENGLISH[3] && s.tab === "Second");
  await language("/^ja/");
  await see("Japanese becomes the second one, and the main one stays", (s) => s.second.startsWith("食べ") && s.main === ENGLISH[3] && s.chosen.includes("Japanese") && s.tab === "Second");
  await tv.picture(`${name}-second`);
  await check.keys("back");
  await see("Back closes the menu", (s) => !s.dialog);

  // Words in the second one.
  await still(3);
  await tv.until("NuvigoTV.lines.at(-1)?.tokens", 5, "the words of the second subtitle");
  await check.keys("up");
  await see("Up opens the Japanese line, which is the second one now", (s) => s.open && s.popup && s.word === "食べられなかった" && s.main === ENGLISH[3]);
  await tv.picture(`${name}-words`);
  await check.keys("ok");
  await see("OK goes on", (s) => !s.open);

  // Delays: 100 ms for each press.
  const bar = async (tab) => {
    await still(3, 1.5);
    await menu();
    await tv.js(`(() => { const p = NuvigoTV.player(); if ("${tab}" === "second") { p.onPointerActivate(document.querySelector('[data-nuvigo-tab="second"]')); } p.subtitleFocusedRail = "style"; p.subtitleStyleRailIndex = 0; p.syncSubtitleDialogFocusDom(); })(); 0`);
    await check.keys("ok");
  };
  await bar("second");
  await see("the bar moves the second one", (s) => s.bar === "Second" && s.value === "+0.000s" && !s.sync);
  await check.keys("right right right");
  await see("only the second one is later", (s) => s.delays[0] === 0 && s.delays[1] === 300 && s.value === "+0.300s");
  await check.keys("up right");
  await see("both can be chosen", (s) => s.bar === "Both" && s.value === "+0.000s  /  +0.300s");
  await check.keys("down left left");
  await see("both move together", (s) => s.delays[0] === -200 && s.delays[1] === 100);
  const PLACES = `(() => { const r = (w) => document.querySelector(w)?.getBoundingClientRect(); const bar = r(".player-subtitle-delay-panel"), line = r(".nuvigo-second .player-html-subtitle-glyphs"); return [bar?.bottom, line?.top, line?.bottom]; })()`;
  let places = await tv.js(PLACES);
  check.ok("the line at the top is below the bar", places[1] > places[0] && places[2] < 800, places);
  await tv.picture(`${name}-delay`);
  await check.keys("up left left down right");
  await see("the main one moves alone", (s) => s.bar === "Main" && s.delays[0] === -100 && s.delays[1] === 100 && s.sync);
  await check.keys("up right right down down ok");
  await see("both go back to none", (s) => s.delays[0] === 0 && s.delays[1] === 0);
  await check.keys("back");

  places = await tv.js(PLACES);
  check.ok("and goes back up without it", places[2] < 380, places);
  await tv.js("NuvigoTV.second.setDelay(4000); 0");
  await still(3);
  await see("a later second one shows the line from before", (s) => s.main === ENGLISH[3] && s.second.startsWith("お前"));
  await tv.js("NuvigoTV.second.setDelay(-2500); 0");
  await still(3, 1.8);
  await see("an earlier one shows the next", (s) => s.main === ENGLISH[3] && s.second.startsWith("Hello"));
  await check.set({ second: false });
  await see("it can be switched off", (s) => !s.track);
  await check.set({ second: true });
  await see("the track and its delay are kept", (s) => s.second.startsWith("Hello") && s.delays[1] === -2500);
  await tv.js("NuvigoTV.second.setDelay(0); 0");

  // Back to Japanese as the main one.
  await main("ja");
  await see("Japanese is the main one again", (s) => s.main.startsWith("食べ") || s.main.startsWith("Hello"));
  await check.line(3);
  await check.keys("up");
  await see("Up opens the main one", (s) => s.open && s.word === "食べられなかった");
  await check.keys("ok");
}

/** The page that the TV shows to a phone, to connect an account. */
async function fromPhone(tv, service) {
  const typed = await tv.until(`(document.querySelector(".nuvigo-address")?.textContent.includes(":")) && document.querySelector(".nuvigo-address").textContent`, 8, "the address");
  await tv.picture(`connect-${service}`);
  const page = await tv.page(`http://${typed.replace(/^[^:]+/, "127.0.0.1")}`);
  await page.until(`!document.getElementById("${service}").hidden`, 6, "the page to know the TV");
  return {
    alone: () => page.js(`[...document.querySelectorAll("form")].filter((f) => !f.hidden).length === 1`),
    async send(key) {
      await page.js(`(() => { const f = document.getElementById("${service}"); f.querySelector("output").textContent = ""; f.querySelector("input").value = "${key}"; f.requestSubmit(); })()`);
      return page.until(`!document.querySelector("#${service} button").disabled && document.querySelector("#${service} output").textContent`, 8, "an answer to the key");
    },
    leave: () => page.leave(),
  };
}

/** The section of the study tools in Nuvio's settings, with the remote. */
async function settings(check) {
  const { tv } = check;
  await tv.until(`document.querySelector('[data-section="about"]')`, 10, "Nuvio's settings");
  await sleep(400);
  for (let i = 0; i < 25 && (await tv.js(`document.activeElement?.dataset?.section`)) !== "nuvigo"; i++) await check.keys("down");
  await check.keys("right");
  await sleep(200);
  const focus = () => tv.js(`document.activeElement?.innerText.replace(/\\s+/g, " ").trim() ?? ""`);
  return {
    focus,
    /** The rows, and of a switch whether it is on. */
    list: () => tv.js(`[...document.querySelectorAll(".settings-action-row")].map((n) => [n.querySelector(".settings-row-title")?.textContent, n.dataset.role === "toggle" ? n.getAttribute("aria-checked") === "true" : null])`),
    async to(name) {
      for (const key of ["down", "up"]) for (let i = 0; i < 40 && !(await focus()).startsWith(name); i++) await check.keys(key);
      check.ok(`the remote gets to ${name}`, (await focus()).startsWith(name), await focus());
    },
  };
}

const archives = Object.fromEntries([...DICTIONARIES, ...OTHERS].map(({ id, zip }) => [`/dictionaries/${id}.zip`, zip]));

/** What each part starts with. */
const starts = {
  ass: { subtitles: "lines.ass" },
  running: { subtitles: "lines.ass" },
  shorter: { subtitles: "shorter.srt" },
  back: { subtitles: "lines.ass", dictionary: false },
  two: { more: [["english.srt", "eng"], ["other.srt", "eng"], ["empty.srt", "fre"]] },
  twoass: { subtitles: "lines.ass", more: [["english.srt", "eng"]] },
  hidden: { more: [["english.srt", "eng"]] },
  menu: { more: [["english.srt", "eng"], ["other.srt", "eng"]] },
  menuass: { subtitles: "lines.ass", more: [["english.srt", "eng"]] },
  twofile: { subtitles: null, more: [["english.srt", "eng"]], dictionary: false, before: INSIDE.replace(/\];\n/, `, { index: 3, type: "TEXT", extra_info: '{"track_num":"1","track_lang":"eng","subtitle_type":"-1","fourCC":"text/plain"}' }];\n`) },
  jumps: { dictionary: false },
  sound: { settings: { language: "ja" } },
  none: { settings: null, dictionary: false },
  inside: { subtitles: null, before: INSIDE },
  page: { video: false },
  services: { video: false, dictionary: false },
  home: { video: false, dictionary: false, before: start, settings: null }, // it brings settings from before there was a choice of none
  german: { subtitles: "german.srt", language: "ger", load: [DICTIONARIES[0], ...OTHERS] },
  chinese: { subtitles: "chinese.srt", language: "chi", settings: { language: "zh" }, load: OTHERS },
  links: { video: false },
  adding: { load: [] },
  trouble: { before: `{ const { open } = IDBFactory.prototype; IDBFactory.prototype.open = function (name) { if (name.startsWith("nuvigo")) throw new Error("no storage"); return open.apply(this, arguments); }; }`, dictionary: false },
};

async function run(name) {
  const { subtitles, language, more, video = true, files: extra = {}, dictionary = true, before = "", load = DICTIONARIES, settings } = starts[name] ?? {};
  const pictures = mkdtempSync(path.join(tmpdir(), "nuvigo-check-"));
  const began = Date.now();
  let check = { name, passed: 0, failed: [] };
  let tv;
  try {
    tv = await Tv.open({ folder, chromium: CHROMIUM, files: { ...files, ...archives, ...extra }, pictures, before: typeof before === "function" ? await before() : before, settings });
    check = new Check(name, tv);
    if (video) await play(tv, { subtitles, language, more, chosen: settings !== null });
    else await tv.until(`Boolean(globalThis.__NUVIO_SHARED_MODULES__?.["js/ui/navigation/routerState.js"]) && !document.getElementById("nuvio-startup-splash")`, 20, "Nuvio to start");
    if (dictionary) {
      await tv.until("NuvigoTV.ready", 10, "the study tools");
      // The same way as the free ones: the page downloads them and makes them small.
      const problems = await tv.js(`(async () => { const out = []; for (const { id } of ${JSON.stringify(load)}) { const item = { id, url: location.origin + "/dictionaries/" + encodeURIComponent(id) + ".zip", bytes: 1e6 }; await NuvigoTV.download(item); if (item.problem) out.push(id + ": " + item.problem); } return out; })()`);
      if (problems.length) throw new Error(problems.join("; "));
      await tv.js("NuvigoTV.set('hints', 3)");
    }
    tv.pictures = PICTURES;
    let limit;
    await Promise.race([parts[name](check), new Promise((_, fail) => (limit = setTimeout(() => fail(new Error("it does not come to an end")), 120000)))]).finally(() => clearTimeout(limit));
  } catch (error) {
    check.failed.push(`${name}: ${error.message}`);
    await tv?.picture(`failed-${name}`).catch(() => {});
  }
  if (tv && name !== "trouble") {
    const own = tv.problems.filter((p) => /study\.js|\[Nuvigo\]/.test(p));
    if (own.length) check.failed.push(`${name}: the scripts report ${own[0].slice(0, 500)}`);
  }
  await tv?.close();
  rmSync(pictures, { recursive: true, force: true });
  say(`${check.failed.length ? "WRONG" : "ok   "} ${name}: ${check.passed} checks in ${((Date.now() - began) / 1000).toFixed(0)} s${check.times ? `, ${check.times}` : ""}`);
  for (const text of check.failed) say(`      ${text}`);
  return check.failed.length === 0;
}

const wanted = process.argv.slice(2);
for (const name of wanted) if (!parts[name]) throw new Error(`there is no part ${name}: ${Object.keys(parts).join(", ")}`);
// Samsung's own player and its links from a launcher.
const SAMSUNG = ["sound", "jumps", "inside", "twofile", "links"];
const names = wanted.length ? wanted : Object.keys(parts).filter((name) => !LG || !SAMSUNG.includes(name));
// Two at a time, and the one that measures time alone.
const SERVICE_PARTS = ["phone", "adding", "tracking", "services", "home"]; // they need the TV's service, and there is one port for it
const queue = names.filter((n) => n !== "speed" && !SERVICE_PARTS.includes(n));
let right = true;
const work = async () => {
  for (let name = queue.shift(); name; name = queue.shift()) right = (await run(name)) && right;
};
const service = async () => {
  for (const name of SERVICE_PARTS) if (names.includes(name)) right = (await run(name)) && right;
};
await Promise.all([work(), service().then(work)]);
if (names.includes("speed")) right = (await run("speed")) && right;
say(right ? "Everything passed." : "Something is wrong.");
process.exit(right ? 0 : 1);
