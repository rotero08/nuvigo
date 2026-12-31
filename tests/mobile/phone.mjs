// Nuvigo for phones on an Android phone or an emulator: Nuvio's real player with a video of ours, and a finger.
// It needs the test build (mobile/build.py app FOLDER --check) installed, `adb`, `ffmpeg`, and the internet for JMdict.
//
//     node tests/mobile/phone.mjs [srt] [ass] [fingers] [buttons] [settings] [home] [anki]
//
// The part "home" is Nuvio's home with recommendations and stats, from services and an addon that are made up.
// The part "anki" installs the real AnkiDroid from the file ANKI, and works in a new collection of its own, which it
// reads afterwards with Python.
import { execFileSync } from "node:child_process";
import { addon } from "../tv/addon.mjs";
import { JITEN_KEY } from "../tv/jiten.mjs";
import { KEY, trackers } from "../tv/trackers.mjs";
import { ENGLISH, LINES, LONG, adb, adbMeanwhile, connectTo, finish, js, ok, picture, port, press, sleep, until } from "../android/device.mjs";

const APP = "com.nuvigo.app.debug";
const ENTRY = `${APP}/com.nuvio.app.nuvigo.StudyCheckActivity`;
const OPEN = "Boolean(NuvigoTV.state.open)";
const LINE = "document.getElementById('playerHtmlSubtitles')";
const ENTRY_SHOWN = "document.querySelector('.nuvigo-popup:not(.empty) .expression')";
const PLAYER = "NuvioRouteChunks.getRegistered('player').PlayerScreen";
const PAUSED = `${PLAYER}.getPlaybackControlPaused()`;
const TIME = `${PLAYER}.getPlaybackCurrentSeconds()`;

const start = (url, ...more) => {
  adb("shell", "am", "force-stop", APP);
  adb("shell", "am", "start", "-W", "-n", ENTRY, "--es", "url", url, ...more);
};
/** The pixels of the screen, in the way that the phone is held. */
const screen = () => {
  const [, wide, high] = /cur=(\d+)x(\d+)/.exec(adb("shell", "dumpsys", "window", "displays"));
  return [Number(wide), Number(high)];
};
const pixels = ([x, y]) => {
  const [wide, high] = screen();
  return [String(Math.round(x * wide)), String(Math.round(y * high))];
};
const tap = async (place) => {
  adb("shell", "input", "tap", ...pixels(place));
  await sleep(300);
};
const swipe = async (from, to, ms) => {
  adb("shell", "input", "swipe", ...pixels(from), ...pixels(to), String(ms));
  await sleep(300);
};
/** The middle of something in the page, in parts of the picture. */
const middle = (find) => js(`(() => { const r = ${find}.getBoundingClientRect(); return [(r.left + r.width / 2) / innerWidth, (r.top + r.height / 2) / innerHeight]; })()`);
/** What a button beside the word does, and what it shows. */
const tool = (name) => `document.querySelector(".nuvigo-popup .tool[data-do=${name}]")`;
const now = (name) => js(`${tool(name)}?.dataset.now ?? ""`);
const use = async (name) => tap(await middle(tool(name)));
const TOOLS = `[...document.querySelector(".entry .tools").children].map((node) => node.dataset.do).join(" ")`;
const VIEW = "NuvigoTV.state.line.tokens[NuvigoTV.state.at].entries[0]";
/** What the popup says about it. */
async function message() {
  await until("document.querySelector('.nuvigo-toast')", 25, "a message").catch(() => {});
  return js("document.querySelector('.nuvigo-toast')?.textContent ?? ''");
}
/** Two thirds of a second of a tone, in place of the recording of a word: a server can be away. */
const TONE = (() => {
  const [rate, count] = [8000, 5333];
  const sound = Buffer.alloc(44 + count * 2);
  sound.write("RIFF", 0);
  sound.writeUInt32LE(36 + count * 2, 4);
  sound.write("WAVEfmt ", 8);
  [16, 0x10001, rate, rate * 2, 0x100002].forEach((value, i) => sound.writeUInt32LE(value, 16 + i * 4));
  sound.write("data", 36);
  sound.writeUInt32LE(count * 2, 40);
  for (let i = 0; i < count; i++) sound.writeInt16LE(Math.round(8000 * Math.sin(i / 3)), 44 + i * 2);
  return `NuvigoTV.recording = async () => ({ address: "https://example.org/word.wav", data: "${sound.toString("base64")}" }); 0`;
})();
/** The activity that is in front. */
const front = () => /ResumedActivity.*?\{\S+ \S+ (\S+)/.exec(adb("shell", "dumpsys", "activity", "activities"))?.[1] ?? "";
async function inFront(test, seconds) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(400)) if (test.test(front())) return true;
  return false;
}
/** Back to the player, from a list of the phone or from another app. */
async function home() {
  for (let i = 0; i < 6 && !/StudyCheckActivity/.test(front()); i++) {
    press("BACK");
    await sleep(1200);
  }
  return /StudyCheckActivity/.test(front());
}
/** Whether the window of the settings is open. Its page is also there before and after that, out of sight. */
async function windows() {
  const page = (await fetch("http://127.0.0.1:9333/json").then((r) => r.json())).find((p) => p.url.includes("page=main"));
  if (!page) return false;
  const line = new WebSocket(page.webSocketDebuggerUrl);
  const said = await new Promise((done) => {
    setTimeout(done, 3000);
    line.onerror = () => done();
    line.onopen = () => line.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: "Boolean(globalThis.NuvigoTV?.panel?.isOpen() || globalThis.NuvigoTV?.addOpen?.())" } }));
    line.onmessage = ({ data }) => done(JSON.parse(data).result?.result?.value);
  });
  line.close();
  return Boolean(said);
}
/** The page over the video again, once the window is gone. */
async function over(seconds = 15) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end && (await windows()); ) await sleep(300);
  if (await windows()) return false;
  await connectTo(APP);
  return true;
}
/** The first word of the line. One that ends soon is gone before a finger is there, so then it is the next line's. */
const word = async () => {
  await until(`${LINE}.querySelector(".player-html-subtitle-glyphs") && (${TIME} + LONG - 1) % LONG < LONG - 6`.replaceAll("LONG", LONG), 12, "a line that stays for a while");
  return js(`(() => { const r = document.createRange(); r.selectNodeContents(${LINE}.querySelector(".player-html-subtitle-glyphs")); const b = r.getBoundingClientRect(); return [(b.left + 20) / innerWidth, (b.top + b.height / 2) / innerHeight]; })()`);
};
const shown = async () => {
  await adbMeanwhile("shell", "uiautomator", "dump", "/sdcard/nuvigo.xml");
  return [...(await adbMeanwhile("shell", "cat", "/sdcard/nuvigo.xml")).matchAll(/ (?:text|content-desc)="([^"]+)"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/g)].map(([, text, ...at]) => ({ text, at: at.map(Number) }));
};
const see = async (what, test, seconds = 15) => {
  let nodes = [];
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(300)) {
    try {
      if (test((nodes = await shown()).map((n) => n.text))) return ok(what, true), nodes;
    } catch {} // it cannot look while something moves
  }
  ok(what, false, nodes.map((n) => n.text));
  return nodes;
};
const tapNode = async (nodes, text) => {
  const [left, top, right, bottom] = nodes.findLast((n) => n.text === text).at;
  adb("shell", "input", "tap", String((left + right) >> 1), String((top + bottom) >> 1));
  await sleep(500);
};

