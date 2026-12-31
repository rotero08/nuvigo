// What the tests of the apps for Android share (tv.mjs here and tests/mobile/phone.mjs): the device behind `adb`, videos
// with subtitles and a server for them, and the page of the study tools inside of the app.
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { createReadStream, mkdirSync, mkdtempSync, statSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { promisify } from "node:util";

export const LINES = ["食べられなかったので、お腹が空いた", "魔王を倒すまでは、国に帰れない", "涼宮さん、放課後ちょっといいかな"];
export const ENGLISH = ["I could not eat, so I am hungry", "I cannot go home until I beat the demon king", "Do you have a moment after school?"];
export const LONG = 20; // seconds from one line to the next
const work = mkdtempSync(path.join(tmpdir(), "nuvigo-android-"));
const out = path.resolve("out");
mkdirSync(out, { recursive: true });
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
export const adb = (...args) => execFileSync("adb", args, { encoding: "utf8", maxBuffer: 1 << 26, timeout: 120000 });
/** For what takes seconds: the stand-ins are in this program, too, and go on answering. Nuvio gives a picture nine seconds. */
export const adbMeanwhile = async (...args) => (await promisify(execFile)("adb", args, { encoding: "utf8", maxBuffer: 1 << 26, timeout: 120000 })).stdout;
export const picture = (name) => writeFileSync(path.join(out, `${name}.png`), execFileSync("adb", ["exec-out", "screencap", "-p"], { maxBuffer: 1 << 26, timeout: 60000 }));
export const press = (key) => adb("shell", "input", "keyevent", `KEYCODE_${key}`);

let failed = 0;
export const ok = (what, right, seen) => {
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
export const port = server.address().port;

// ---- The page inside of the app ----

let socket;
let id = 0;
export async function connectTo(app, query = "") {
  for (let i = 0; i < 40; i++) {
    try {
      const pid = adb("shell", "pidof", app).trim().split(/\s+/)[0];
      adb("forward", "tcp:9333", `localabstract:webview_devtools_remote_${pid}`);
      const pages = await (await fetch("http://127.0.0.1:9333/json")).json();
      const page = pages.find((p) => p.url.includes("nuvigo.invalid") && (query ? p.url.includes(query) : !p.url.includes("page=main")));
      if (page) {
        socket?.close();
        socket = new WebSocket(page.webSocketDebuggerUrl);
        await new Promise((done, fail) => ((socket.onopen = done), (socket.onerror = fail)));
        return;
      }
    } catch {}
    await sleep(1000);
  }
  throw new Error("the page is not there");
}
export async function js(code, seconds = 30) {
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
export async function until(code, seconds, what) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(150)) if (await js(code).catch(() => false)) return true;
  throw new Error(`waited ${seconds} s for ${what}`);
}

/** The log of the device, the result, and the end. */
export function finish() {
  writeFileSync(path.join(out, "log.txt"), spawnSync("adb", ["logcat", "-d", "-v", "time", "-t", "4000"], { encoding: "utf8", maxBuffer: 1 << 26 }).stdout ?? "");
  console.log(failed ? `${failed} are wrong.` : "Everything passed.");
  process.exit(failed ? 1 : 0);
}
