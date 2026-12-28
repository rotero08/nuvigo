// A stand-in for the TV: Chromium with the parts of Tizen that Nuvio asks for, a player that only counts the
// time, and a remote that presses real keys. Everything outside of this computer is out of reach, so no
// account and no service of anybody is touched.
import { spawn } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";

/** The app for LG: LG=1. */
export const LG = Boolean(process.env.LG);
/** What the checks run in the page, for a browser that is as old as the TV: OLDER=1. */
const lower = process.env.OLDER ? ((esbuild) => (code) => esbuild.transformSync(code, { target: "chrome64" }).code)(createRequire(new URL("../../target/tv/nuvio/package.json", import.meta.url))("esbuild")) : (code) => code;

export const KEY = { left: 37, up: 38, right: 39, down: 40, ok: 13, back: LG ? 461 : 10009, play: 415, pause: 19, toggle: 10252 };
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp", ".srt": "text/plain; charset=utf-8", ".ass": "text/plain; charset=utf-8", ".wasm": "application/wasm", ".xml": "text/xml" };

/** Runs in the page before Nuvio does. */
function standIn(lgTv) {
  const tv = (window.__tv = { lg: lgTv, state: "NONE", at: 0, since: 0, duration: 1440000, tracks: [], calls: [], control: null, exited: 0, silent: false });
  const now = (tv.now = () => (tv.state === "PLAYING" ? tv.at + (Date.now() - tv.since) * (tv.speed ?? 1) : tv.at));
  const set = (state) => {
    tv.at = now();
    tv.since = Date.now();
    tv.state = state;
  };
  // A TV can only start at a key picture, and takes the next one after the place that it is asked for.
  const key = (ms) => (tv.keys ? Math.ceil(Math.max(ms, 0) / tv.keys) * tv.keys : ms);
  const known = {
    open: (url) => ((tv.url = url), (tv.at = 0), set("IDLE")),
    close: () => set("NONE"),
    setListener: (listener) => (tv.listener = listener),
    prepareAsync(done) {
      setTimeout(() => {
        set("READY");
        tv.listener?.onbufferingstart?.();
        tv.listener?.onbufferingcomplete?.();
        done?.();
      }, 60);
    },
    play: () => set("PLAYING"),
    pause: () => set("PAUSED"),
    stop: () => ((tv.at = 0), set("IDLE")),
    getState: () => tv.state,
    getCurrentTime: () => Math.round(now()),
    getDuration: () => tv.duration,
    seekTo(ms, done) {
      // The clock is still at the old place until the TV has got there.
      setTimeout(() => {
        tv.at = key(ms);
        tv.since = Date.now();
        done?.();
      }, 120);
    },
    jumpForward: (ms) => (tv.at = key(now() + ms), tv.since = Date.now()),
    jumpBackward: (ms) => (tv.at = key(now() - ms), tv.since = Date.now()),
    setSpeed: (speed) => (set(tv.state), (tv.speed = speed)),
    getTotalTrackInfo: () => tv.tracks,
    getCurrentStreamInfo: () => tv.tracks.filter((t) => t.type !== "TEXT").slice(0, 2),
    getStreamingProperty: () => "",
  };
  const avplay = new Proxy(known, {
    get: (all, name) => (...given) => {
      if (!["getState", "getCurrentTime", "getDuration", "getTotalTrackInfo", "getCurrentStreamInfo"].includes(name)) tv.calls.push([name, given.filter((g) => typeof g !== "function" && typeof g !== "object")]);
      return all[name]?.(...given);
    },
  });
  setInterval(() => tv.state === "PLAYING" && tv.listener?.oncurrentplaytime?.(Math.round(now())), 250);
  // Subtitles of the file as the TV says them: once, with their time, and with a zero at the end.
  let said = -1;
  setInterval(() => {
    const at = now() / 1000;
    const i = tv.state === "PLAYING" ? (tv.texts ?? []).findIndex(([from, to]) => at >= from && at < to) : said;
    if (i !== said && i >= 0) tv.listener?.onsubtitlechange?.((tv.texts[i][1] - at) * 1000, `${tv.texts[i][2]}\n\0`, 0, []);
    said = i;
  }, 40);
  if (tv.lg) return lg();
  window.webapis = { avplay, network: { getIp: () => "127.0.0.1" }, productinfo: { getModel: () => "TEST", isUdPanelSupported: () => true }, appcommon: { setScreenSaver() {}, AppCommonScreenSaverState: {} } };
  window.tizen = {
    application: {
      getCurrentApplication: () => ({
        appInfo: { id: "NuvigoTV01.Nuvigo", packageId: "NuvigoTV01", version: "0" },
        getRequestedAppControl: () => (tv.control ? { appControl: tv.control } : null),
        exit: () => (tv.exited += 1),
        hide() {},
      }),
      launchAppControl: (_, __, ___, fail) => setTimeout(() => fail?.({ message: "no services here" }), 10),
      launch: (_, __, fail) => setTimeout(() => fail?.({ message: "no services here" }), 10),
    },
    ApplicationControl: class {},
    ApplicationControlData: class {},
    systeminfo: {
      getCapability: (name) => (name.endsWith("platform.version") ? "9.0" : name.endsWith("web.service") ? false : null),
      getPropertyValue: (_, done) => done?.({}),
    },
    tvinputdevice: { registerKey() {}, getSupportedKeys: () => [] },
  };

  /** An LG plays in the page's own video element, and its services answer over a bridge. */
  function lg() {
    const known = Object.getOwnPropertyDescriptors(HTMLMediaElement.prototype);
    const ours = (video) => video.id === "videoPlayer";
    const say = (video, ...names) => names.forEach((name) => video.dispatchEvent(new Event(name)));
    const range = () => ({ length: 1, start: () => 0, end: () => tv.duration / 1000 });
    const value = (name, get, set) =>
      Object.defineProperty(HTMLMediaElement.prototype, name, {
        ...known[name],
        get() {
          return ours(this) ? get(this) : known[name].get.call(this);
        },
        ...(set && {
          set(given) {
            if (ours(this)) set(this, given);
            else known[name].set.call(this, given);
          },
        }),
      });
    const does = (name, work) =>
      (HTMLMediaElement.prototype[name] = function (...given) {
        return ours(this) ? work(this) : known[name].value.apply(this, given);
      });
    const open = (video) => {
      const url = video.getAttribute("src") || video.querySelector("source")?.src;
      if (!url) return set("NONE");
      if (tv.url === url && tv.state !== "NONE") return;
      Object.assign(tv, { url, at: 0 });
      set("IDLE");
      setTimeout(() => {
        if (tv.url !== url) return;
        if (tv.state === "IDLE") set("READY");
        say(video, "loadstart", "durationchange", "loadedmetadata", "loadeddata", "canplay", "canplaythrough");
        if (video.autoplay) video.play();
      }, 60);
    };
    value("src", (video) => video.getAttribute("src") ?? "", (video, url) => (video.setAttribute("src", url), open(video)));
    value("currentSrc", () => tv.url ?? "");
    value("currentTime", () => now() / 1000, (video, s) => {
      tv.calls.push(["seekTo", [s * 1000]]);
      Object.assign(tv, { at: s * 1000, since: Date.now(), seeking: true });
      say(video, "seeking");
      setTimeout(() => ((tv.seeking = false), say(video, "seeked", "timeupdate")), 30);
    });
    value("duration", () => (["NONE", "IDLE"].includes(tv.state) ? NaN : tv.duration / 1000));
    value("paused", () => tv.state !== "PLAYING");
    value("ended", () => false);
    value("seeking", () => Boolean(tv.seeking));
    value("readyState", () => (["NONE", "IDLE"].includes(tv.state) ? 0 : 4));
    value("networkState", () => (tv.url ? 1 : 0));
    value("error", () => null);
    value("buffered", range);
    value("seekable", range);
    // There is no video at the address. The browser says so whenever it has found out, and Nuvio would show that error.
    addEventListener("error", (event) => event.isTrusted && ours(event.target) && event.stopImmediatePropagation(), true);
    does("canPlayType", () => "probably");
    does("load", open);
    does("play", async (video) => {
      open(video);
      if (tv.state === "PLAYING") return;
      tv.calls.push(["play", []]);
      set("PLAYING");
      say(video, "play", "playing");
    });
    does("pause", (video) => {
      if (tv.state !== "PLAYING") return;
      tv.calls.push(["pause", []]);
      set("PAUSED");
      say(video, "pause");
    });
    setInterval(() => tv.state === "PLAYING" && document.getElementById("videoPlayer") && say(document.getElementById("videoPlayer"), "timeupdate"), 250);
    window.webOSSystem = window.PalmSystem = { identifier: "space.nuvigo.webos 1", deviceInfo: JSON.stringify({ platformVersionMajor: 6, platformVersion: "6.0.0", modelName: "TEST" }), platformBack: () => (tv.exited += 1), windowOrientation: "", launchParams: "{}", stageReady() {}, activate() {} };
    const knows = {
      "space.nuvigo.webos.plugin.service/ping": { returnValue: true, protocolVersion: 1, serviceVersion: 1, runtimeVersion: "test", quickjsVersion: "test", workerSupport: true, maxConcurrency: 10, memoryTier: "bounded", jsPluginCapability: true, networkBoundary: true, port: 2721 },
      // Until Nuvio knows what is in the file, it asks again and again and chooses no subtitle.
      "space.nuvigo.webos.service/tracks": { returnValue: true, tracks: [{ id: 1, type: "video", codec: "h264" }, { id: 2, type: "audio", codec: "aac", language: "jpn" }] },
    };
    window.PalmServiceBridge = class {
      call(address, text) {
        tv.calls.push([address, [text]]);
        const right = Object.entries(knows).find(([name]) => address.endsWith(name))?.[1] ?? { returnValue: false, errorCode: -1, errorText: "no services here" };
        setTimeout(() => this.onservicecallback?.(JSON.stringify(right)), 5);
      }
      cancel() {}
    };
  }
}

