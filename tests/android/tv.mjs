// Nuvigo for Android TV on a device or an emulator: Nuvio's real player with a video of ours, and the keys of a remote.
// It needs the test build (android/build.py tv FOLDER --check) installed, `adb`, `ffmpeg`, and the internet for JMdict.
//
//     node tests/android/tv.mjs [srt] [ass]
//     node tests/android/tv.mjs tracking        only Nuvio's page for tracking
import { ENGLISH, LINES, adb, connectTo, finish, js, ok, picture, port, press, sleep, until } from "./device.mjs";

const APP = "com.nuvigo.tv.debug";
const ENTRY = `${APP}/com.nuvio.tv.nuvigo.StudyCheckActivity`;
const OPEN = "Boolean(NuvigoTV.state.open)";
const PAUSED = "NuvioRouteChunks.getRegistered('player').PlayerScreen.getPlaybackControlPaused()";

// ---- The check ----

async function play(kind) {
  adb("shell", "am", "force-stop", APP);
  adb("shell", "am", "start", "-W", "-n", ENTRY, "--es", "url", `http://10.0.2.2:${port}/${kind}.mkv`);
  await connectTo(APP);
  await until("globalThis.NuvigoTV?.ready && document.readyState === 'complete'", 30, "the study tools");
  ok(`${kind}: the page is laid out for a TV`, (await js("innerWidth")) === 1920, await js("[innerWidth, innerHeight]"));
}

async function words(kind) {
  await until("!document.getElementById('playerHtmlSubtitles').classList.contains('hidden')", 40, "the subtitle");
  ok(`${kind}: the page hears the subtitle`, LINES.includes(await js("document.getElementById('playerHtmlSubtitles').textContent")), await js("document.getElementById('playerHtmlSubtitles').textContent"));
  // Nuvio's own controls show at the start of a video, and Up belongs to them.
  await sleep(6000);
  picture(`${kind}-playing`);
  const before = await js("document.getElementById('playerHtmlSubtitles').textContent");
  press("DPAD_UP");
  await until(OPEN, 5, "the words after Up");
  await until("document.querySelector('.nuvigo-popup:not(.empty) b')", 5, "the popup");
  await sleep(1200);
  picture(`${kind}-words`);
  ok(`${kind}: Up explains the first word`, before.startsWith(await js("document.querySelector('.nuvigo-word.on').textContent.slice(0, 1)")), before);
  const at = await js("NuvioRouteChunks.getRegistered('player').PlayerScreen.getPlaybackCurrentSeconds()");
  await sleep(1500);
  const later = await js("NuvioRouteChunks.getRegistered('player').PlayerScreen.getPlaybackCurrentSeconds()");
  const paused = await js(PAUSED);
  ok(`${kind}: the video waits`, paused && Math.abs(later - at) < 0.3, { paused, at, later });
  const first = await js("document.querySelector('.nuvigo-word.on').textContent");
  press("DPAD_RIGHT");
  await sleep(700);
  ok(`${kind}: right goes to the next word`, (await js("document.querySelector('.nuvigo-word.on').textContent")) !== first, first);
  await sleep(7000);
  picture(`${kind}-later`); // Nuvio shows an information screen over a video that waits, but not over ours
  press("BACK");
  await until(`!${OPEN}`, 4, "the end of the popup after Back");
  ok(`${kind}: Back closes the popup and not the player`, adb("shell", "dumpsys", "activity", "activities").includes("StudyCheckActivity"));
  await sleep(1000);
  press("DPAD_UP");
  await until(OPEN, 5, "the words again");
  press("DPAD_CENTER");
  await until(`!${OPEN} && !${PAUSED}`, 5, "the video after OK");
  ok(`${kind}: OK goes on with the video`, true);
}

/** The other track of the file as a second subtitle, at both ends of the picture. */
async function two(kind) {
  const second = "document.getElementById('nuvigoSecondSubtitles').textContent";
  const tops = () => js(`["playerHtmlSubtitles", "nuvigoSecondSubtitles"].map((id) => document.querySelector("#" + id + " .player-html-subtitle-glyphs").getBoundingClientRect().top < innerHeight / 2)`);
  // The web view saves a setting some seconds later, and the last app may have been ended before that.
  await js("NuvigoTV.set('original', 'bottom'); NuvigoTV.set('second', true); 0");
  await until(`${second} !== ''`, 25, "the second subtitle").catch(() => {});
  await sleep(1000);
  const [one, other] = await js(`[document.getElementById('playerHtmlSubtitles').textContent, ${second}]`);
  ok(`${kind}: the second subtitle says the same`, LINES.includes(one) && ENGLISH[LINES.indexOf(one)] === other, [one, other, await js("NuvigoTV.second.id")]);
  ok(`${kind}: it is at the top`, `${await tops()}` === "false,true" && !(await js("NuvigoTV.second.drawsFirst()")), await tops());
  picture(`${kind}-two`);
  await js("NuvigoTV.set('original', 'top'); 0");
  await sleep(1500);
  ok(`${kind}: they change places`, `${await tops()}` === "true,false" && (await js("NuvigoTV.second.drawsFirst()")), await tops());
  picture(`${kind}-two-top`);
  await js("NuvigoTV.set('original', 'bottom'); NuvigoTV.set('second', false); 0");
  await sleep(500);
}

