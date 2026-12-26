// Nuvigo for phones on an Android phone or an emulator: Nuvio's real player with a video of ours, and a finger.
// It needs the test build (mobile/build.py app FOLDER --check) installed, `adb`, `ffmpeg`, and the internet for JMdict.
//
//     node tests/mobile/phone.mjs [srt] [ass] [fingers] [settings] [anki]
//
// The part "anki" installs the real AnkiDroid from the file ANKI, and works in a new collection of its own.
import { ENGLISH, LINES, adb, connectTo, finish, js, ok, picture, port, press, sleep, until } from "../android/device.mjs";

const APP = "com.nuvigo.app.debug";
const ENTRY = `${APP}/com.nuvio.app.nuvigo.StudyCheckActivity`;
const OPEN = "Boolean(NuvigoTV.state.open)";
const LINE = "document.getElementById('playerHtmlSubtitles')";
const ENTRY_SHOWN = "document.querySelector('.nuvigo-popup:not(.empty) .expression')";
const PAUSED = "NuvioRouteChunks.getRegistered('player').PlayerScreen.getPlaybackControlPaused()";

const start = (url) => {
  adb("shell", "am", "force-stop", APP);
  adb("shell", "am", "start", "-W", "-n", ENTRY, "--es", "url", url);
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
/** The first word of the line. */
const word = () => js(`(() => { const r = document.createRange(); r.selectNodeContents(${LINE}.querySelector(".player-html-subtitle-glyphs")); const b = r.getBoundingClientRect(); return [(b.left + 20) / innerWidth, (b.top + b.height / 2) / innerHeight]; })()`);
const shown = () => {
  adb("shell", "uiautomator", "dump", "/sdcard/nuvigo.xml");
  return [...adb("shell", "cat", "/sdcard/nuvigo.xml").matchAll(/ (?:text|content-desc)="([^"]+)"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/g)].map(([, text, ...at]) => ({ text, at: at.map(Number) }));
};
const see = async (what, test, seconds = 15) => {
  let nodes = [];
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(300)) {
    try {
      if (test((nodes = shown()).map((n) => n.text))) return ok(what, true), nodes;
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

async function play(kind) {
  start(`http://10.0.2.2:${port}/${kind}.mkv`);
  await connectTo(APP);
  await until("globalThis.NuvigoTV?.ready && document.readyState === 'complete'", 30, "the study tools");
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
  await tap(await middle(`document.querySelector("#playerHtmlSubtitles .player-html-subtitle-glyphs")`));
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
  ok(`${kind}: Back leads to the player`, adb("shell", "dumpsys", "activity", "activities").includes("StudyCheckActivity") && !(await fetch("http://127.0.0.1:9333/json").then((r) => r.json())).some((p) => p.url.includes("page=main")));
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
  press("BACK");
  await see("Back leads to Nuvio's", (texts) => texts.includes("NihongoTracker"));
  // What the browser brings back from AniList, with a made-up key. Nobody is asked for the name of the account.
  adb("shell", "am", "start", "-a", "android.intent.action.VIEW", "-d", "'nuvigo://anilist#anilist=made-up-token'", APP);
  await sleep(3000);
  picture("settings-anilist");
}

const BUTTON = "document.querySelector('.nuvigo-popup .tool')";
const NOW = `${BUTTON}?.dataset.now`;
/** What stands beside the button after a card. */
async function message() {
  await until("document.querySelector('.tools output')", 25, "the word about the card").catch(() => {});
  return js("document.querySelector('.tools output')?.textContent ?? ''");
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
    const nodes = shown();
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
  await until("NuvigoTV.more().length === 5", 20, "the decks of AnkiDroid");
  await sleep(3000);
  await tap(await word());
  await until(BUTTON, 8, "the button in the popup");
  await sleep(1500); // AnkiDroid is asked for the word
  picture("anki-button");
  ok("anki: a word without a card has a plus", (await js(NOW)) === "add", await js(NOW));
  const line = await js(`${LINE}.textContent`);
  for (const [end, what] of [["now", "a tap on the button makes a card"], ["already", "AnkiDroid has it, and it is not added twice"]]) {
    await tap(await middle(BUTTON));
    const said = await message();
    picture(`anki-${end}`);
    ok(`anki: ${what}`, said.includes(`Anki ${end}`), said);
    ok("anki: and the button shows it", (await js(NOW)) === "known", await js(NOW));
    await sleep(4500);
  }
  ok("anki: the popup stays open", await js(OPEN));
  await js(`NuvigoTV.set("ankiTag", "nuvigo::{show}"); 0`);
  await tap(await middle("[...document.querySelectorAll('.nuvigo-word')].at(-1)"));
  await until(BUTTON, 8, "the button for the last word");
  await tap(await middle(BUTTON));
  const tagged = await message();
  picture("anki-tag");
  ok("anki: a card can have the show in its tag, by its name in Nuvio", tagged.endsWith("Anki now · nuvigo::Test"), tagged);
  // After a new start the page knows only the tags that AnkiDroid tells.
  await play("srt");
  await js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiTag", "nuvigo::{show}"); NuvigoTV.set("ankiShow", "TEST!"); NuvigoTV.more(); 0`);
  await until("NuvigoTV.more().length > 5", 20, "the tags of AnkiDroid");
  const said = await js("NuvigoTV.more().at(-1).about");
  ok("anki: the show keeps that tag, however it is written", said.includes("gets nuvigo::Test."), said);
  await until(`${LINE}.textContent === ${JSON.stringify(line)}`, 45, "the line with the card");
  await sleep(1000);
  await tap(await word());
  await until(`${NOW} === "known"`, 10, "that AnkiDroid knows the word").catch(() => {});
  ok("anki: later, too, a word shows that it has a card", (await js(NOW)) === "known", await js(NOW));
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

const wanted = process.argv.length > 2 ? process.argv.slice(2) : ["srt", "ass", "fingers", "settings", ...(process.env.ANKI ? ["anki"] : [])];
try {
  if (wanted.some((part) => part !== "settings")) await dictionary();
  for (const kind of wanted) {
    if (kind === "settings") await settings();
    else if (kind === "fingers") await fingers();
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