function serve(folder, extra) {
  const server = createServer((ask, answer) => {
    const name = decodeURIComponent(new URL(ask.url, "http://tv").pathname);
    const mine = extra[name];
    if (mine !== undefined) {
      const text = typeof mine === "function" ? mine(ask) : mine;
      answer.writeHead(200, { "content-type": TYPES[path.extname(name)] ?? "application/octet-stream", "access-control-allow-origin": "*" });
      return answer.end(text);
    }
    const file = path.join(folder, path.normalize(name));
    if (!file.startsWith(folder) || !existsSync(file) || !statSync(file).isFile()) return answer.writeHead(404).end();
    answer.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
    createReadStream(file).pipe(answer);
  });
  return new Promise((done) => server.listen(0, "127.0.0.1", () => done(server)));
}

export class Tv {
  /**
   * Opens the app from an unpacked package. `files` are answers of the server by their path. `settings` are those of the
   * study tools at the first start, or null for somebody who has just installed the app.
   */
  static async open({ folder, chromium, files = {}, pictures, slow = 1, before = "", settings = { language: "ja", again: false } }) {
    const tv = new Tv();
    Object.assign(tv, { pictures, problems: [], files, waiting: new Map(), id: 0 });
    tv.server = await serve(folder, files);
    tv.address = `http://127.0.0.1:${tv.server.address().port}`;
    tv.profile = mkdtempSync(path.join(tmpdir(), "nuvigo-tv-"));
    tv.browser = spawn(chromium, [
      "--remote-debugging-port=0", `--user-data-dir=${tv.profile}`, "--window-size=1920,1080", "--force-device-scale-factor=1", "--hide-scrollbars", "--mute-audio", ...(/headless/.test(path.basename(chromium)) ? [] : ["--headless", "--no-sandbox", "--disable-gpu"]),
      "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1", `--user-agent=Mozilla/5.0 (${LG ? "Web0S; Linux/SmartTV" : `SMART-TV; LINUX; Tizen ${process.env.OLDER ? "5.5" : "9.0"}`}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${process.env.OLDER ? "68.0.3440.0" : "120.0.6099.5"} TV Safari/537.36`, "about:blank",
    ]);
    const debug = await new Promise((done, fail) => {
      let said = "";
      tv.browser.stderr.on("data", (text) => {
        said += text;
        const found = String(text).match(/ws:\/\/\S+/);
        if (found) done(found[0]);
      });
      tv.browser.on("exit", (code) => fail(new Error(`Chromium ended with ${code}: ${said.trim().split("\n").slice(-3).join(" ").slice(0, 400)}`)));
      setTimeout(() => fail(new Error("Chromium does not answer")), 15000).unref();
    });
    tv.port = new URL(debug).port;
    const page = (await (await fetch(`http://127.0.0.1:${tv.port}/json`)).json()).find((t) => t.type === "page");
    if (pictures) {
      mkdirSync(pictures, { recursive: true });
      writeFileSync(path.join(pictures, "open"), page.webSocketDebuggerUrl);
    }
    await tv.connect(page.webSocketDebuggerUrl);
    await tv.send("Page.enable");
    await tv.send("Runtime.enable");
    if (slow > 1) await tv.send("Emulation.setCPUThrottlingRate", { rate: slow });
    await tv.send("Page.addScriptToEvaluateOnNewDocument", { source: lower(`(${standIn})(${LG});${settings ? `try { localStorage.getItem("nuvigo.study") ?? localStorage.setItem("nuvigo.study", ${JSON.stringify(JSON.stringify(settings))}); } catch (_) {}` : ""}${before}`) });
    await tv.send("Page.navigate", { url: `${tv.address}/index.html` });
    return tv;
  }