/** Nuvio's own page for tracking: AniList is one of its services, and the trackers of the study tools are below. */
async function tracking() {
  adb("shell", "pm", "clear", APP); // the test build, which may still have the account of the last time
  adb("shell", "am", "start", "-W", "-n", ENTRY, "--es", "url", "tracking");
  const shown = () => {
    adb("shell", "uiautomator", "dump", "/sdcard/nuvigo.xml");
    return [...adb("shell", "cat", "/sdcard/nuvigo.xml").matchAll(/ text="([^"]+)"/g)].map((m) => m[1]);
  };
  const see = async (what, test, seconds = 20) => {
    let texts = [];
    for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(400)) {
      try {
        if (test((texts = shown()))) return ok(what, true);
      } catch {} // it cannot look while something moves
    }
    ok(what, false, texts);
  };
  await see("Nuvio's page for tracking opens", (texts) => texts.includes("MDBList"), 40);
  await sleep(1500);
  for (let i = 0; i < 3; i++) press("DPAD_DOWN"), await sleep(400);
  await see("AniList is one of its services, before the trackers of the study tools", (texts) => texts.indexOf("AniList") > texts.indexOf("MDBList") && texts.findIndex((t) => /^study tool trackers$/i.test(t)) > texts.indexOf("AniList"));
  picture("tracking");
  press("DPAD_CENTER");
  await connectTo(APP);
  await until(`document.querySelector(".nuvigo-address")?.textContent.includes(":")`, 30, "the code for AniList");
  await sleep(500);
  picture("tracking-anilist");
  ok("one press on AniList shows the code to connect it", true);
  // No account: the name is made up, and nobody is asked for it.
  await js(`NuvigoTV.accountOf = async () => "lister"; NuvigoTV.set("trackToken", "made-up-token"); NuvigoTV.connections(); NuvigoTV.anilistState(); 0`);
  await until(`/lister/.test(NuvigoTV.anilistState().text)`, 5, "the account");
  await sleep(700);
  await js("NuvigoTV.closeCode(0); 0");
  await see("then Nuvio's page is there again, and says whose list it is", (texts) => texts.includes("Connected as lister") && texts.includes("NihongoTracker"));
  picture("tracking-connected");
  press("DPAD_DOWN");
  await sleep(500);
  press("DPAD_CENTER");
  await connectTo(APP);
  await until(`/Connect NihongoTracker/.test(document.querySelector(".nuvigo-panel")?.innerText)`, 30, "the page for NihongoTracker");
  await sleep(500);
  picture("tracking-nihongotracker");
  press("BACK");
  await see("Back leads from NihongoTracker to Nuvio's page, too", (texts) => texts.includes("NihongoTracker") && texts.includes("Sources"));
}

/** OK that stays down for a while. `input` lets it go at once, so the test build's window does it. */
async function hold(ms) {
  adb("shell", "am", "broadcast", "-a", "nuvigo.hold", "--ei", "ms", String(ms));
  await sleep(ms);
}

const NOW = "document.querySelector('.nuvigo-add')?.className.trim()";

