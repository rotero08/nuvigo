// What the checks play: a video that is only a picture, with Japanese subtitles as SRT and as ASS, and some in others.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { LG } from "./tv.mjs";

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const WORK = path.join(ROOT, "target/tv");
export const PICTURES = path.join(ROOT, "target/tv-check");
export const CHROMIUM = process.env.CHROMIUM ?? path.join(WORK, "chrome/chrome-headless-shell-linux64/chrome-headless-shell");

export const LINES = [
  "困っている人を見ると、助けたくなるんだ。",
  "この剣は俺の父さんの形見なんだ",
  "お前、昨日どこに行ってたんだよ？\nそんなこと言われても困るんですけど……",
  "食べられなかったので、お腹が空いた",
  "Hello there.",
  "魔王を倒すまでは、国に帰れない",
  "すっごーい！こんなの初めて見た！",
  "涼宮さん、放課後ちょっといいかな",
];
const FIRST = 1; // second of the first line
const EACH = 4; // seconds from one to the next
const SHOWN = 3;
export const at = (i) => FIRST + i * EACH;
const clock = (seconds, dot) => `0${Math.floor(seconds / 3600)}:${String(Math.floor(seconds / 60) % 60).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}${dot}`;
const asSrt = (lines) => lines.map((line, i) => `${i + 1}\n${clock(at(i), ",000")} --> ${clock(at(i) + SHOWN, ",000")}\n${line}\n`).join("\n");
const srt = asSrt(LINES);
export const ENGLISH = LINES.map((_, i) => `This is line ${i + 1}.`);
export const GERMAN = ["Er ging gestern mit Freunden aus.", "Er sah das Haus."];
export const SHORTER = ["存分に食べる", "一緒に行く", "持って来る人", "国が上がる"];
export const CHINESE = ["我们在学习中文。", "我们学习了。"];
const ass = `[Script Info]
ScriptType: v4.00+
PlayResX: 1920
PlayResY: 1080

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Noto Sans JP,72,&H00FFFFFF,&H000000FF,&H00202020,&H80000000,-1,0,0,0,100,100,0,0,1,4,2,2,60,60,60,1
Style: Top,Noto Sans JP,60,&H0000FFFF,&H000000FF,&H00202020,&H80000000,0,0,0,0,100,100,0,0,1,4,2,8,60,60,60,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
${LINES.map((line, i) => `Dialogue: 0,${clock(at(i), ".00").slice(1)},${clock(at(i) + SHOWN, ".00").slice(1)},Default,,0,0,0,,${line.replace("\n", "\\N")}`).join("\n")}
Dialogue: 0,0:00:09.00,0:00:12.00,Top,,0,0,0,,学校の前
`
  // Some files have the two lines of a subtitle as two, and the lower one can come first.
  .replace(/^(.*)魔王を倒すまでは、国に帰れない$/m, "$1国に帰れない\n$1魔王を倒すまでは、");
const scene = path.join(PICTURES, "scene.jpg"); // any picture, to judge how readable things are over it
export const files = { "/video.mkv": "", "/lines.srt": srt, "/lines.ass": ass, "/english.srt": asSrt(ENGLISH), "/other.srt": asSrt(ENGLISH.map((line) => `Again: ${line}`)), "/empty.srt": "", "/german.srt": asSrt(GERMAN), "/chinese.srt": asSrt(CHINESE), "/shorter.srt": asSrt(SHORTER), "/scene.jpg": existsSync(scene) ? readFileSync(scene) : "" };

const newest = () => {
  const out = path.join(WORK, "out");
  const all = existsSync(out) ? readdirSync(out).filter((name) => (LG ? /webOS-\d.*\.ipk$/ : /\.wgt$/).test(name)) : [];
  if (!all.length) throw new Error("there is no package in target/tv/out: run tv/build.py");
  return path.join(out, all[0]);
};

