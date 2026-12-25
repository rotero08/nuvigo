// Nuvigo for Android TV on a device or an emulator: Nuvio's real player with a video of ours, and the keys of a remote.
// It needs the test build (android/build.py tv FOLDER --check) installed, `adb`, `ffmpeg`, and the internet for JMdict.
//
//     node tests/android/tv.mjs [srt] [ass]
//     node tests/android/tv.mjs tracking        only Nuvio's page for tracking
import { execFileSync, spawnSync } from "node:child_process";
import { createReadStream, mkdirSync, mkdtempSync, statSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";

const APP = "com.nuvigo.tv.debug";
const ENTRY = `${APP}/com.nuvio.tv.nuvigo.StudyCheckActivity`;
const LINES = ["食べられなかったので、お腹が空いた", "魔王を倒すまでは、国に帰れない", "涼宮さん、放課後ちょっといいかな"];
const ENGLISH = ["I could not eat, so I am hungry", "I cannot go home until I beat the demon king", "Do you have a moment after school?"];
const LONG = 20; // seconds of each line
const work = mkdtempSync(path.join(tmpdir(), "nuvigo-android-"));
const out = path.resolve("out");
mkdirSync(out, { recursive: true });
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const adb = (...args) => execFileSync("adb", args, { encoding: "utf8", maxBuffer: 1 << 26, timeout: 120000 });
const picture = (name) => writeFileSync(path.join(out, `${name}.png`), execFileSync("adb", ["exec-out", "screencap", "-p"], { maxBuffer: 1 << 26, timeout: 60000 }));
const press = (key) => adb("shell", "input", "keyevent", `KEYCODE_${key}`);

let failed = 0;
const ok = (what, right, seen) => {
  if (!right) failed += 1;
  console.log(`${right ? "ok   " : "WRONG"} ${what}${right ? "" : `: ${JSON.stringify(seen)}`}`);
};

// ---- The videos ----

const time = (s, dot) => `${dot === "," ? "0" : ""}0:${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}${dot}00${dot === "," ? "0" : ""}`;
for (const [name, lines] of [["jpn", LINES], ["eng", ENGLISH]]) {
  writeFileSync(path.join(work, `${name}.srt`), lines.map((l, i) => `${i + 1}\n${time(1 + i * LONG, ",")} --> ${time((i + 1) * LONG, ",")}\n${l}\n`).join("\n"));
  writeFileSync(path.join(work, `${name}.ass`), `[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,sans-serif,72,&H00FFFFFF,&H000000FF,&H00202020,&H80000000,0,0,0,0,100,100,0,0,1,4,2,2,60,60,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n${lines.map((l, i) => `Dialogue: 0,${time(1 + i * LONG, ".")},${time((i + 1) * LONG, ".")},Default,,0,0,0,,{\\fad(100,0)}${l}`).join("\n")}\n`);
}
for (const kind of ["srt", "ass"]) {
  execFileSync("ffmpeg", ["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x33414e:s=1280x720:r=24:d=62", "-f", "lavfi", "-i", "sine=f=220:d=62", "-i", path.join(work, `jpn.${kind}`), "-i", path.join(work, `eng.${kind}`),
    "-map", "0", "-map", "1", "-map", "2", "-map", "3", "-c:v", "libx264", "-preset", "ultrafast", "-g", "48", "-pix_fmt", "yuv420p", "-c:a", "aac", "-c:s", kind, "-metadata:s:s:0", "language=jpn", "-metadata:s:s:1", "language=eng", "-disposition:s:0", "default", "-disposition:s:1", "0", "-metadata:s:a:0", "language=jpn", path.join(work, `${kind}.mkv`)]);
}
const server = http.createServer((ask, answer) => {
  const file = path.join(work, path.basename(ask.url));
  let size;
  try {
    ({ size } = statSync(file));
  } catch {
    return answer.writeHead(404).end();
  }
  const [, from, to] = /bytes=(\d+)-(\d*)/.exec(ask.headers.range ?? "") ?? [];
  const start = Number(from ?? 0);
  const end = to ? Number(to) : size - 1;
  answer.writeHead(from === undefined ? 200 : 206, { "Content-Type": "video/x-matroska", "Accept-Ranges": "bytes", "Content-Length": end - start + 1, ...(from === undefined ? {} : { "Content-Range": `bytes ${start}-${end}/${size}` }) });
  if (ask.method === "HEAD") answer.end();
  else createReadStream(file, { start, end }).pipe(answer);
}).listen(0);
const port = server.address().port;

// ---- The page inside of the app ----

let socket;
let id = 0;
async function connect() {
  for (let i = 0; i < 40; i++) {
    try {
      const pid = adb("shell", "pidof", APP).trim().split(/\s+/)[0];
      adb("forward", "tcp:9333", `localabstract:webview_devtools_remote_${pid}`);
      const pages = await (await fetch("http://127.0.0.1:9333/json")).json();
      const page = pages.find((p) => p.url.includes("nuvigo.invalid"));
      if (page) {
        socket = new WebSocket(page.webSocketDebuggerUrl);
        await new Promise((done, fail) => ((socket.onopen = done), (socket.onerror = fail)));
        return;
      }
    } catch {}
    await sleep(1000);
  }
  throw new Error("the page is not there");
}
async function js(code, seconds = 30) {
  const own = ++id;
  const answer = await new Promise((done, fail) => {
    setTimeout(() => fail(new Error(`no answer in ${seconds} s to ${code.slice(0, 120)}`)), seconds * 1000).unref();
    const hear = ({ data }) => {
      const message = JSON.parse(data);
      if (message.id !== own) return;
      socket.removeEventListener("message", hear);
      done(message);
    };
    socket.addEventListener("message", hear);
    socket.send(JSON.stringify({ id: own, method: "Runtime.evaluate", params: { expression: code, awaitPromise: true, returnByValue: true } }));
  });
  if (answer.result?.exceptionDetails) throw new Error(answer.result.exceptionDetails.exception?.description ?? "a mistake in the page");
  return answer.result?.result?.value;
}
async function until(code, seconds, what) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(150)) if (await js(code).catch(() => false)) return true;
  throw new Error(`waited ${seconds} s for ${what}`);
}
const OPEN = "Boolean(NuvigoTV.state.open)";
const PAUSED = "NuvioRouteChunks.getRegistered('player').PlayerScreen.getPlaybackControlPaused()";