  /**
   * Another page in the same browser, such as the one that a phone shows. `web(address)` plays the internet for it:
   * the text of a page, or `{ to }` for one that leads on.
   */
  async page(address, web = null) {
    const page = new Tv();
    const { id, webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${this.port}/json/new?${encodeURIComponent(web ? "about:blank" : address)}`, { method: "PUT" })).json();
    Object.assign(page, { problems: [], waiting: new Map(), id: 0, leave: () => (page.socket.close(), fetch(`http://127.0.0.1:${this.port}/json/close/${id}`)) });
    await page.connect(webSocketDebuggerUrl);
    await page.send("Runtime.enable");
    if (web) {
      page.asked = ({ requestId, request }) => {
        const said = web(request.url);
        const headers = said?.to ? [{ name: "Location", value: said.to }] : [{ name: "Content-Type", value: "text/html; charset=utf-8" }];
        void page.send("Fetch.fulfillRequest", { requestId, responseCode: said?.to ? 302 : said ? 200 : 404, responseHeaders: headers, body: Buffer.from(typeof said === "string" ? said : "").toString("base64") });
      };
      await page.send("Fetch.enable", { patterns: [{ urlPattern: "https://*" }] });
      await page.send("Page.navigate", { url: address });
    }
    return page;
  }

  /** Talks to one that is open already: `--js` in a second terminal. */
  static async join(pictures) {
    const tv = new Tv();
    Object.assign(tv, { pictures, problems: [], waiting: new Map(), id: 0 });
    await tv.connect(readFileSync(path.join(pictures, "open"), "utf8"));
    return tv;
  }

  async connect(address) {
    this.socket = new WebSocket(address);
    await new Promise((done, fail) => ((this.socket.onopen = done), (this.socket.onerror = () => fail(new Error("no TV is open")))));
    this.socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (message.id) return this.waiting.get(message.id)?.(message);
      if (message.method === "Fetch.requestPaused") return this.asked?.(message.params);
      if (message.method === "Runtime.exceptionThrown") {
        const { exceptionDetails: e } = message.params;
        this.problems.push(`${e.exception?.description ?? e.text} (${e.url ?? ""}:${e.lineNumber})`);
      }
      if (message.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(message.params.type)) this.problems.push(message.params.args.map((a) => a.value ?? a.description ?? "").join(" "));
    };
  }