/** A real finger always moves a little, and a window that takes that away from the page would end the tap. */
const touchNode = async (nodes, text) => {
  const [left, top, right, bottom] = nodes.findLast((n) => n.text === text).at;
  const [x, y] = [(left + right) >> 1, (top + bottom) >> 1];
  adb("shell", "input", "swipe", String(x), String(y), String(x + 9), String(y + 7), "110");
  await sleep(500);
};

async function play(kind) {
  const open = async () => {
    start(`http://10.0.2.2:${port}/${kind}.mkv`);
    await connectTo(APP);
    await until("globalThis.NuvigoTV?.ready && document.readyState === 'complete'", 30, "the study tools");
  };
  await open();
  if ((await js("NuvigoTV.settings.language")) === "none") {
    // A new app learns no language. The web view saves a setting some seconds later.
    ok("a new app learns no language, and has nothing of ours over the video", !(await js("Boolean(document.querySelector('.nuvigo-popup, .nuvigo-line'))")));
    await js("NuvigoTV.set('language', 'ja'); 0");
    await sleep(8000);
    await open();
  }
  await until(`!${LINE}.classList.contains('hidden')`, 40, "the subtitle");
  await sleep(1000);
}

async function words(kind) {
  const line = await js(`${LINE}.textContent`);
  ok(`${kind}: the page hears the subtitle`, LINES.includes(line), line);
  await sleep(4000); // Nuvio's own controls show at the start of a video, and fingers belong to them
  picture(`${kind}-playing`);
  const [wide, high] = screen();
  ok(`${kind}: the page is as large as the picture`, Math.abs((await js("innerWidth / innerHeight")) - wide / high) < 0.03, [wide, high, await js("[innerWidth, innerHeight]")]);
  await tap(await word());
  await until(OPEN, 5, "the words after a tap on the line");
  await until(ENTRY_SHOWN, 5, "the popup");
  await sleep(800);
  picture(`${kind}-word`);
  const [popup, below] = await js(`[document.querySelector(".nuvigo-popup"), document.querySelector(".nuvigo-line .player-html-subtitle-glyphs")].map((node) => { const { top, bottom } = node.getBoundingClientRect(); return { top, bottom }; })`);
  ok(`${kind}: the popup is on the screen, and leaves the line free`, popup.top >= 0 && popup.bottom < below.top, [popup, below]);
  const first = await js("document.querySelector('.nuvigo-word.on').textContent");
  ok(`${kind}: a tap explains the word under it`, (await js(`${LINE}.textContent`)).startsWith(first), first);
  ok(`${kind}: the video waits`, await js(PAUSED));
  await tap(await middle("[...document.querySelectorAll('.nuvigo-word')].at(-1)"));
  ok(`${kind}: another word`, (await js("document.querySelector('.nuvigo-word.on').textContent")) !== first, first);
  await sleep(6500);
  picture(`${kind}-later`); // Nuvio shows an information screen over a video that waits, but not over ours
  await tap([0.04, 0.12]);
  await until(`!${OPEN} && !${PAUSED}`, 5, "the video after a tap elsewhere");
  ok(`${kind}: a tap elsewhere goes on with the video`, true);
  await tap(await word());
  await until(OPEN, 5, "the words again");
  press("BACK");
  await until(`!${OPEN}`, 5, "the end of the popup after Back").catch((error) => {
    if (!adb("shell", "dumpsys", "activity", "activities").includes("StudyCheckActivity")) throw new Error("Back left the player");
    throw error;
  });
  ok(`${kind}: Back closes the popup and not the player`, adb("shell", "dumpsys", "activity", "activities").includes("StudyCheckActivity"));
  await sleep(500);
  // Nuvio hides its controls soon, and nobody can read a screen that moves. Over a video that waits they stay.
  press("MEDIA_PAUSE");
  await sleep(600);
  await tap([0.5, 0.35]);
  const nodes = await see(`${kind}: a tap on the picture is Nuvio's, and its controls have the study tools`, (texts) => texts.some((t) => /^Study/.test(t)));
  picture(`${kind}-controls`);
  return nodes;
}

