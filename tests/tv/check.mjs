// The proof for the TV version: the app from the package that tv/build.py has made, in a stand-in for the TV,
// used with the buttons of the remote, a mouse and a phone.
//   node tests/tv/check.mjs               every part, about a minute
//   node tests/tv/check.mjs words phone   only these
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { Tv, sleep } from "./tv.mjs";
import { CHROMIUM, INSIDE, LINES, PICTURES, at, files, play, unpacked } from "./video.mjs";

const say = console.log.bind(console);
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
  async line(i, later = 0.3) {
    const { tv } = this;
    await tv.js(`NuvigoTV.close({ resume: true }); __tv.speed = 0.04; __tv.at = ${(at(i) + later) * 1000}; __tv.since = Date.now(); if (__tv.state !== "PLAYING") NuvigoTV.player().togglePause({ focusControls: false }); NuvigoTV.player().setControlsVisible(false); 0`);
    await tv.until(`NuvigoTV.lines.at(-1)?.text.startsWith(${JSON.stringify(LINES[i].slice(0, 6).split("\n")[0])}) && NuvigoTV.lines.at(-1).gone === undefined && NuvigoTV.lines.at(-1).tokens && !NuvigoTV.player().controlsVisible && __tv.state === "PLAYING"`, 6, `line ${i}`);
  }

  async set(values) {
    await this.tv.js(`Promise.all(Object.entries(${JSON.stringify(values)}).map(([key, value]) => NuvigoTV.set(key, value))).then(() => 0)`);
  }
}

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
    check.ok("the popup has the meaning and how common the word is", /to be troubled/.test(first.popup) && /Jiten\s*377/.test(first.popup), first.popup);
    check.ok("the popup is above the line and fits", above(first) && !first.scrolls, first);
    const pitch = await tv.js(`[...document.querySelectorAll(".nuvigo-popup .reading i")].map((n) => n.textContent + (n.classList.contains("high") ? "+" : "") + (n.classList.contains("drop") ? "!" : "")).join(" ")`);
    check.ok("the reading shows its accent", pitch === "こ ま+! る", pitch);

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
    await tv.until(`NuvigoTV.lines.at(-1).text.startsWith("食べ") && (__tv.speed = 0.04)`, 4, "the next line");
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
      while (word === "国" && (await check.look()).word !== "国") await check.keys("right");
      if (word === "魔王") while ((await check.look()).word !== "魔王") await check.keys("left");
      const free = await tv.js(`(() => { const box = NuvigoTV.state.popup.getBoundingClientRect(); return [box.bottom, ...[...document.querySelectorAll(".nuvigo-line .ASS-dialogue")].map((n) => n.getBoundingClientRect().top)]; })()`);
      check.ok(`the popup of ${word} is clear of both`, free.length === 3 && free.slice(1).every((top) => top > free[0] - 14), free);
    }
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
    for (const [keys, jumps] of [[0, 1], [2500, 2]]) {
      await check.line(2);
      await check.keys("up");
      const said = await tv.js(`__tv.keys = ${keys}; __tv.calls.length = 0; NuvigoTV.state.line.start`);
      await check.keys("ok");
      await tv.until(`__tv.calls.some(([name]) => name === "play")`, 4, "the video to go on");
      const [from, times] = await tv.js(`[webapis.avplay.getCurrentTime() / 1000, __tv.calls.filter(([name]) => name === "seekTo").length]`);
      check.ok(`again: from before the start of the line, with a key picture ${keys ? "now and then" : "everywhere"}`, from < said && from > said - 4 && times === jumps, [said, from, times]);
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
    const shown = () => tv.js(`[...document.querySelectorAll(".nuvigo-popup .chip.dictionary")].map((n) => n.textContent)`);
    const { more, lists, pitch } = await tv.js("NuvigoTV.dictionary.about");
    const [main, ...others] = more.filter((d) => d.language === "ja").map((d) => d.id);
    const second = others.find((id) => /大辞|新明解/.test(id)) ?? others[0];
    await with_({}, "up");
    check.ok("one dictionary in English and one in Japanese", (await shown()).join() === `JMdict,${main}`, await shown());
    await check.set({ [`use.${main}`]: false });
    await sleep(150);
    check.ok("a popup that is open follows", (await shown()).join() === "JMdict" && (await check.look()).word === "困っている", await shown());
    await with_({ first: "ja", [`use.${main}`]: true }, "up");
    check.ok("first: the Japanese one", (await shown()).join() === `${main},JMdict`, await shown());
    await with_({ first: "en", "use.JMdict": false }, "up");
    check.ok("without JMdict", (await shown()).join() === main, await shown());
    const alone = await check.look();
    check.ok("its text is Japanese and the reading is still there", !/troubled/.test(alone.popup) && alone.popup.startsWith("こまる") && above(alone), alone);
    await with_({ [`use.${main}`]: false }, "up");
    check.ok("without any the words are still explained", (await shown()).join() === "JMdict", await shown());
    await with_({ "use.JMdict": true, [`use.${second}`]: true }, "up");
    check.ok("another one instead", (await shown()).join() === `JMdict,${second}`, await shown());
    for (const { id } of more) await check.set({ [`use.${id}`]: true });
    await with_({}, "up");
    const many = await check.see("all of them at once", (s) => s.open && s.word === "困っている");
    check.ok("then it scrolls, and stays clear of the line", many.scrolls && above(many) && (await shown()).length > 2, many);
    for (const { id, on } of more) await check.set({ [`use.${id}`]: on });
    await with_({ accent: pitch[1] }, "up");
    check.ok("another dictionary for the accent", (await tv.js(`document.querySelectorAll(".nuvigo-popup .high").length`)) > 0);
    await with_({ "use.Narou": false, "use.BCCWJ": true }, "up");
    const often = await tv.js(`[...document.querySelectorAll(".nuvigo-popup .chip.frequency")].map((n) => n.textContent.split(" ")[0]).join()`);
    check.ok("other frequency lists", often === "Jiten,JPDB,BCCWJ", often);
    const off = Object.fromEntries(lists.map((d) => [`use.${d.id}`, false]));
    await with_({ meanings: 1, accent: "off", ...off, [`use.${main}`]: false }, "up");
    const less = await tv.js(`["li", ".high", ".chips"].map((n) => document.querySelectorAll(".nuvigo-popup section " + n).length)`);
    check.ok("meanings, pitch and frequency can be left out", less.join() === "1,0,0", less);

    // The panel next to the video.
    await with_({}, "ok");
    await tv.until(`document.activeElement?.dataset?.action === "playPause"`, 2, "the controls");
    for (let i = 0; i < 9 && (await tv.js(`document.activeElement?.dataset?.action`)) !== "nuvigoSettings"; i++) await check.keys("right");
    await check.keys("ok");
    await check.see("the button in the player opens the settings", (s) => s.panel && !s.controls);
    await check.keys("down down ok");
    const kept = await tv.js(`JSON.parse(localStorage.getItem("nuvigo.study")).skip`);
    check.ok("OK changes a setting, which is kept", kept === false, kept);
    await check.keys("right");
    check.ok("right does as well", (await tv.js(`NuvigoTV.settings.skip`)) === true);
    if (PICTURES) await tv.picture("panel");
    await check.keys("back");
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
    await check.keys("right down down");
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
    const text = await tv.js(`document.body.innerText`);
    const { more, lists, pitch } = await tv.js("NuvigoTV.dictionary.about");
    check.ok("it lists every dictionary", ["JMdict", "JMnedict", ...more.map((d) => d.id), ...lists.map((d) => d.id), pitch[0]].every((name) => text.includes(name)), text);
    await check.keys("left up");
    await sleep(300);
    check.ok("the section above is Nuvio's again", /Advanced/.test(await tv.js(`document.querySelector(".settings-content, .settings-panel, main, body").innerText`)));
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
    const service = createRequire(import.meta.url)(path.join(folder, "services/tizen/plugin-service.js"));
    service.onStart();
    try {
      await tv.until(`fetch("http://127.0.0.1:2711/health").then((r) => r.ok)`, 8, "Nuvio's service");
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

/** What each part starts with. */
const starts = {
  ass: { subtitles: "lines.ass" },
  running: { subtitles: "lines.ass" },
  inside: { subtitles: null, before: INSIDE },
  page: { video: false },
  links: { video: false },
  trouble: { files: { "/study/dict/index.json": "broken" }, dictionary: false },
};

async function run(name) {
  const { subtitles, video = true, files: extra = {}, dictionary = true, before = "" } = starts[name] ?? {};
  const pictures = mkdtempSync(path.join(tmpdir(), "nuvigo-check-"));
  const began = Date.now();
  let check = { name, passed: 0, failed: [] };
  let tv;
  try {
    tv = await Tv.open({ folder, chromium: CHROMIUM, files: { ...files, ...extra }, pictures, before });
    check = new Check(name, tv);
    if (video) await play(tv, { subtitles });
    else await tv.until(`Boolean(globalThis.__NUVIO_SHARED_MODULES__?.["js/ui/navigation/routerState.js"]) && !document.getElementById("nuvio-startup-splash")`, 20, "Nuvio to start");
    if (dictionary) await tv.until("NuvigoTV.dictionary", 10, "the dictionary");
    tv.pictures = PICTURES;
    await parts[name](check);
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
const names = wanted.length ? wanted : Object.keys(parts);
// Two at a time, and the one that measures time alone.
const queue = names.filter((n) => n !== "speed");
let right = true;
const work = async () => {
  for (let name = queue.shift(); name; name = queue.shift()) right = (await run(name)) && right;
};
await Promise.all([work(), work()]);
if (names.includes("speed")) right = (await run("speed")) && right;
say(right ? "Everything passed." : "Something is wrong.");
process.exit(right ? 0 : 1);