  send(method, params = {}) {
    return new Promise((done, fail) => {
      const id = ++this.id;
      this.waiting.set(id, (message) => {
        this.waiting.delete(id);
        if (message.error) fail(new Error(`${method}: ${message.error.message}`));
        else done(message.result);
      });
      this.socket.send(JSON.stringify({ id, method, params }));
    });
  }

  /** The value of an expression in the page. Promises are waited for. */
  async js(expression) {
    const { result, exceptionDetails: e } = await this.send("Runtime.evaluate", { expression: lower(expression), awaitPromise: true, returnByValue: true, userGesture: true });
    if (e) throw new Error(`${e.exception?.description ?? e.text}\n  in ${expression.slice(0, 200)}`);
    return result.value;
  }

  async until(expression, seconds = 8, what = expression) {
    const end = Date.now() + seconds * 1000;
    for (;;) {
      const value = await this.js(expression).catch(() => undefined);
      if (value) return value;
      if (Date.now() > end) throw new Error(`waited ${seconds} s for: ${what}`);
      await sleep(40);
    }
  }

  /** Presses a button of the remote. `held` is how often it repeats before it is let go. */
  async key(name, held = 0) {
    const code = KEY[name] ?? name;
    const event = { windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, key: { 13: "Enter", 37: "ArrowLeft", 38: "ArrowUp", 39: "ArrowRight", 40: "ArrowDown" }[code] ?? "XF86" };
    for (let i = 0; i <= held; i++) {
      await this.send("Input.dispatchKeyEvent", { type: "rawKeyDown", autoRepeat: i > 0, ...event });
      if (held) await sleep(80);
    }
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
  }

  async picture(name) {
    const { data } = await this.send("Page.captureScreenshot", { format: "png" });
    const file = path.join(this.pictures, `${name}.png`);
    writeFileSync(file, Buffer.from(data, "base64"));
    return file;
  }

  async close() {
    this.browser?.removeAllListeners("exit");
    this.browser?.kill();
    this.server?.close();
    this.server?.closeAllConnections();
    this.socket.close();
    if (this.profile) {
      await sleep(300);
      rmSync(this.profile, { recursive: true, force: true, maxRetries: 5 });
    }
  }
}