/** A finger in the popup: up and down scrolls it, and to the side puts it away. */
async function fingers() {
  await play("srt");
  await js("NuvigoTV.set('size', 'large'); 0");
  await sleep(4000);
  await tap(await word());
  await until(ENTRY_SHOWN, 5, "the popup");
  // The word of this line with the longest text.
  let longest = [0];
  for (const at of await js("[...document.querySelectorAll('.nuvigo-word')].map((_, i) => i)")) {
    await tap(await middle(`document.querySelectorAll('.nuvigo-word')[${at}]`));
    const most = await js("NuvigoTV.state.most");
    if (most > longest[0]) longest = [most, at];
  }
  ok("fingers: a word has more text than the popup shows", longest[0] > 40, longest);
  await tap(await middle(`document.querySelectorAll('.nuvigo-word')[${longest[1]}]`));
  await swipe([0.45, 0.5], [0.45, 0.25], 400);
  await sleep(1200);
  ok("fingers: it scrolls with a finger", (await js("NuvigoTV.state.scroll")) > 20 && (await js(OPEN)), await js("[NuvigoTV.state.scroll, NuvigoTV.state.most]"));
  picture("fingers-scrolled");
  await swipe([0.35, 0.3], [0.7, 0.3], 200);
  await until(`!${OPEN}`, 3, "the end of the popup").catch(() => {});
  ok("fingers: to the side puts it away, and the video goes on", (await js(`!${OPEN} && !${PAUSED}`)), await js(`[${OPEN}, ${PAUSED}]`));
  await js("NuvigoTV.set('size', 'medium'); 0");
}

/** The other track of the file as a second subtitle, at both ends of the picture. */
async function two(kind) {
  const second = "document.getElementById('nuvigoSecondSubtitles').textContent";
  const tops = () => js(`["playerHtmlSubtitles", "nuvigoSecondSubtitles"].map((id) => document.querySelector("#" + id + " .player-html-subtitle-glyphs").getBoundingClientRect().top < innerHeight / 2)`);
  await js("NuvigoTV.set('original', 'bottom'); NuvigoTV.set('second', true); 0");
  await until(`${second} !== ''`, 25, "the second subtitle").catch(() => {});
  await sleep(1000);
  const [one, other] = await js(`[${LINE}.textContent, ${second}]`);
  ok(`${kind}: the second subtitle says the same`, LINES.includes(one) && ENGLISH[LINES.indexOf(one)] === other, [one, other, await js("NuvigoTV.second.id")]);
  ok(`${kind}: it is at the top`, `${await tops()}` === "false,true", await tops());
  picture(`${kind}-two`);
  await js("NuvigoTV.set('original', 'top'); 0");
  await sleep(1500);
  ok(`${kind}: they change places`, `${await tops()}` === "true,false" && (await js("NuvigoTV.second.drawsFirst()")), await tops());
  picture(`${kind}-two-top`);
  await js("NuvigoTV.set('original', 'bottom'); NuvigoTV.set('second', false); 0");
  await sleep(4000); // a web view keeps a setting some seconds later
}

