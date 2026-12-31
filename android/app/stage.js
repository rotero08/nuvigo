// Plays the part of Nuvio's TV app for the study tools of the Samsung version, on top of an Android player.
//
// Kotlin (Study.kt) says what is on the screen: `Nuvigo.line`, `.clock`, `.look`, `.key`. It hears what the study
// tools want through `NuvigoApp.tell(name, json)`: "state" says whether they are open and whether there are words to
// open, so that it can decide on a key at once, without asking the page.
(() => {
  "use strict";
  const tell = (name, value = null) => globalThis.NuvigoApp?.tell(name, JSON.stringify(value));
  const clock = { at: 0, since: performance.now(), playing: false, speed: 1 };
  const box = document.getElementById("playerHtmlSubtitles");
  let track = "";
  const seconds = () => (clock.at + (clock.playing ? (performance.now() - clock.since) * clock.speed : 0)) / 1000;

  // ---- The player, as far as the study tools know it ----

  const player = {
    controlsVisible: false,
    getPlaybackCurrentSeconds: seconds,
    getActiveSubtitleSelectionKey: () => track,
    getPlaybackControlPaused: () => !clock.playing,
    togglePause() {
      clock.at = seconds() * 1000;
      clock.since = performance.now();
      clock.playing = !clock.playing;
      tell("play", clock.playing);
    },
    setControlsVisible(visible) {
      if (visible) tell("controls");
    },
    seekPlaybackSeconds(to) {
      Object.assign(clock, { at: to * 1000, since: performance.now() });
      tell("seek", Math.round(to * 1000));
    },
    cleanup() {},
    getControlDefinitions: () => [],
    performControlAction() {},
    collectSubtitleOptionItems: () => [],
    renderHtmlSubtitleOverlayCue() {},
    scheduleHtmlSubtitleOverlayRender() {},
    parseSubtitleCues: () => [],
    fetchSubtitleRawBody: async () => null,
    getTrackProbeUrl: () => "",
  };
  const known = { player: { PlayerScreen: player } };
  globalThis.NuvioRouteChunks = { getRegistered: (name) => known[name], register: (name, exports) => (known[name] = exports) };
  globalThis.__NUVIO_SHARED_MODULES__ = {
    "js/ui/navigation/routerState.js": { Router: { getCurrentScreen: () => player, getCurrent: () => "player" } },
    "js/core/qr/qrCodeGenerator.js": { QrCodeGenerator: { generate: drawCode } },
  };
  let video = null; // its names, for tracking.js
  // `android`: the study tools leave out what Android cannot do yet.
  globalThis.NuvigoTV = {
    android: true,
    phone: globalThis.NuvigoKind?.phone,
    watching: () => video && { ...video, position: seconds(), speed: clock.speed },
    /** Recommendations and stats belong to Nuvio's own pages, so Kotlin asks for them (StudyAdvice.kt). It gets no key while they are off. */
    adviceChanged() {
      clearTimeout(advising);
      advising = setTimeout(() => {
        const own = globalThis.NuvigoTV.adviceOwn();
        tell("advice", own.rows.on || own.numbers.on || own.title.on ? { own, rows: globalThis.NuvigoAdvice.rows(own) } : {});
      }, 200);
    },
  };
  let advising = 0;

  /** A QR code: Kotlin says which squares are black. */
  function drawCode(canvas, text, size) {
    const rows = NuvigoApp.code(text).split("\n");
    const edge = 3;
    const step = Math.max(1, Math.floor(size / (rows.length + 2 * edge)));
    canvas.width = canvas.height = step * (rows.length + 2 * edge);
    const paint = canvas.getContext("2d");
    paint.fillStyle = "#fff";
    paint.fillRect(0, 0, canvas.width, canvas.height);
    paint.fillStyle = "#000";
    rows.forEach((row, y) => [...row].forEach((on, x) => on === "1" && paint.fillRect((x + edge) * step, (y + edge) * step, step, step)));
  }

  // The service that shows pages to a phone is a part of the app here, and not a server of its own.
  const { fetch } = globalThis;
  // The services for tracking do not all let a page read their answers, so Kotlin asks them.
  const asking = new Map();
  let last = 0;
  const outside = (address, { method = "GET", headers = {}, body = "" } = {}) =>
    new Promise((done, fail) => {
      asking.set((last += 1), (said) => (said.status ? done(new Response(said.body, { status: said.status })) : fail(new TypeError("no connection"))));
      NuvigoApp.ask(last, JSON.stringify({ address, method, headers, body }));
    });
  globalThis.fetch = async (address, options) => {
    if (typeof address === "string" && Object.values(globalThis.NuvigoTV.places ?? {}).some((place) => address.startsWith(place))) return outside(address, options);
    if (typeof address !== "string" || !/^http:\/\/127\.0\.0\.1:\d+\/phone-config$/.test(address)) return fetch(address, options);
    const answer = NuvigoApp.phone(options.body);
    return new Response(answer, { status: JSON.parse(answer).error ? 500 : 200 });
  };

  // ---- What Kotlin says ----

  let told = "";
  let connected = "";
  /** `open`: every key is for the page. `words`: the key for words has something to open. */
  function state() {
    const study = globalThis.NuvigoTV;
    if (!study?.inPlayer?.()) return;
    const open = Boolean(study.state?.open || study.panel?.isOpen?.() || study.addOpen?.());
    const words = Boolean(study.ready && !open && (study.current() || (study.empty() && Number(study.settings.explained ?? 0) < 3)));
    const now = { open, choosing: Boolean(study.state?.open), live: document.documentElement.classList.contains("nuvigo-live"), words, first: Boolean(study.second?.drawsFirst?.()), away: study.hides("main"), log: study.settings.trackButton, button: study.settings.button, zones: study.zones?.() };
    const accounts = JSON.stringify(study.connections?.() ?? null);
    if (accounts !== connected) tell("accounts", JSON.parse((connected = accounts)));
    const text = JSON.stringify(now);
    if (text === told) return;
    told = text;
    tell("state", now);
  }

  globalThis.Nuvigo = {
    /** The subtitle that is drawn now, or nothing. */
    line(text) {
      const same = box.textContent === (text ?? "");
      if (same && box.classList.contains("hidden") === !text) return;
      box.replaceChildren();
      box.classList.toggle("hidden", !text);
      if (text) {
        const cue = document.createElement("div");
        cue.className = "player-html-subtitle-cue";
        const glyphs = document.createElement("span");
        glyphs.className = "player-html-subtitle-glyphs";
        glyphs.textContent = text;
        cue.append(glyphs);
        box.append(cue);
      }
      setTimeout(state);
    },
    /** What plays, or null: its names and its length and outro in seconds. */
    video(about) {
      video = about;
    },
    /** The answer to a question of ours. Without a status there is none. */
    asked(id, said) {
      asking.get(id)?.(said);
      asking.delete(id);
    },
    /** Which subtitle is chosen. Lines from before belong to another one. */
    track(name) {
      track = name;
      setTimeout(state);
    },
    /** Where the video is, in milliseconds, and whether it plays. */
    clock(at, playing, speed = 1) {
      Object.assign(clock, { at, playing, speed, since: performance.now() });
    },
    /** How Nuvio draws the subtitle, in parts of the height of the picture. */
    look({ size, bottom, color, bold }) {
      const { style } = document.documentElement;
      if (size) style.setProperty("--line-size", `${size * 100}vh`);
      if (bottom !== undefined) style.setProperty("--line-bottom", `${bottom * 100}vh`);
      if (color) style.setProperty("--line-color", color);
      if (bold !== undefined) style.setProperty("--line-weight", bold ? 700 : 500);
    },
    /** A key of the remote, with the number that it has in a page. */
    key(code, down, repeat) {
      const event = new KeyboardEvent(down ? "keydown" : "keyup", { bubbles: true, cancelable: true, repeat });
      Object.defineProperty(event, "keyCode", { value: code });
      document.body.dispatchEvent(event);
      // Kotlin has guessed that a key opens something, so it hears the state again even when that is the same.
      setTimeout(() => ((told = ""), state()));
    },
    settings(page) {
      const study = globalThis.NuvigoTV;
      // One press on AniList shows the code at once, as for Nuvio's other services.
      if (page === "anilist" && !study.settings.trackToken) study.showAccounts("AniList");
      else study.panel.open(page, null, true);
      state();
    },
    state: () => ((told = ""), state()),
  };
  setInterval(state, 250);
  // What a finger or a key has done is known at once.
  for (const kind of ["click", "keyup"]) addEventListener(kind, () => setTimeout(state));
  // The study tools are in the scripts after this one, and take a moment to find the player. Kotlin asks for them as
  // soon as it hears this.
  const wait = setInterval(() => {
    if (!globalThis.NuvigoTV.inPlayer?.()) return;
    clearInterval(wait);
    tell("loaded");
    globalThis.NuvigoTV.adviceChanged();
  }, 30);
})();