/** Cards in the real AnkiDroid, in a new collection. ANKI is its package. */
async function anki() {
  adb("install", "-g", process.env.ANKI);
  // "All files access" is a page of Android's settings, which its first start asks for.
  adb("shell", "appops", "set", "--uid", "com.ichi2.anki", "MANAGE_EXTERNAL_STORAGE", "allow");
  adb("shell", "monkey", "-p", "com.ichi2.anki", "1");
  await sleep(12000);
  press("DPAD_CENTER");
  await sleep(1500);
  press("DPAD_CENTER");
  await sleep(8000);
  picture("anki-new");
  adb("shell", "pm", "grant", APP, "com.ichi2.anki.permission.READ_WRITE_DATABASE");
  await play("srt");
  const row = "NuvigoTV.more().find((r) => r.id === 'anki')";
  await js("NuvigoTV.more(); 0");
  await sleep(4000);
  ok("anki: Nuvigo finds AnkiDroid", /makes a card in AnkiDroid/.test(await js(`${row}.about`)), await js(`${row}.about`));
  await js(`${row}.flip(); 0`);
  await until("NuvigoTV.more().length === 5", 20, "the decks of AnkiDroid");
  console.log("      decks, note types and tags:", JSON.stringify(await js("NuvigoTV.more().slice(2).map((r) => r.values.map(([v]) => v))")));
  await until("!document.getElementById('playerHtmlSubtitles').classList.contains('hidden')", 40, "the subtitle");
  await sleep(6000);
  press("DPAD_UP");
  await until(OPEN, 5, "the words after Up");
  await js("globalThis.heard = []; { const { key } = Nuvigo; Nuvigo.key = (...all) => (heard.push(all.join(' ')), key(...all)); } 0");
  const line = await js("document.getElementById('playerHtmlSubtitles').textContent");
  await until("document.querySelector('.nuvigo-popup .nuvigo-add')", 5, "the button in the popup");
  await sleep(1500); // AnkiDroid is asked for the word
  ok("anki: a word without a card has a plus", (await js(NOW)) === "nuvigo-add", await js(NOW));
  press("DPAD_UP");
  await until("document.querySelector('.nuvigo-add.on')", 4, "that Up leads to the button").catch(() => {});
  picture("anki-button");
  for (const [end, what, act] of [
    ["now", "Up and OK make a card", () => press("DPAD_CENTER")],
    ["already", "holding OK does it, too, but AnkiDroid has it, and it is not added twice", () => hold(900)],
  ]) {
    await act();
    await until("document.querySelector('.nuvigo-said')", 25, "the word about the card").catch(() => {});
    const said = await js("document.querySelector('.nuvigo-said')?.textContent ?? ''");
    picture(`anki-${end}`);
    ok(`anki: ${what}`, said.includes(`Anki ${end}`), said);
    ok("anki: and the button shows it", (await js(NOW)) === "nuvigo-add known", await js(NOW));
    console.log("      keys that the page heard:", await js("heard.splice(0).join(', ')"));
    await sleep(3000);
  }
  ok("anki: the popup stays open", await js(OPEN));
  // The video of this test has no name in Nuvio, so it gets one here.
  await js(`NuvigoTV.set("ankiTag", "nuvigo::{show}"); Nuvigo.video({ id: "tt0000001", show: "tt0000001", title: "Test: One", film: true, season: null, episode: null, length: 62, end: null, sound: "" }); 0`);
  press("DPAD_RIGHT");
  await sleep(700);
  await hold(900);
  await until("document.querySelector('.nuvigo-said')", 25, "the word about the card").catch(() => {});
  const tagged = await js("document.querySelector('.nuvigo-said')?.textContent ?? ''");
  picture("anki-tag");
  ok("anki: a card can have the show in its tag", tagged.endsWith("Anki now · nuvigo::Test:_One"), tagged);
  press("DPAD_CENTER");
  await until(`!${OPEN}`, 5, "the video after a short OK");
  // After a new start the page knows only the tags that AnkiDroid tells.
  await play("srt");
  await js(`NuvigoTV.set("anki", true); NuvigoTV.set("ankiTag", "nuvigo::{show}"); NuvigoTV.set("ankiShow", "TEST – one"); NuvigoTV.more(); 0`);
  await until("NuvigoTV.more().length > 5", 20, "the tags of AnkiDroid");
  const about = await js("NuvigoTV.more().at(-1).about");
  ok("anki: the show keeps that tag, however it is written", about.includes("gets nuvigo::Test:_One."), about);
  await until(`document.getElementById('playerHtmlSubtitles').textContent === ${JSON.stringify(line)}`, 60, "the line with the card");
  await sleep(1000);
  press("DPAD_UP");
  await until(`${NOW} === "nuvigo-add known"`, 10, "that AnkiDroid knows the word").catch(() => {});
  ok("anki: later, too, a word shows that it has a card", (await js(NOW)) === "nuvigo-add known", await js(NOW));
  picture("anki-known");
  adb("shell", "am", "force-stop", "com.ichi2.anki");
  adb("shell", "monkey", "-p", "com.ichi2.anki", "1");
  await sleep(8000);
  picture("anki-decks");
}

const parts = process.argv.length > 2 ? process.argv.slice(2) : ["srt", "ass"];
/** Words in a video, with a free dictionary. */
async function player() {
  await play(parts[0]);
  await js("NuvigoTV.set('explained', 3); NuvigoTV.set('hints', 3); 0");
  const problem = await js(`(async () => { const item = globalThis.item = { id: "JMdict", url: "https://github.com/yomidevs/jmdict-yomitan/releases/latest/download/JMdict_english.zip", bytes: 2e7 }; await NuvigoTV.download(item); return item.problem || ""; })()`, 240).catch(async (error) => `${error.message}: ${await js("JSON.stringify(item)")}`);
  ok("JMdict downloads from the internet", problem === "", problem);
  await js("void NuvigoTV.showAdd(); 0");
  const link = await until("/:81\\d\\d\\//.test(document.body.innerText)", 10, "the address for a phone").then(() => js("document.body.innerText.match(/:(81\\d\\d\\/[a-z]+)/)[1]"));
  picture("add");
  adb("forward", "tcp:9334", `tcp:${link.split("/")[0]}`);
  const page = await fetch(`http://127.0.0.1:9334/${link.split("/")[1]}`);
  ok("a phone gets the page for dictionaries", page.ok && (await page.text()).includes("NuvigoConvert"), page.status);
  press("BACK");
  for (const kind of parts) {
    await play(kind);
    await words(kind);
    await two(kind);
  }
  if (process.env.ANKI) await anki();
  ok("nothing went wrong in the scripts", !(await js("NuvigoTV.problems ?? null")), await js("NuvigoTV.problems ?? null"));
}

try {
  if (parts[0] !== "tracking") await player();
  await tracking();
} catch (error) {
  ok("it runs to the end", false, error.message);
  try {
    picture("failed");
  } catch {}
}
finish();