/** The window of the settings, over the video: one of our own web views that takes fingers itself. */
async function settingsInVideo(kind, nodes) {
  const title = nodes.findLast((n) => /^Study/.test(n.text))?.text;
  if (!title) return;
  await tapNode(nodes, title);
  await connectTo(APP, "page=main");
  await until("document.querySelector('.nuvigo-panel')", 15, "the settings");
  await sleep(800);
  picture(`${kind}-settings`);
  const before = await js("NuvigoTV.settings.pause");
  await tap(await middle(`[...document.querySelectorAll(".nuvigo-row")].find((r) => /Pause the video/.test(r.textContent))`));
  ok(`${kind}: a finger changes a setting`, (await js("NuvigoTV.settings.pause")) === !before);
  await tap(await middle(`[...document.querySelectorAll(".nuvigo-row")].find((r) => /Pause the video/.test(r.textContent))`));
  press("BACK");
  await sleep(1500);
  ok(`${kind}: Back leads to the player`, adb("shell", "dumpsys", "activity", "activities").includes("StudyCheckActivity") && !(await windows()));
}

/** Our rows in Nuvio's settings, with AniList and what is below it. */
async function settings() {
  start("settings");
  const nodes = await see("Nuvio's settings have Study tools, AniList and NihongoTracker", (texts) => texts.some((t) => /^Study tools/.test(t)) && texts.includes("NihongoTracker") && texts.some((t) => /AniList/.test(t)), 40);
  picture("settings");
  await tapNode(nodes, nodes.find((n) => /^Study tools/.test(n.text)).text);
  await connectTo(APP, "page=main");
  await until("/Study tools/.test(document.querySelector('.nuvigo-panel')?.innerText)", 15, "the settings");
  await sleep(800);
  picture("settings-open");
  ok("a tap opens the settings of the study tools", true);
  const before = await js("NuvigoTV.settings.language");
  const [to, name] = before === "de" ? ["ja", "Japanese"] : ["de", "German"];
  await touchNode(await see("with the language on top", (texts) => texts.includes("Language you learn")), "Language you learn");
  const list = await see("a finger that moves a little opens the list of languages", (texts) => texts.includes(name) && texts.includes("Spanish"), 8);
  picture("settings-language");
  if (list.some((n) => n.text === name)) await touchNode(list, name);
  await sleep(600);
  ok("and the language is another one", (await js("NuvigoTV.settings.language")) === to, await js("NuvigoTV.settings.language"));
  await swipe([0.5, 0.8], [0.5, 0.3], 300);
  await sleep(900);
  const place = await js("Math.max(...[document.scrollingElement, ...document.querySelectorAll('*')].map((n) => n.scrollTop))");
  ok("the page scrolls with a finger", place > 20, place);
  await js(`NuvigoTV.set("language", ${JSON.stringify(before)}); 0`);
  await sleep(1500);
  press("BACK");
  await see("Back leads to Nuvio's", (texts) => texts.includes("NihongoTracker"));
  // What the browser brings back from AniList, with a made-up key. Nobody is asked for the name of the account.
  adb("shell", "am", "start", "-a", "android.intent.action.VIEW", "-d", "'nuvigo://anilist#anilist=made-up-token'", APP);
  await sleep(3000);
  picture("settings-anilist");
}

/** Somebody has just installed it: no language is learned yet, and "Study tools" is where that begins. */
async function fresh() {
  adb("shell", "pm", "clear", APP);
  start("settings");
  const nodes = await see("new: Nuvio's settings have Study tools", (texts) => texts.some((t) => /^Study tools/.test(t)), 40);
  await touchNode(nodes, nodes.find((n) => /^Study tools/.test(n.text)).text);
  const page = await see("new: a page asks for a language, and has the tracking", (texts) => texts.includes("Language you learn") && texts.includes("None") && texts.includes("Tracking"));
  await sleep(600);
  picture("new-settings");
  await touchNode(page, "Tracking");
  await see("new: a finger opens the tracking", (texts) => texts.some((t) => /AniList/.test(t)) && !texts.includes("Language you learn"), 8);
  picture("new-tracking");
  press("BACK");
  await touchNode(await see("new: Back leads to the page", (texts) => texts.includes("Language you learn"), 8), "Language you learn");
  const list = await see("new: a finger opens the list of languages", (texts) => texts.includes("Japanese") && texts.includes("Spanish"), 8);
  picture("new-languages");
  if (list.some((n) => n.text === "Japanese")) await touchNode(list, "Japanese");
  await see("new: with one there is all the rest", (texts) => texts.includes("Dictionaries") && texts.includes("Japanese"), 8);
  picture("new-japanese");
  adb("shell", "pm", "clear", APP); // the rest begins with a new one, too
}