/** The folder with the files of the package that tv/build.py has made. */
export async function unpacked(file = newest()) {
  const folder = path.join(WORK, LG ? "unpacked-lg" : "unpacked");
  const stamp = path.join(folder, ".from");
  const from = `${file} ${statSync(file).mtimeMs}`;
  if (!existsSync(stamp) || readFileSync(stamp, "utf8") !== from) {
    rmSync(folder, { recursive: true, force: true });
    mkdirSync(folder, { recursive: true });
    // An .ipk is an "ar" with a tar in it, and Python reads only the tar.
    if (LG) execFileSync("python3", ["-I", "-c", AR, file, folder]);
    else execFileSync("python3", ["-I", "-m", "zipfile", "-e", file, folder]);
    writeFileSync(stamp, from);
  }
  return folder;
}
const AR = `
import io, sys, tarfile
data, at = open(sys.argv[1], "rb").read(), 8
while at < len(data):
    name, size = data[at:at + 16].decode().strip().rstrip("/"), int(data[at + 48:at + 58])
    if name.startswith("data.tar"):
        with tarfile.open(fileobj=io.BytesIO(data[at + 60:at + 60 + size])) as tar:
            for part in tar:
                app, service = part.name.split("/applications/space.nuvigo.webos/", 1), part.name.split("/services/", 1)
                if part.isfile() and (len(app) == 2 or len(service) == 2):
                    part.name = app[1] if len(app) == 2 else "services/" + service[1]
                    tar.extract(part, sys.argv[2], filter="data")
    at += 60 + size + size % 2
`;

/** The same lines as subtitles inside of the file, which the TV's own player reads. */
export const INSIDE = `__tv.tracks = [{ index: 0, type: "VIDEO", extra_info: '{"fourCC":"video/x-h264","Width":"1920","Height":"1080"}' }, { index: 1, type: "AUDIO", extra_info: '{"language":"jpn","channels":"2","fourCC":"audio/mpeg"}' }, { index: 2, type: "TEXT", extra_info: '{"track_num":"0","track_lang":"jpn","subtitle_type":"-1","fourCC":"text/plain"}' }];
__tv.texts = ${JSON.stringify(LINES.map((line, i) => [at(i), at(i) + SHOWN, line]))};`;

/** Opens the player with the video, and waits until it plays. `subtitles` is null for those inside of the file. */
export async function play(tv, { subtitles, language = "jpn", more = [], chosen = true } = {}) {
  await tv.until(`Boolean(globalThis.__NUVIO_SHARED_MODULES__?.["js/ui/navigation/routerState.js"] && document.querySelector("#app, .screen, body > div"))`, 20, "Nuvio to start");
  await tv.until(`!document.getElementById("nuvio-startup-splash")`, 20, "the first screen");
  const url = `${tv.address}/video.mkv`;
  const candidate = { id: "one", url, title: "Test", name: "Test", addonName: "Test", subtitles: subtitles === null ? [] : [{ id: "ja", url: `${tv.address}/${subtitles ?? "lines.srt"}`, lang: language }, ...more.map(([file, lang], i) => ({ id: `more-${i}`, url: `${tv.address}/${file}`, lang }))] };
  await tv.js(`globalThis.__NUVIO_SHARED_MODULES__["js/ui/navigation/routerState.js"].Router.navigate("player", ${JSON.stringify({ streamUrl: url, itemId: "tt0000001", videoId: "tt0000001", itemType: "movie", itemTitle: "Test", playerTitle: "Test", streamCandidates: [candidate] })}); 0`);
  await tv.until(`__tv.state === "PLAYING"`, 15, "the video to play");
  // On an LG, Nuvio asks the file for its own subtitles first.
  if (LG && chosen && subtitles !== null && language === "jpn") await tv.until(`NuvigoTV.player()?.selectedAddonSubtitleId`, 12, "Nuvio to choose the subtitle");
  await tv.js(`document.head.insertAdjacentHTML("beforeend", "<style>#player{background:#000 url(/scene.jpg) center/cover!important}#avPlayerObject{display:none!important}</style>"); 0`);
}

export const own = (name) => readFileSync(path.join(ROOT, "tv/app", name), "utf8");