// ---- The check ----

async function play(kind) {
  adb("shell", "am", "force-stop", APP);
  adb("shell", "am", "start", "-W", "-n", ENTRY, "--es", "url", `http://10.0.2.2:${port}/${kind}.mkv`);
  await connect();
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
  ok(`${kind}: the video waits`, (await js(PAUSED)) && Math.abs((await js("NuvioRouteChunks.getRegistered('player').PlayerScreen.getPlaybackCurrentSeconds()")) - at) < 0.3);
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
  await connect();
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
  await connect();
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
  ok("anki: Nuvigo finds AnkiDroid", (await js(`${row}.about`)).startsWith("Hold OK"), await js(`${row}.about`));
  await js(`${row}.flip(); 0`);
  await until("NuvigoTV.more().length === 4", 20, "the decks of AnkiDroid");
  console.log("      decks and note types:", JSON.stringify(await js("NuvigoTV.more().slice(2).map((r) => r.values.map(([v]) => v))")));
  await until("!document.getElementById('playerHtmlSubtitles').classList.contains('hidden')", 40, "the subtitle");
  await sleep(6000);
  press("DPAD_UP");
  await until(OPEN, 5, "the words after Up");
  await js("globalThis.heard = []; { const { key } = Nuvigo; Nuvigo.key = (...all) => (heard.push(all.join(' ')), key(...all)); } 0");
  for (const [end, what] of [["now", "holding OK makes a card"], ["already", "AnkiDroid has it, and it is not added twice"]]) {
    await hold(900);
    await until("document.querySelector('.nuvigo-said')", 25, "the word about the card").catch(() => {});
    const said = await js("document.querySelector('.nuvigo-said')?.textContent ?? ''");
    picture(`anki-${end}`);
    ok(`anki: ${what}`, said.includes(`Anki ${end}`), said);
    console.log("      keys that the page heard:", await js("heard.splice(0).join(', ')"));
    await sleep(3000);
  }
  ok("anki: the popup stays open", await js(OPEN));
  press("DPAD_CENTER");
  await until(`!${OPEN}`, 5, "the video after a short OK");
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
writeFileSync(path.join(out, "log.txt"), spawnSync("adb", ["logcat", "-d", "-v", "time", "-t", "4000"], { encoding: "utf8", maxBuffer: 1 << 26 }).stdout ?? "");
console.log(failed ? `${failed} are wrong.` : "Everything passed.");
process.exit(failed ? 1 : 0);