/** What to watch next, and a few numbers, on Nuvio's home and on the page of a title. */
async function advice() {
  const services = await trackers();
  const source = await addon(services.places.jiten.slice(0, -"/jiten".length));
  for (const { port } of [services.places.jiten, source.address].map((address) => new URL(address))) adb("reverse", `tcp:${port}`, `tcp:${port}`);
  const turn = async (how) => {
    adb("shell", "settings", "put", "system", "accelerometer_rotation", "0");
    adb("shell", "settings", "put", "system", "user_rotation", how);
    await sleep(2500);
  };
  const open = () => {
    services.asked.length = 0;
    start("home", "--es", "addon", `${source.address}/manifest.json`);
  };
  const set = async (all) => {
    await play("srt");
    await js(`Object.assign(NuvigoTV.places, ${JSON.stringify(services.places)}); for (const [key, value] of ${JSON.stringify(Object.entries(all))}) NuvigoTV.set(key, value); 0`);
    await sleep(3000); // the web view saves them some moments later
  };
  const [ROW, LEVEL] = ["Recommended for you", "For your level"];
  const NUMBERS = /^Level 45 +· +21 days in a row +· +5\.4 h this week$/;
  // Next to the rating of IMDb, below a poster in place of the year, and there on the page with all titles of a row.
  const BESIDE = /^\d\.\d( (Beginner|Easy|Average|Hard|Expert))?( · \d+ %)?$/;
  const BELOW = /^(Beginner|Easy|Average|Hard|Expert) \d\.\d · \d+ %$/;
  const SHORT = /^\d\.\d · \d+ %$/;
  const said = (texts) => texts.some((text, i) => BESIDE.test(text) && texts[i - 1] === "Jiten");
  const has = (texts, what) => texts.some((text) => (what.test ? what.test(text) : text === what));
  const at = (nodes, what) => nodes.find((node) => (what.test ? what.test(node.text) : node.text === what))?.at ?? [];

  await set({ trackToken: "", trackKey: KEY, jitenKey: JITEN_KEY });
  await turn("0");
  open();
  await see("home: Nuvio's own rows are there", (texts) => has(texts, /^Popular/), 60);
  await sleep(3000);
  const without = (await shown()).map((node) => node.text);
  ok("home: with both accounts, but nothing switched on, there is nothing of ours", !has(without, /^Recommended/) && !has(without, /Level 45/) && !has(without, "Jiten"), without);
  ok("home: and nobody is asked", !services.asked.some((address) => /^\/(jiten|nihongotracker)/.test(address)), services.asked);
  picture("home-off");

  await set({ adviceOn: true, homeStats: true, titleStats: true });
  await turn("0");
  open();
  await see("home: the recommendations are the first row", (texts) => has(texts, ROW) && !(texts.findIndex((t) => /^Popular/.test(t)) < texts.indexOf(ROW) && has(texts, /^Popular/)), 60);
  let nodes = await see("home: with the numbers", (texts) => has(texts, NUMBERS));
  await see("home: below the posters it says how hard they are, and how much of them is known", (texts) => texts.filter((t) => BELOW.test(t)).length > 1, 30);
  await see("home: the large picture says so next to the rating of IMDb", said, 30);
  await sleep(2500);
  picture("home");
  const [title, numbers] = [at(nodes, ROW), at(nodes, NUMBERS)];
  ok("home: they are right below its title, as an upright phone has no room beside it", Math.abs(numbers[0] - title[0]) < 4 && numbers[1] >= title[3] - 12 && numbers[1] < title[3] + 40, [title, numbers]);
  const poster = [title[0] + 60, numbers[3] + 150];
  adb("shell", "input", "tap", ...poster.map(String));
  // It can be a film, and nothing here plays anything.
  nodes = await see("home: and so does the page of a title", (texts) => (has(texts, /Part 1/) || has(texts, "Playback unavailable")) && said(texts), 40);
  await sleep(2500);
  picture("home-title");
  adb("logcat", "-c");
  await tapNode(nodes, "Jiten");
  await sleep(1500);
  ok("home: a tap on that opens it at Jiten", /android\.intent\.action\.VIEW.*jiten\.moe/.test(adb("logcat", "-d")));
  for (let i = 0; i < 4 && !(await shown()).some((node) => node.text === ROW); i++) {
    if (!/StudyCheckActivity/.test(front())) adb("shell", "am", "start", "-W", "-n", ENTRY); // out of the browser
    else press("BACK");
    await sleep(2000);
  }
  await see("home: Back leads to the home", (texts) => has(texts, ROW) && has(texts, NUMBERS));
  // Every row has such a button, and a tap on one below the bar of Nuvio's pages would be for that.
  nodes = await shown();
  const beside = nodes.filter((node) => node.text === "View All").sort((a, b) => Math.abs(a.at[1] - at(nodes, ROW)[1]) - Math.abs(b.at[1] - at(nodes, ROW)[1]))[0];
  await tapNode([beside], "View All");
  await see("home: the button beside the title shows all of them", (texts) => has(texts, ROW) && !has(texts, NUMBERS));
  await see("home: there it is in fewer words, as there is less room", (texts) => texts.filter((t) => SHORT.test(t)).length > 4, 30);
  await sleep(2500);
  picture("home-all");
  press("BACK");
  await see("home: Back leads to the home again", (texts) => has(texts, ROW) && has(texts, NUMBERS));
  // The page of a title does not wait for a slow addon. This one has not been opened yet.
  await fetch(`${source.address}/late/20000`);
  nodes = await shown();
  const name = at(nodes, ROW);
  adb("shell", "input", "tap", String(name[0] + 420), String(at(nodes, NUMBERS)[3] + 150));
  await sleep(4000); // until its picture is there, on a slow virtual phone
  picture("home-title-slow");
  await see("home: the page of a title shows what is known of it at once, without buttons", (texts) => has(texts, /^What happens in /) && !has(texts, ROW) && !has(texts, /Part 1/) && !has(texts, "Playback unavailable"), 8);
  await fetch(`${source.address}/late/0`);
  await see("home: and the rest when the addon has answered", (texts) => has(texts, /^What happens in /) && (has(texts, /Part 1/) || has(texts, "Playback unavailable")), 40);
  picture("home-title-later");
  press("BACK");
  await see("home: and Back leads to the home once more", (texts) => has(texts, ROW) && has(texts, NUMBERS));
  await swipe([0.5, 0.8], [0.5, 0.45], 700);
  await see("home: the row for somebody's level is the next one", (texts) => texts.indexOf(LEVEL) > texts.indexOf(ROW), 20);
  picture("home-rows");
  await swipe([0.5, 0.45], [0.5, 0.8], 700);
  await turn("1");
  await swipe([0.6, 0.85], [0.6, 0.35], 700); // the large picture fills the whole screen
  nodes = await see("home: on its side, the numbers are at the end of the title's line", (texts) => has(texts, ROW) && has(texts, NUMBERS));
  const [wide, end] = [at(nodes, ROW), at(nodes, NUMBERS)];
  ok("home: in the same line", Math.abs(wide[1] + wide[3] - end[1] - end[3]) < 12 && end[0] > wide[2], [wide, end]);
  picture("home-wide");
  await turn("0");
  ok("home: all that was asked is known", !services.wrong.length, services.wrong);

  await set({ adviceOn: false, homeStats: false, titleStats: false });
  open();
  await see("home: switched off, it is as before", (texts) => has(texts, /^Popular/) && !has(texts, /^Recommended/) && !has(texts, NUMBERS) && !has(texts, "Jiten"), 60);
  services.end();
  source.end();
}

/** What the buttons beside a word need the phone for: its speaker, its clipboard and its list of apps. */
async function buttons() {
  await play("srt");
  await sleep(4000);
  await tap(await word());
  await until(ENTRY_SHOWN, 5, "the popup");
  ok("buttons: without cards there are three", (await js(TOOLS)) === "hear copy share", await js(TOOLS));
  const bytes = await js(`NuvigoTV.recording(${VIEW}).then((found) => (found ? found.data.length : 0))`, 40);
  ok("buttons: a recording of the word comes from the internet", bytes > 1000, bytes);
  await js(`window.lengths = []; { const { heard } = Nuvigo; Nuvigo.heard = (ms) => (lengths.push(ms), heard(ms)); } ${TONE}`);
  await use("hear");
  await until("lengths.length", 8, "the sound").catch(() => {});
  const [length] = await js("lengths");
  ok("buttons: the phone plays it", length > 600 && length < 800, length);
  await sleep(1200);
  ok("buttons: and the speaker rests again", (await now("hear")) === "", await now("hear"));
  await use("share");
  ok("buttons: the phone shows its list of apps", await inFront(/Chooser|Resolver/, 8), front());
  await sleep(1200);
  picture("buttons-share");
  ok("buttons: Back leads to the word", (await home()) && (await js(OPEN)), front());
}

/** The cards that AnkiDroid has, from its own file. */
function notes() {
  for (const end of ["", "-wal"]) {
    try {
      adb("pull", `/sdcard/AnkiDroid/collection.anki2${end}`, `out/collection.anki2${end}`);
    } catch {}
  }
  const read = "import json, sqlite3, sys; print(json.dumps([[fields.split(chr(31)), tags.split()] for fields, tags in sqlite3.connect(sys.argv[1]).execute('select flds, tags from notes order by id')]))";
  return JSON.parse(execFileSync("python3", ["-c", read, "out/collection.anki2"], { encoding: "utf8" })).map(([fields, tags]) => ({ fields, tags }));
}

/** Cards in the real AnkiDroid. */
async function anki() {
  const ANKI = "com.ichi2.anki";
  adb("install", "-g", process.env.ANKI);
  // "All files access" is a page of Android's settings, which its first start asks for.
  adb("shell", "appops", "set", "--uid", ANKI, "MANAGE_EXTERNAL_STORAGE", "allow");
  adb("shell", "monkey", "-p", ANKI, "1");
  await tapNode(await see("AnkiDroid starts", (texts) => texts.includes("Get started"), 40), "Get started");
  await sleep(3000);
  for (const next of ["Continue", "CONTINUE"]) {
    const nodes = await shown();
    if (nodes.some((n) => n.text === next)) await tapNode(nodes, next);
  }
  await sleep(5000);
  picture("anki-new");
  adb("shell", "pm", "grant", APP, `${ANKI}.permission.READ_WRITE_DATABASE`);
  await play("srt");
  const row = "NuvigoTV.more().find((r) => r.id === 'anki')";
  await js("NuvigoTV.more(); 0");
  await sleep(3000);
  const about = await js(`${row}.about`);
  ok("anki: Nuvigo finds AnkiDroid, and says nothing about a remote", !/Needs|moment|OK/.test(about), about);
  if (!(await js("Boolean(NuvigoTV.settings.anki)"))) await js(`${row}.flip(); 0`);
  await until("NuvigoTV.more().some((r) => r.key === 'ankiTag')", 20, "the decks of AnkiDroid");
  await sleep(3000);
  await js(TONE);
  await tap(await word());
  await until(tool("card"), 8, "the button in the popup");
  await sleep(1500); // AnkiDroid is asked for the word
  picture("anki-button");
  ok("anki: a word has all of its buttons", (await js(TOOLS)) === "edit kana card hear copy share", await js(TOOLS));
  ok("anki: one without a card has a plus", (await now("card")) === "", await now("card"));
  const line = await js(`${LINE}.textContent`);
  const [first, reading] = await js(`[${VIEW}.word, ${VIEW}.reading]`);
  await use("card");
  let said = await message();
  picture("anki-now");
  ok("anki: a tap on it makes a card", said.includes("Anki now"), said);
  ok("anki: and the button shows it", (await now("card")) === "known", await now("card"));
  await sleep(1500);
  let made = notes();
  // Word, Reading, Meaning, Sentence, Pitch, Frequency, Audio
  const [own] = made.map(({ fields }) => fields);
  ok("anki: the card has each text in its field", made.length === 1 && own[0] === first && own[1] === reading && /<li>/.test(own[2]) && own[3].replace(/<.*?>/g, "") === line.replace(/\n/g, ""), made);
  const sound = /^\[sound:(nuvigo.*\.wav)\]$/.exec(own?.[6])?.[1];
  ok("anki: and the recording of the word", sound && adb("shell", "ls", "/sdcard/AnkiDroid/collection.media").includes(sound), own?.[6]);
  said = await js(`NuvigoTV.makeCard(${VIEW}).then((what) => what.text)`);
  ok("anki: AnkiDroid has it, and it is not added twice", said.includes("Anki already") && notes().length === 1, said);
  ok("anki: the popup stays open", await js(OPEN));
  await use("card");
  ok("anki: another tap shows the card in AnkiDroid", await inFront(/com\.ichi2\.anki/, 10), front());
  await sleep(3000);
  picture("anki-shown");
  // What it searches for has the word among others, and a card has it alone.
  await see("anki: with this word", (texts) => texts.includes(first));
  ok("anki: Back leads to the word", (await home()) && (await js(OPEN)), front());
  await sleep(1000);
  await use("kana");
  await use("card");
  said = await message();
  await sleep(1000);
  made = notes();
  ok("anki: あ makes a card with the word in kana", said.startsWith(`${reading} is in Anki now`) && made.at(-1).fields[0] === reading, [said, made.at(-1)]);

  // The pencil: the texts of a card in a page of their own, where the phone's keyboard is.
  await js(`NuvigoTV.set("ankiTag", "nuvigo::{show}"); 0`);
  await tap(await middle("[...document.querySelectorAll('.nuvigo-word')].at(-1)"));
  await until(tool("card"), 8, "the buttons of the last word");
  const other = await js(`${VIEW}.word`);
  await use("copy");
  adb("shell", "settings", "put", "secure", "show_ime_with_hard_keyboard", "1");
  await use("edit");
  await connectTo(APP, "page=main");
  await until("document.querySelector('.nuvigo-draft')", 20, "the page of the card");
  await sleep(1000);
  picture("card-page");
  const input = "document.querySelector('.nuvigo-draft input')";
  ok("anki: the pencil opens the card before it is made", (await js(`${input}.value`)) === "nuvigo::Test" && (await js("document.querySelector('.nuvigo-draft [data-field=Word]').textContent")) === other, await js("document.querySelector('.nuvigo-draft').innerText"));
  await js(`${input}.scrollIntoView({ block: "center" }); 0`);
  const high = await js("innerHeight");
  await tap(await middle(input));
  // The keyboard comes up slowly and takes its room in steps, so this looks until nothing moves any more.
  const look = () => js(`(({ top, bottom }) => [top - document.querySelector(".nuvigo-draft header").getBoundingClientRect().bottom, bottom, innerHeight].map(Math.round))(${input}.getBoundingClientRect())`);
  const seen = ([top, bottom, height]) => top >= 0 && bottom <= height && height < high;
  let [place, before] = [[], []];
  for (const end = Date.now() + 15000; Date.now() < end && !(seen(place) && `${place}` === `${before}`); await sleep(700)) [place, before] = [await look(), place];
  picture("card-keyboard");
  const keyboard = () => /mInputShown=true/.test(adb("shell", "dumpsys", "input_method"));
  ok("anki: a tap on a text brings the keyboard", keyboard());
  ok("anki: over the keyboard, what is typed can be seen", seen(place) && (await js(`document.activeElement === ${input}`)), [...place, high]);
  await js(`${input}.select(); 0`);
  adb("shell", "input", "keycombination", "113", "50"); // Ctrl+V
  await sleep(800);
  ok("anki: the button before has copied the word", (await js(`${input}.value`)) === other, await js(`${input}.value`));
  await js(`${input}.value = "nuvigo::own tag"; document.querySelector(".nuvigo-draft li [data-do=off]").click(); document.querySelector("[data-field=Sentence]").textContent = "a sentence of my own"; 0`);
  if (keyboard()) press("BACK"); // it goes first
  await sleep(1200);
  await tap(await middle("document.querySelector('.nuvigo-draft [data-do=add]')"));
  ok("anki: its page goes when the card is made", await over(), await windows());
  said = await message();
  picture("card-made");
  ok("anki: the popup is still open, and knows about it", (await js(OPEN)) && said === `${other} is in Anki now · nuvigo::own_tag` && (await now("card")) === "known", [said, await now("card")]);
  await sleep(1000);
  made = notes().at(-1);
  ok("anki: the card is as it was changed", made.fields[0] === other && made.fields[3] === "a sentence of my own" && made.tags.includes("nuvigo::own_tag"), made);
  adb("shell", "settings", "put", "secure", "show_ime_with_hard_keyboard", "0");

  await tap(await middle("[...document.querySelectorAll('.nuvigo-word')].at(-2)"));
  await until(tool("card"), 8, "the button for the word before");
  await use("card");
  said = await message();
  picture("anki-tag");
  ok("anki: a card can have the show in its tag, by its name in Nuvio", said.endsWith("Anki now · nuvigo::Test"), said);
  // After a new start the page knows only the tags that AnkiDroid tells.
  await play("srt");
  await js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiTag", "nuvigo::{show}"); NuvigoTV.set("ankiShow", "TEST!"); NuvigoTV.more(); 0`);
  await until("NuvigoTV.more().some((r) => r.id === 'ankiShow')", 20, "the tags of AnkiDroid");
  said = await js("NuvigoTV.more().find((r) => r.id === 'ankiShow').about");
  ok("anki: the show keeps that tag, however it is written", said.includes("gets nuvigo::Test."), said);
  await until(`${LINE}.textContent === ${JSON.stringify(line)}`, 45, "the line with the card");
  await sleep(1000);
  await tap(await word());
  await until(`${tool("card")}?.dataset.now === "known"`, 10, "that AnkiDroid knows the word").catch(() => {});
  ok("anki: later, too, a word shows that it has a card", (await now("card")) === "known", await now("card"));
  picture("anki-known");
  adb("shell", "am", "force-stop", ANKI);
  adb("shell", "monkey", "-p", ANKI, "1");
  await sleep(6000);
  picture("anki-decks");
}

async function dictionary() {
  await play("srt");
  await js("NuvigoTV.set('explained', 3); 0");
  if (await js("NuvigoTV.dictionaries.length")) return;
  const problem = await js(`(async () => { const item = globalThis.item = { id: "JMdict", url: "https://github.com/yomidevs/jmdict-yomitan/releases/latest/download/JMdict_english.zip", bytes: 2e7 }; await NuvigoTV.download(item); return item.problem || ""; })()`, 240);
  ok("JMdict downloads from the internet", problem === "", problem);
}

const wanted = process.argv.length > 2 ? process.argv.slice(2) : ["new", "srt", "ass", "fingers", "buttons", "settings", "home", ...(process.env.ANKI ? ["anki"] : [])];
try {
  if (wanted.includes("new")) await fresh(); // before the dictionary, which goes with everything else there
  if (wanted.some((part) => !["new", "settings", "home"].includes(part))) await dictionary();
  for (const kind of wanted.filter((part) => part !== "new")) {
    if (kind === "settings") await settings();
    else if (kind === "home") await advice();
    else if (kind === "fingers") await fingers();
    else if (kind === "buttons") await buttons();
    else if (kind === "anki") await anki();
    else {
      await play(kind);
      await two(kind);
      await settingsInVideo(kind, await words(kind));
    }
  }
} catch (error) {
  ok("it runs to the end", false, error.message);
  try {
    picture("failed");
  } catch {}
}
finish();
