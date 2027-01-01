// Runs inside Nuvio's player page: draws the subtitles, the dictionary popup, the subtitle list and the settings.
// Everything it shows comes from Nuvigo through a socket on this computer.
(() => {
"use strict";

const { base, platform, css } = window.studyTools;
const nuvio = document.getElementById("playerRoot");
if (!nuvio) return;

// ---- Helpers ----

const el = (tag, props = {}, ...children) => {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === "html") node.innerHTML = value;
    else if (key === "data") Object.assign(node.dataset, value);
    else if (key in node || typeof value === "function") node[key] = value;
    else node.setAttribute(key, value);
  }
  node.append(...children.flat(3).filter(c => c !== undefined && c !== null && c !== false));
  return node;
};
const clamp = (n, low, high) => Math.max(low, Math.min(high, n));
const within = (r, x, y, by = 0) => x >= r.left - by && x <= r.right + by && y >= r.top - by && y <= r.bottom + by;

const ICONS = {
  add: '<path d="M12 5v14M5 12h14"/>',
  open: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
  audio: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11"/>',
  back: '<path d="M14.5 5.5 8 12l6.5 6.5"/>',
  close: '<path d="m6.5 6.5 11 11M17.5 6.5l-11 11"/>',
  fold: '<path d="m7 10 5 5 5-5"/>',
  up: '<path d="m7 14 5-5 5 5"/>',
  busy: '<path d="M12 4a8 8 0 1 1-8 8"/>',
  menu: '<path d="M4 6.5h16M4 12h16M4 17.5h9"/>',
  next: '<path d="m9.5 5.5 6.5 6.5-6.5 6.5"/>',
  minus: '<path d="M5 12h14"/>',
  undo: '<path d="M8.5 5 5 8.5 8.5 12M5.5 8.5H14a5 5 0 0 1 0 10H9"/>',
  grip: '<path stroke-width="2.6" d="M9 6.5h.01M15 6.5h.01M9 12h.01M15 12h.01M9 17.5h.01M15 17.5h.01"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.8"/>',
  check: '<path d="m5.5 12.5 4.5 4.5 9-9.5"/>',
  warning: '<path d="M12 4.5 20.5 19h-17zM12 10.2v4M12 16.6v.01"/>',
  // The pages of the settings
  search: '<circle cx="11" cy="11" r="6.3"/><path d="m15.7 15.7 4.3 4.3"/>',
  popup: '<path d="M5.5 4.5h13a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2H14L12 19l-2-3H5.5a2 2 0 0 1-2-2V6.5a2 2 0 0 1 2-2ZM7.5 8.5H13M7.5 12h9"/>',
  subtitles: '<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="M7 15.5h10"/>',
  "subtitles-second": '<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="M7 8.5h10M9.5 15.5h5"/>',
  book: '<path d="M12 6.5C10.5 5.2 8 4.6 4 4.6V17.5c4 0 6.5.6 8 1.9 1.5-1.3 4-1.9 8-1.9V4.6c-4 0-6.5.6-8 1.9ZM12 6.5v12.9"/>',
  cards: '<rect x="3.5" y="8" width="13" height="11.5" rx="2"/><path d="M7.5 4.5H18.5a2 2 0 0 1 2 2V15.5"/>',
  image: '<rect x="3.5" y="5" width="17" height="14" rx="2.5"/><circle cx="8.7" cy="10" r="1.4"/><path d="m4.5 17 4.3-4 3 2.4 3.7-4 4.5 4.3"/>',
  speaker: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11"/>',
  keyboard: '<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6.5 10h.01M10.2 10h.01M13.9 10h.01M17.5 10h.01M8 14h8"/>',
  list: '<path d="M8.5 6.5H20M8.5 12H20M8.5 17.5H20M4.2 6.5h.01M4.2 12h.01M4.2 17.5h.01"/>',
  player: '<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="m10.2 9.2 4.6 2.8-4.6 2.8z"/>',
  read: '<path d="M4 8.5V6a2 2 0 0 1 2-2h2.5M15.5 4H18a2 2 0 0 1 2 2v2.5M20 15.5V18a2 2 0 0 1-2 2h-2.5M8.5 20H6a2 2 0 0 1-2-2v-2.5M8 9.5h8M8 14.5h5"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M10.3 4.6a1.8 1.8 0 0 1 3.4 0 1.8 1.8 0 0 0 2.6 1.1 1.8 1.8 0 0 1 2.4 2.4 1.8 1.8 0 0 0 1.1 2.6 1.8 1.8 0 0 1 0 3.4 1.8 1.8 0 0 0-1.1 2.6 1.8 1.8 0 0 1-2.4 2.4 1.8 1.8 0 0 0-2.6 1.1 1.8 1.8 0 0 1-3.4 0 1.8 1.8 0 0 0-2.6-1.1 1.8 1.8 0 0 1-2.4-2.4 1.8 1.8 0 0 0-1.1-2.6 1.8 1.8 0 0 1 0-3.4 1.8 1.8 0 0 0 1.1-2.6 1.8 1.8 0 0 1 2.4-2.4 1.8 1.8 0 0 0 2.6-1.1Z"/>',
  log: '<circle cx="12" cy="12" r="8.2"/><path d="m8.3 12.3 2.6 2.6 4.9-5.4"/>',
  compass: '<circle cx="12" cy="12" r="8.2"/><path d="m15.4 8.6-2.1 4.7-4.7 2.1 2.1-4.7z"/>',
  update: '<path d="M19.5 12a7.5 7.5 0 1 1-2.3-5.4M19.7 3.8v4h-4"/>',
};
const icon = name => `<svg viewBox="0 0 24 24" style="fill:none;stroke:currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] || ICONS.list}</svg>`;
const tool = (action, name, title, props = {}) => el("button", { type: "button", className: "tool", title, html: icon(name), data: { do: action }, ...props });

/** A message to Nuvio itself, the way its own buttons send them. */
const tellNuvio = (type, value = 0) => {
  const bridge = window.webkit?.messageHandlers?.player || window.chrome?.webview;
  bridge?.postMessage({ type, value });
};

// ---- Connection ----

let socket = null;
let nextId = 1;
let lost = 0;
const waiting = new Map();

const connect = () => {
  socket = new WebSocket(`${base.replace("http", "ws")}/ws`);
  socket.onopen = () => { lost = 0; };
  socket.onmessage = event => receive(JSON.parse(event.data));
  socket.onclose = () => {
    for (const { reject } of waiting.values()) reject(new Error("Nuvigo is not running"));
    waiting.clear();
    // Without the program behind this page there are no subtitles here, so Nuvio shows its own again.
    if (++lost === 3 && config) {
      closePopup();
      for (const slot of Object.keys(subs)) setLine(slot, "");
      tellNuvio("subtitleVisibility", 1);
    }
    window.setTimeout(connect, 1000);
  };
};
/** Sends a request and waits for its answer. */
const ask = (cmd, data = {}) => new Promise((resolve, reject) => {
  if (socket.readyState !== WebSocket.OPEN) return reject(new Error("Nuvigo is not running"));
  const id = nextId++;
  waiting.set(id, { resolve, reject });
  socket.send(JSON.stringify({ ...data, cmd, id }));
});
/** Sends a request whose errors are only shown. */
const tell = (cmd, data) => ask(cmd, data).catch(error => toast(error.message, "error"));

const receive = message => {
  switch (message.type) {
    case "answer": {
      const request = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) request?.reject(new Error(message.error));
      else request?.resolve(message.data);
      break;
    }
    case "hello":
      // The program may be another one than before.
      Object.assign(panel, { about: null, newest: 0 });
      if (dock.told) dock.told = "something else";
      applyConfig(message.config);
      if (panel.open) refresh();
      break;
    case "config":
      applyConfig(message.config);
      break;
    case "settings":
      panel.newest = message.revision;
      catchUp();
      break;
    case "line":
      setLine(message.slot, message.text);
      break;
    case "ruby":
      setRuby(message.slot, message.text, message.parts);
      break;
    case "pause":
      setPaused(message.paused);
      break;
    case "seek":
      closePopup();
      break;
    case "visible":
      visible = message.visible;
      layout();
      break;
    case "hidden":
      hidden = message.hidden;
      layout();
      break;
    case "tracks":
      tracks = message;
      if (!list.chosen) list.slot = tracks.learned;
      Object.values(subs).forEach(nameLanguage);
      if (list.open) loadList();
      break;
    case "picture-taken":
      showOnlyVideo(false);
      toast("Reading the text…");
      break;
    case "closed":
      setLine("primary", "");
      setLine("secondary", "");
      list.chosen = false;
      closePopup();
      break;
    case "toast":
      toast(message.text, message.level, message.button);
      break;
  }
};

// ---- The two layers: subtitles below Nuvio's controls, everything else above them ----

const makeLayer = name => {
  const host = el("div", { id: `study-${name}` });
  host.style.cssText = "position:fixed;inset:0;pointer-events:none;margin:0;";
  const root = host.attachShadow({ mode: "open" });
  const style = el("style");
  const layer = el("div", { className: `layer ${name}${platform === "linux" ? " still" : ""}` });
  root.append(style, layer);
  return { host, root, style, layer };
};
const below = makeLayer("subtitles");
const above = makeLayer("windows");
// Over Nuvio's shading, so it does not dim the text, and under its buttons and panels.
const shading = nuvio.querySelector(".bottom-gradient");
if (shading) shading.after(below.host);
else nuvio.before(below.host);
document.body.append(above.host);
above.host.style.zIndex = "60";

/** Rules for Nuvio's own elements. */
const outside = el("style");
document.head.append(outside);

// On Linux the page is only drawn again when it says that something changed.
const dirty = window.webkit?.messageHandlers?.overlayDirty;
if (dirty) {
  let queued = false;
  const mark = () => {
    if (queued) return;
    queued = true;
    window.setTimeout(() => { queued = false; dirty.postMessage(0); }, 0);
  };
  for (const { root } of [below, above]) {
    new MutationObserver(mark).observe(root, { subtree: true, childList: true, attributes: true, characterData: true });
    for (const type of ["scroll", "load", "input", "focusin", "focusout", "pointerover", "pointerout", "pointerdown", "pointerup", "transitionrun", "transitionend", "animationstart", "animationiteration", "animationend", "selectstart"]) root.addEventListener(type, mark, true);
  }
  document.addEventListener("selectionchange", mark);
}

// ---- State ----

let config = null;
let keys = new Map();
let paused = false;
let visible = true;
let hidden = [false, false];
// `words` says in which of the two subtitles words are looked up, and `learned` is the one in the language that is learned.
let tracks = { tracks: [], addons: [], primary: null, secondary: null, auto: true, words: [true, false], learned: "primary", wanted: [] };
let position = 0;
let pausedByUs = false;
const pointer = { x: -1, y: -1, inside: false, shift: false, ctrl: false, alt: false, super: false };

const width = () => window.innerWidth - dock.width;
const originX = () => (dock.side === "left" ? dock.width : 0);
const height = () => window.innerHeight;
const controlsShown = () => !nuvio.classList.contains("chrome-hidden") && !nuvio.classList.contains("info-open") && !document.documentElement.classList.contains("study-bare");

const FONTS = {
  ja: '"Noto Sans CJK JP","Noto Sans JP","Source Han Sans JP","Hiragino Sans","Hiragino Kaku Gothic ProN","Yu Gothic UI","Yu Gothic","Meiryo",sans-serif',
  zh: '"Noto Sans CJK SC","Noto Sans SC","Source Han Sans SC","PingFang SC","Microsoft YaHei UI","Microsoft YaHei",sans-serif',
  other: '"Noto Sans","Inter","Segoe UI","Helvetica Neue",sans-serif',
};
const fontList = name => {
  const usual = FONTS[config?.search.language] || FONTS.other;
  return name ? `"${name.replace(/["\\]/g, "")}",${usual}` : usual;
};
/** The language that is learned, as the browser wants to know it. */
const learned = () => ({ ja: "ja", zh: "zh-Hans" })[config?.search.language] || config?.search.language || "";
const learnsJapanese = () => config?.search.language === "ja";
/** Characters look different in Japan, China and Taiwan, and only the language of the text tells which ones are meant. */
const languageOf = track => {
  const code = (track?.language || "").toLowerCase();
  if (!/^(zh|chi|zho|cmn|yue)/.test(code)) return code;
  return /tw|hk|hant|traditional|繁/i.test(`${code} ${track.title || ""}`) ? "zh-Hant" : "zh-Hans";
};

const applyConfig = next => {
  const before = contentOf(config);
  const another = Boolean(config) && config.search.language !== next.search.language;
  config = next;
  hidden = next.hidden || hidden;
  keys = readKeys(config.keys);
  const p = config.popup;
  for (const { layer } of [below, above]) layer.dataset.theme = p.theme;
  const sizes = Object.entries({
    accent: p.accent, font: fontList(p.font), "expression-font": fontList(p["expression-font"] || p.font), "kanji-font": fontList(p["kanji-font"]),
    "expression-size": `${p["expression-size"]}px`, "reading-size": `${p["reading-size"]}px`, "conjugation-size": `${p["conjugation-size"]}px`,
    "tag-size": `${p["tag-size"]}px`, "glossary-size": `${p["glossary-size"]}px`, "kanji-size": `${p["kanji-size"]}px`,
    "list-size": `${config["subtitle-list"]["text-size"]}px`,
  });
  for (const { layer } of [below, above]) for (const [name, value] of sizes) layer.style.setProperty(`--${name}`, value);
  // Styles that stay the same are left alone: a slider sends many of these.
  const dress = (style, text) => { if (style.textContent !== text) style.textContent = text; };
  dress(below.style, css);
  dress(above.style, `${css}\n${config.styles}\n${config["custom-css"]}`);
  dress(outside, `
    ${config.player["hide-pause-screen"] ? ".pause-metadata-overlay{display:none!important}" : ""}
    .study-snip #study-subtitles{opacity:0!important}
    :is(.study-bare,.study-snip) .player :is(.top-gradient,.bottom-gradient,.metadata,.header-actions,.center-controls,.progress){opacity:0!important;pointer-events:none!important}
    .study-quiet .player :is(.bottom-gradient,.metadata,.center-controls,.progress){opacity:0!important;pointer-events:none!important}
    .study-docked .player{width:calc(100% - var(--study-dock))!important;margin-left:var(--study-left)!important}
    .pip-mode~#study-windows{display:none}`);
  for (const slot of ["primary", "secondary"]) {
    const s = config.subtitle[slot];
    const { node } = subs[slot];
    node.style.setProperty("--font", fontList(s.font));
    node.style.setProperty("--color", s.color);
    node.style.setProperty("--background", s.background);
    node.style.setProperty("--outline-color", s["outline-color"]);
    node.style.setProperty("--outline", `${s.outline * 2}em`);
    node.style.setProperty("--spacing", s["line-spacing"]);
    node.style.fontWeight = s.bold ? 700 : 400;
    draw(subs[slot]);
  }
  placeButtons();
  sizeDock();
  layout();
  if (!popup.open) return;
  if (another) {
    closePopup();
    return void showSample();
  }
  if (before !== contentOf(config)) return redrawPopup();
  closeInner();
  placePopup();
};
/** The settings that decide what is in the popup. The others only decide how it looks. */
const contentOf = config => config && JSON.stringify(Object.entries(config.popup).filter(([name]) => name.startsWith("show-") || name === "glossary-style"));

// ---- Subtitles ----

const makeSubtitle = slot => {
  const back = el("div", { className: "text back" });
  const front = el("div", { className: "text front" });
  const node = el("div", { className: "subtitle", data: { slot } }, back, front);
  below.layer.append(node);
  return { slot, node, back, front, text: "", ruby: null, chars: [], hits: [] };
};
const subs = { primary: makeSubtitle("primary"), secondary: makeSubtitle("secondary") };

const setLine = (slot, text) => {
  const s = subs[slot];
  if (s.text === text) return;
  s.text = text;
  s.ruby = null;
  s.hits = [];
  if (popup.origin?.slot === slot) {
    // While the video goes on, the next line comes before anybody has read the popup of this one.
    if (popup.fleeting && config.search["keep-playing"]) popup.origin.slot = null;
    else closePopup();
  }
  rest.key = null;
  draw(s);
  layout();
  if (list.open && text) seen(slot, text);
};
const setRuby = (slot, text, parts) => {
  const s = subs[slot];
  if (s.text !== text) return;
  s.ruby = parts;
  draw(s);
  layout();
};

/** What stands there for a moment while the settings of a subtitle are changed and it has no line. */
const SAMPLES = {
  ja: { text: "字幕はこう見えます。", ruby: [["字幕", "じまく"], ["はこう", ""], ["見", "み"], ["えます。", ""]], word: "食べさせられなかった" },
  zh: { text: "字幕看起来是这样的。", ruby: [["字幕", "zìmù"], ["看起来", "kànqǐlái"], ["是", "shì"], ["这样", "zhèyàng"], ["的。", ""]], word: "学习" },
  en: { text: "Subtitles look like this.", word: "walked" },
  fr: { text: "Voici à quoi ressemblent les sous-titres.", word: "mangeons" },
  de: { text: "So sehen die Untertitel aus.", word: "gemacht" },
  es: { text: "Así se ven los subtítulos.", word: "comiendo" },
};
const sample = () => SAMPLES[config?.search.language] || SAMPLES.en;
const shownIn = s => (s.text || !s.sample ? s : s.slot === "primary" ? sample() : { text: "This is how it looks." });

/** One element per character, so the one under the pointer is known. */
const draw = s => {
  const chars = [];
  const lines = [];
  let line = el("div", { className: "row" });
  const put = (text, into) => {
    for (const c of text) {
      if (c === "\n") {
        chars.push(null);
        lines.push(line);
        line = el("div", { className: "row" });
        into = line;
        continue;
      }
      const span = el("span", { textContent: c });
      chars.push(span);
      into.append(span);
    }
  };
  const wanted = config?.subtitle[s.slot].furigana;
  const now = shownIn(s);
  for (const [text, reading] of (wanted && now.ruby) || [[now.text, ""]]) {
    if (!reading || text.includes("\n")) { put(text, line); continue; }
    const ruby = el("ruby");
    put(text, ruby);
    ruby.append(el("rt", { textContent: reading }));
    line.append(ruby);
  }
  lines.push(line);
  s.chars = chars;
  s.front.replaceChildren(...lines);
  // The outline is a copy behind the text: drawn together, each letter would cut into the one before.
  s.back.replaceChildren(...lines.map(l => l.cloneNode(true)));
  nameLanguage(s);
  mark(s, s.hits);
};
const nameLanguage = s => {
  const track = tracks.tracks.find(t => t.id === tracks[s.slot]);
  s.node.lang = languageOf(track) || (s.slot === tracks.learned ? learned() : "");
};

const mark = (s, indexes) => {
  s.hits = indexes;
  s.chars.forEach((c, i) => c?.classList.toggle("hit", indexes.includes(i)));
};

const sideOf = slot => config.subtitle[slot].position;
const isOver = s => pointer.inside && s.node.classList.contains("shown") && within(s.node.getBoundingClientRect(), pointer.x, pointer.y);
const holds = s => isOver(s) || (popup.open && popup.origin?.slot === s.slot);

const shouldShow = s => {
  const c = config.subtitle;
  if (!c.enabled || !visible || !shownIn(s).text || hidden[s.slot === "primary" ? 0 : 1]) return false;
  if (s.slot === "secondary" && !c.secondary.enabled) return false;
  if (holds(s) || performance.now() < revealed) return true;
  const y = pointer.y / height();
  const near = pointer.inside && (sideOf(s.slot) === "top" ? y < 0.25 : y > 0.75);
  switch (c[s.slot].visibility) {
    case "hover": return near;
    case "paused": return paused;
    case "paused-or-hover": return paused || near;
    case "hidden": return false;
    default: return true;
  }
};

let revealed = 0;
/** After a change on a page of the settings, what the page is about shows for a moment, also if it waits for the pointer or has nothing to show. */
const reveal = () => {
  const topic = panel.open && panel.about?.pages.find(p => p.id === panel.page)?.icon;
  if (topic === "popup") return showSample();
  if (!["subtitles", "subtitles-second"].includes(topic)) return;
  const sample = on => {
    for (const s of Object.values(subs)) {
      const wanted = on && !s.text && (s.slot === "secondary") === (topic === "subtitles-second");
      if (Boolean(s.sample) === wanted) continue;
      s.sample = wanted;
      draw(s);
    }
    layout();
  };
  revealed = performance.now() + 2500;
  sample(true);
  window.clearTimeout(reveal.timer);
  reveal.timer = window.setTimeout(() => (panel.drag ? reveal() : sample(false)), 2550);
};

/** How far from the bottom the controls reach, where the subtitle would be. */
const controlsTop = rect => {
  if (!controlsShown()) return height();
  let top = height();
  const seek = document.getElementById("seek")?.getBoundingClientRect();
  if (seek?.height) top = Math.min(top, seek.top);
  const range = document.createRange();
  for (const node of document.querySelectorAll(".metadata > *, #skipPrompt.visible, #nextEpisodeCard.visible")) {
    range.selectNodeContents(node);
    const r = range.getBoundingClientRect();
    if (r.width && r.height && r.right > rect.left - 12 && r.left < rect.right + 12) top = Math.min(top, r.top);
  }
  return top;
};
/** How far down Nuvio's buttons at the top reach, where the subtitle would be. */
const buttonsBottom = rect => {
  if (!controlsShown()) return 0;
  const near = [...nuvio.querySelectorAll(".header-button")].map(b => b.getBoundingClientRect()).filter(b => b.height && b.right > rect.left - 12 && b.left < rect.right + 12);
  return Math.max(0, ...near.map(b => b.bottom));
};

const layout = () => {
  if (!config) return;
  const shown = Object.values(subs).filter(s => {
    const show = shouldShow(s);
    s.node.classList.toggle("shown", show);
    s.node.classList.toggle("blurred", config.subtitle[s.slot].blur && !holds(s));
    return show;
  });
  below.layer.style.left = `${originX()}px`;
  below.layer.style.width = `${width()}px`;
  for (const side of ["bottom", "top"]) {
    // On the same side, the one with the smaller offset is nearer to the edge.
    const here = shown.filter(s => sideOf(s.slot) === side).sort((a, b) => config.subtitle[a.slot].offset - config.subtitle[b.slot].offset || (a.slot === "primary" ? -1 : 1));
    // A subtitle does not move away from the pointer.
    const still = here.some(s => holds(s) && s.placed === side);
    let edge = 0;
    for (const s of here) {
      const c = config.subtitle[s.slot];
      s.node.style.fontSize = `${c.size * height()}px`;
      if (!still) {
        const distance = Math.max(c.offset * height(), edge);
        s.node.style[side === "top" ? "bottom" : "top"] = "auto";
        s.node.style[side] = `${distance}px`;
        const place = s.node.getBoundingClientRect();
        const limit = side === "bottom" ? height() - controlsTop(place) + 14 : buttonsBottom(place) + 8;
        if (limit > distance && controlsShown()) s.node.style[side] = `${limit}px`;
        s.placed = side;
      }
      const r = s.node.getBoundingClientRect();
      edge = (side === "bottom" ? height() - r.top : r.bottom) + 6;
    }
  }
  for (const s of Object.values(subs)) if (!shown.includes(s)) s.placed = null;
  // Where a line stays under the pointer, Nuvio's controls keep out of its way instead.
  const covered = shown.some(s => {
    const r = s.node.getBoundingClientRect();
    return s.placed === "bottom" && holds(s) && r.bottom > controlsTop(r);
  });
  document.documentElement.classList.toggle("study-quiet", covered);
  keepDrawing();
};
new MutationObserver(() => { if (config) sizeDock(); layout(); placeButtons(); }).observe(nuvio, { attributes: true, attributeFilter: ["class"] });
window.addEventListener("resize", () => { closePopup(); if (config) sizeDock(); layout(); });

// Nuvio on Linux stops drawing the page during playback when its controls are hidden.
// A keyboard message keeps it drawn for almost two seconds and changes nothing else.
let lastKept = 0;
const showsSomething = () => Object.values(subs).some(s => s.node.classList.contains("shown")) || dock.open || popup.open || toasts.childElementCount > 0 || menu.open;
const keepDrawing = () => {
  if (platform !== "linux" || !showsSomething()) return;
  const now = performance.now();
  if (now - lastKept < 700) return;
  lastKept = now;
  tellNuvio("keyboardStudy");
};
window.setInterval(keepDrawing, 1200);

// ---- Looking words up ----

/** The character of a subtitle under the pointer. */
const characterAt = (s, x, y) => {
  if (!s.text || !s.node.classList.contains("shown") || !within(s.node.getBoundingClientRect(), x, y)) return -1;
  return s.chars.findIndex(c => c && within(c.getBoundingClientRect(), x, y));
};

/** The text of the popup from the pointer on. */
const textAt = (x, y) => {
  const element = above.root.elementFromPoint(x, y);
  if (!element || !element.closest(".view") || element.closest("button, input, .chip, rt")) return null;
  const range = document.createRange();
  for (const node of element.childNodes) {
    if (node.nodeType !== Node.TEXT_NODE) continue;
    range.selectNodeContents(node);
    if (![...range.getClientRects()].some(r => within(r, x, y))) continue;
    for (let i = 0; i < node.length; i++) {
      range.setStart(node, i);
      range.setEnd(node, i + 1);
      if (within(range.getBoundingClientRect(), x, y)) return { node, at: i };
    }
  }
  return null;
};
const LETTER = /[\p{L}\p{N}\p{M}]/u;
/** In a language with spaces, all characters of a word mean the word. */
const startOf = (chars, at) => {
  while (config.spaced && at > 0 && LETTER.test(chars[at] || "") && LETTER.test(chars[at - 1] || "")) at--;
  return at;
};
/** The text from there on, and the pieces that it stands in. */
const textFrom = ({ node, at }) => {
  const block = node.parentElement.closest("li, td, th, .gloss, .expression, .reading, .kanji-info") || node.parentElement;
  const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT);
  walker.currentNode = node;
  const from = startOf(node.data, at);
  const pieces = [[node, from + node.data.slice(from).search(/\S|$/)]];
  let text = node.data.slice(from);
  while (text.length < (config.spaced ? 80 : config.search["max-length"]) && walker.nextNode()) {
    if (walker.currentNode.parentElement.closest("rt, rp")) continue;
    pieces.push([walker.currentNode, 0]);
    text += walker.currentNode.data;
  }
  return { text: text.trim(), pieces };
};
/** The first characters of such a text, as they are on the screen. */
const rangesOf = (pieces, length) => {
  const out = [];
  for (const [node, from] of pieces) {
    if (length <= 0) break;
    const range = document.createRange();
    const to = Math.min(node.length, from + length);
    range.setStart(node, from);
    range.setEnd(node, to);
    out.push(range);
    length -= to - from;
  }
  return out;
};

const modifierHeld = () => pointer[config.search.modifier] === true;

/** What is under the pointer, if it can be looked up. */
const spotAt = (x, y, inWindows, covered) => {
  if (!config) return null;
  if (inWindows) {
    if (popup.source) {
      const index = popup.source.chars.findIndex(c => c && within(c.getBoundingClientRect(), x, y));
      if (index >= 0) return { key: `source:${index}`, source: true, index };
    }
    const found = textAt(x, y);
    if (!found) return null;
    const { text, pieces } = textFrom(found);
    const from = popupOf(found.node.parentElement);
    return { key: `popup:${levels().indexOf(from)}:${from.views.length}:${text}`, query: text, from, pieces };
  }
  if (covered) return null;
  for (const s of Object.values(subs)) {
    if (!tracks.words[s.slot === "primary" ? 0 : 1]) continue;
    const index = characterAt(s, x, y);
    if (index < 0) continue;
    const chars = [...s.text];
    if (config.spaced && !LETTER.test(chars[index] || "") && !/['’-]/.test(chars[index] || "")) return null;
    return { key: `${s.slot}:${startOf(chars, index)}:${s.text}`, slot: s.slot, index };
  }
  return null;
};

const allowed = spot => {
  const c = config.search;
  if (spot.query !== undefined) return c.nested === "hover" || (c.nested === "modifier" && modifierHeld());
  if (spot.source) return c.method === "hover" || modifierHeld();
  if (!paused && !c["while-playing"] && !c["keep-playing"]) return false;
  return c.method === "hover" || modifierHeld();
};

/** Other lines can be between a word and its popup. The pointer only crosses them on its way. */
const crosses = spot => {
  const { open, origin } = popup;
  const place = open && origin?.line && spot.slot && subs[spot.slot].chars[spot.index]?.getBoundingClientRect();
  return place && (origin.over ? place.bottom <= origin.line.top + 2 : place.top >= origin.line.bottom - 2);
};
/** How long the pointer has to rest. Whoever holds the key has said already that this word is meant. */
const patience = spot => (crosses(spot) || (spot.from && spot.from !== newest() && !modifierHeld()) ? Math.max(200, config.search.delay) : modifierHeld() ? 0 : config.search.delay);

const EARLY = 12;
const rest = { key: null, timer: 0, early: 0, spot: null };
/** Opens the popup once the pointer has rested on the same character. */
const consider = (spot, now = false) => {
  const key = spot && allowed(spot) ? spot.key : null;
  rest.spot = spot;
  if (key === rest.key) return;
  rest.key = key;
  window.clearTimeout(rest.timer);
  window.clearTimeout(rest.early);
  if (!key) return;
  const wait = now ? 0 : patience(spot);
  let found;
  // Asked before that, so that the answer is there by then.
  if (wait > EARLY) rest.early = window.setTimeout(() => { found = find(spot); }, EARLY);
  rest.timer = window.setTimeout(() => lookUp(spot, found), wait);
};

/** What the dictionaries say about a place: { text, data } or { text, error }. */
const find = spot => {
  const request = spot.query !== undefined ? { query: spot.query }
    : spot.source ? { text: popup.source.text, index: spot.index }
    : { text: subs[spot.slot].text, index: spot.index, slot: spot.slot };
  return ask("search", request).then(data => ({ text: request.text, data }), error => ({ text: request.text, error }));
};

let latest = 0;
const lookUp = async (spot, found = find(spot)) => {
  const ticket = ++latest;
  const { text, data, error } = await found;
  if (ticket !== latest || (spot.slot && text !== subs[spot.slot].text)) return;
  if (error) return toast(error.message, "error");
  if (!data.terms.length && !data.kanji) {
    if (!config.dictionaries && !spot.query) openHelp(spot);
    return;
  }
  if (spot.query !== undefined) {
    if (!levels().includes(spot.from)) return;
    // Its own name leads nowhere else.
    const own = spot.from.views.at(-1)?.data?.terms[0]?.expression;
    if (own && !spot.kanji && data.terms[0]?.expression === own) return;
    // As in Yomitan, a word inside of a popup opens another one, and a kanji of the word takes its place.
    return spot.kanji ? pushView(data, true, spot.from) : openInner(data, spot);
  }
  if (spot.source) {
    popup.source.mark(data.terms[0]?.start ?? spot.index, data.terms[0]?.length || 1);
    return replaceView(data);
  }
  if (!paused && !config.search["keep-playing"]) {
    pausedByUs = true;
    tell("pause", { value: true });
  }
  openPopup(data, spot);
  // Without a key it lives as long as the pointer stays, and that may have left in the meantime.
  popup.fleeting = !spot.click && config.search.method === "hover" && !modifierHeld();
  letGo();
};

/** The characters from `index` on that a word covers. Line breaks inside it do not count. */
const covered = (chars, index, length) => {
  const out = [];
  for (let i = index; i < chars.length && length > 0; i++) if (chars[i]) { out.push(i); length--; }
  return out;
};

// ---- Popup ----

const makePopup = () => {
  const own = { origin: null, views: [], bar: el("div", { className: "bar" }), body: el("div", { className: "body" }) };
  own.node = el("section", { className: "popup" }, own.bar, own.body);
  own.node.popup = own;
  return own;
};
/** The one of a subtitle, and in `inner` those of words inside of it: each belongs to a word in the one before. */
const popup = Object.assign(makePopup(), { open: false, source: null, inner: [] });
above.layer.append(popup.node);
const levels = () => [popup, ...popup.inner];
const newest = () => popup.inner.at(-1) || popup;
const popupOf = node => node.closest(".popup").popup;
const viewOf = node => popupOf(node).views.at(-1);

/** Marks the words whose popups are open. The text in a popup belongs to dictionaries, so nothing is put into it. */
const markInner = () => {
  if (!window.Highlight || !CSS.highlights) return;
  CSS.highlights.set("study-word", new Highlight(...popup.inner.flatMap(one => one.origin.ranges)));
};
const openInner = (data, { from, pieces, place }) => {
  closeInner(from);
  const ranges = pieces ? rangesOf(pieces, data.terms[0]?.length || 1) : [];
  const own = makePopup();
  own.origin = { ranges, anchor: place || ranges[0].getClientRects()[0] || ranges[0].getBoundingClientRect() };
  popup.inner.push(own);
  from.node.after(own.node);
  own.node.classList.add("open");
  markInner();
  replaceView(data, own);
};
/** Closes those that were opened from this one. */
const closeInner = (own = popup) => {
  const gone = popup.inner.splice(levels().indexOf(own));
  if (!gone.length) return;
  for (const { node } of gone) node.remove();
  markInner();
};

const openPopup = (data, spot) => {
  const s = subs[spot.slot];
  start();
  mark(s, covered(s.chars, data.terms[0]?.start ?? spot.index, data.terms[0]?.length || 1));
  popup.origin = { slot: spot.slot, x: pointer.x, anchor: s.node.getBoundingClientRect(), line: s.chars[spot.index]?.getBoundingClientRect() };
  replaceView(data);
};

/** The pointer is on its way from a word to its popup, or back. */
const onTheWay = () => {
  const word = popup.origin?.line;
  if (!word) return false;
  const there = popup.node.getBoundingClientRect();
  const [from, to] = there.bottom <= word.top + 2 ? [word.top, there.bottom] : [word.bottom, there.top];
  const part = from === to ? 0 : (pointer.y - from) / (to - from);
  if (part < -0.1 || part > 1.1) return false;
  const between = (a, b) => a + (b - a) * Math.min(1, Math.max(0, part));
  return pointer.x >= between(word.left, there.left) - 24 && pointer.x <= between(word.right, there.right) + 24;
};
/** What keeps a popup open that nobody has asked for with a key. */
const isHeld = () => pointer.inside && (levels().some(({ node }) => within(node.getBoundingClientRect(), pointer.x, pointer.y, 4)) || Object.values(subs).some(isOver));
let leaving = 0;
/** The popup of a word goes as soon as the pointer has left it, and the video goes on. When somebody has paused the video themselves, it stays. */
const letGo = () => {
  const goes = () => popup.open && popup.fleeting && (pausedByUs || !paused) && !popup.input && !popup.source && !menu.open && !panel.open && !snip.open && !isHeld();
  if (!goes()) {
    window.clearTimeout(leaving);
    leaving = 0;
  } else if (!leaving) {
    leaving = window.setTimeout(() => {
      leaving = 0;
      if (goes()) closePopup();
    }, pointer.inside && onTheWay() ? 450 : 90);
  }
};

const start = () => {
  closeMenu();
  closeInner();
  for (const s of Object.values(subs)) mark(s, []);
  popup.origin = null;
  popup.source = null;
  popup.open = true;
  popup.sample = false;
  popup.fleeting = false;
  popup.input = null;
  popup.views = [];
  popup.node.classList.add("open");
};
/** Next to its settings one word stands open, so that every change shows. */
const showSample = async () => {
  const wanted = () => panel.open && !popup.open && dock.width > 0 && config.dictionaries > 0 && panel.about?.pages.find(p => p.id === panel.page)?.icon === "popup";
  if (!wanted()) return;
  const data = await ask("search", { text: sample().word, index: 0 }).catch(() => null);
  if (!data?.terms.length || !wanted()) return;
  start();
  popup.sample = true;
  replaceView(data);
};

const closePopup = () => {
  window.clearTimeout(rest.timer);
  if (!popup.open) return;
  latest++;
  rest.key = null;
  closeInner();
  popup.open = false;
  popup.origin = null;
  popup.source = null;
  popup.input = null;
  popup.views = [];
  popup.node.classList.remove("open");
  popup.body.replaceChildren();
  for (const s of Object.values(subs)) mark(s, []);
  if (!panel.node.contains(above.root.activeElement)) nuvio.focus({ preventScroll: true });
  if (pausedByUs && paused && !waitsAtLine()) resume();
  layout();
};
/** With this setting the video waits for as long as the pointer is on a subtitle. */
const waitsAtLine = () => config.search["pause-on-hover"] && !config.search["keep-playing"] && Object.values(subs).some(isOver);
const resume = () => {
  pausedByUs = false;
  tell("pause", { value: false });
};

const replaceView = (data, own = popup) => {
  closeInner(own);
  own.views = [Object.assign(makeView(data), { popup: own })];
  showView(own);
};
const pushView = (data, kanjiFirst, own = popup) => {
  closeInner(own);
  const now = own.views.at(-1);
  if (now) now.scroll = own.body.scrollTop;
  own.views.push(Object.assign(makeView(data, kanjiFirst), { popup: own }));
  if (own.views.length > 50) own.views.shift();
  showView(own);
};
/** The same words, the way the settings want them now. */
const redrawPopup = () => {
  closeInner();
  popup.views = popup.views.map((view, i) => {
    if (!view.entries) return view;
    const { can, kana, current } = view;
    const again = makeView(view.data, view.kanjiFirst, true);
    Object.assign(again, { popup, can, kana, scroll: i === popup.views.length - 1 ? popup.body.scrollTop : view.scroll });
    select(again, current, false);
    again.entries.forEach((_, n) => drawButtons(again, n));
    return again;
  });
  showView();
};
/** Back to what a popup has shown before. When that was nothing, it closes. */
const goBack = (own = newest()) => {
  rest.key = null;
  if (own.views.length > 1) {
    closeInner(own);
    own.views.pop();
    showView(own);
  } else if (own === popup) {
    closePopup();
  } else {
    closeInner(levels()[levels().indexOf(own) - 1]);
  }
};

const showView = (own = popup) => {
  const view = own.views.at(-1);
  own.body.replaceChildren(...(view ? [view.node] : []));
  drawBar(own);
  placePopup(own);
  if (view?.scroll) drawParts(view);
  else if (view) drawScreen(view);
  own.body.scrollTop = view?.scroll || 0;
  layout();
};

/** Draws the parts of a view that are still missing, as long as `more` says yes. */
const drawParts = (view, more = () => true) => {
  while (view.later?.length && more()) view.later.shift()();
};
/** With many dictionaries most of a view is below the edge. What can be seen comes first, and the rest in small steps. */
const drawScreen = view => {
  let since = 0;
  const { popup: own = popup } = view;
  drawParts(view, () => since++ % 4 || own.body.scrollHeight <= config.popup.height * 1.2);
  const step = () => {
    if (own.views.at(-1) !== view || !own.node.isConnected) return;
    const end = performance.now() + 6;
    drawParts(view, () => performance.now() < end);
    if (view.later.length) window.setTimeout(step, 12);
  };
  if (view.later?.length) window.setTimeout(step, 40);
};

const drawBar = (own = popup) => {
  const deep = own.views.length > 1;
  const { input, source } = own;
  const parts = [];
  if (deep) parts.push(tool("back", "back", "Back"));
  if (input) parts.push(input);
  else if (source) parts.push(source.node);
  else if (deep) parts.push(el("span", { className: "crumb", lang: learned(), textContent: own.views.map(v => v.name).join(" › ") }));
  own.bar.classList.toggle("open", parts.length > 0);
  if (parts.length) {
    parts.push(tool("close", "close", "Close"));
    own.bar.replaceChildren(...parts);
  }
};

const placePopup = (own = popup) => {
  const { style } = own.node;
  const gap = 8;
  const w = Math.min(config.popup.width, width() - gap * 2);
  style.width = `${w}px`;
  if (!own.origin) {
    // Typed words and text from the picture: in the middle, near the top.
    const top = Math.round(height() * 0.08);
    Object.assign(style, { left: `${originX() + (width() - w) / 2}px`, top: `${top}px`, bottom: "auto", maxHeight: `${height() - top - gap}px` });
    own.body.style.maxHeight = `${Math.min(config.popup.height, height() - top - 60)}px`;
    return;
  }
  const { x, anchor } = own.origin;
  const room = { over: anchor.top - gap * 2, under: height() - anchor.bottom - gap * 2 };
  // One inside of another goes the same way, so that the subtitle stays free.
  const under = popup.origin?.over === false && room.under >= config.popup.height;
  const over = own.origin.over = !under && (room.over >= config.popup.height || room.over >= room.under);
  const h = Math.min(config.popup.height, over ? room.over : room.under);
  Object.assign(style, {
    left: `${clamp(own === popup ? x - w / 2 : anchor.left - 15, originX() + gap, originX() + width() - w - gap)}px`,
    top: over ? "auto" : `${anchor.bottom + gap}px`,
    bottom: over ? `${height() - anchor.top + gap}px` : "auto",
    maxHeight: `${h}px`,
  });
  own.body.style.maxHeight = "";
};

const openHelp = spot => {
  const node = el("div", { className: "view help" },
    el("p", { textContent: "There are no dictionaries yet." }),
    el("p", { textContent: "Get a free one now, or put your own Yomitan .zip files in the dictionaries folder." }),
    el("p", { textContent: config.free.about }),
    el("div", { className: "buttons" },
      el("button", { type: "button", className: "button", textContent: `Get ${config.free.title}`, data: { do: "starter" } }),
      el("button", { type: "button", className: "button", textContent: "Open the folder", data: { do: "folder" } })));
  start();
  popup.origin = { slot: spot.slot, x: pointer.x, anchor: subs[spot.slot].node.getBoundingClientRect() };
  popup.views = [{ node, name: "", data: { terms: [] } }];
  showView();
};

// ---- What the popup shows ----

const chip = (kind, title, ...content) => el("span", { className: `chip ${kind}`, title: title || null }, ...content);
const isKanji = c => /[\u3400-\u9fff\uf900-\ufaff\u{20000}-\u{3ffff}々]/u.test(c);
const linked = text => [...text].map(c => (isKanji(c) ? el("a", { textContent: c, data: { query: c, kanji: 1 } }) : c));

const makeView = (data, kanjiFirst, again) => {
  const view = {
    data, kanjiFirst, scroll: 0, current: 0, can: null, kana: new Set(),
    name: data.terms[0]?.expression || data.kanji?.character || "",
    entries: [],
    // Functions that draw one part after the other, from top to bottom.
    later: [],
  };
  const { terms, kanji } = data;
  if (kanji && kanjiFirst) view.entries.push(makeKanji(view, kanji));
  view.entries.unshift(...terms.map((term, i) => makeEntry(view, term, i)));
  if (kanji && !kanjiFirst) view.entries.push(makeKanji(view, kanji));
  view.notice = el("p", { className: "notice" });
  const kanjiAt = kanji ? view.entries.length - 1 : -1;
  view.node = el("div", { className: "view" }, view.notice, kanjiFirst && kanji ? [view.entries[kanjiAt], view.entries.slice(0, -1)] : view.entries);
  select(view, kanjiFirst && kanji ? kanjiAt : 0, false);
  if (again || popup.sample) return view;
  tell("shown", { lookup: data.lookup }); // so that it can become a card for as long as it is open
  if (config.anki.enabled) checkCards(view);
  if (config.popup["auto-play-audio"] && terms.length) play(view, 0, true);
  return view;
};

const makeEntry = (view, term, i) => drawnLater(view, el("article", { className: "entry", data: { entry: i } }), i,
  () => makeHead(term), ...term.definitions.map((d, n) => () => makeDefinition(term, d, n)));

/** An entry that is filled when its turn comes. The first part has the buttons. */
const drawnLater = (view, entry, i, ...parts) => {
  const add = make => entry.append(...[make()].flat(2).filter(Boolean));
  view.later.push(...parts.map((make, n) => (n ? () => add(make) : () => { add(make); drawButtons(view, i); })));
  return entry;
};

/** The word with its buttons and labels. */
const makeHead = term => {
  const p = config.popup;
  const same = !term.reading || term.reading === term.expression;
  const [tags, often, said] = [[], [], []];
  if (p["show-tags"]) for (const t of term.tags) tags.push(chip("tag", t.notes, t.name));
  if (p["show-frequencies"]) {
    const by = new Map();
    for (const f of term.frequencies) by.set(f.title, [...(by.get(f.title) || []), f.text]);
    for (const [title, values] of by) often.push(chip("frequency", null, `${title} `, el("b", { textContent: values.join(", ") })));
  }
  if (p["show-pitch"]) {
    for (const pitch of term.pitches) {
      said.push(chip("pitch", null, pitch.title, pitch.accents.map(a => [" ", accent(pitch.mora, a)])));
    }
  }
  return [
    el("header", {},
      el("div", { className: "word", lang: learned() },
        !same && el("div", { className: "reading", textContent: term.reading }),
        el("div", { className: "expression" }, linked(term.expression))),
      el("div", { className: "tools" },
        !same && learnsJapanese() && el("button", { type: "button", className: "tool kana", title: "Make the card with the word in kana", textContent: "あ", hidden: true, data: { do: "kana" } }),
        tool("add", "add", "Add to Anki. Right click to choose the audio", { hidden: true }),
        tool("audio", "audio", "Play. Right click for all recordings"))),
    p["show-conjugation"] && term.conjugation.length > 0 && el("div", { className: "conjugation", textContent: term.conjugation.map(c => `‹ ${c}`).join(" ") }),
    // Each kind has a line of its own.
    ...[tags, often, said].filter(kind => kind.length).map(kind => el("div", { className: "chips" }, kind)),
  ];
};

/** Kana with a line over the high part, and the number of the one after which the voice falls. */
const accent = (mora, { position, nasal, devoice }) => el("span", { className: "accent", lang: learned() },
  mora.map((m, i) => {
    const high = position === 0 ? i > 0 : position === 1 ? i === 0 : i > 0 && i < position;
    const classes = [high && "high", position > 0 && i === position - 1 && "drop", nasal.includes(i + 1) && "nasal", devoice.includes(i + 1) && "devoice"];
    return el("span", { className: classes.filter(Boolean).join(" "), textContent: m });
  }),
  el("i", { textContent: ` ${position}` }));

const makeDefinition = (term, d, n) => {
  const p = config.popup;
  const previous = term.definitions[n - 1];
  const style = p["glossary-style"];
  const html = style === "pipes" ? d.html.join(" | ") : style === "lines" || d.html.length < 2 ? d.html.map(h => `<div>${h}</div>`).join("") : `<ul>${d.html.map(h => `<li>${h}</li>`).join("")}</ul>`;
  return el("div", { className: `definition${d.collapsed ? " folded" : ""}`, data: { definition: n } },
    el("div", { className: "head" },
      p["show-checkboxes"] && el("input", { type: "checkbox", checked: d.on_card, title: "Put this definition on the card" }),
      term.definitions.length > 1 && el("span", { className: "number", textContent: `${n + 1}.` }),
      p["show-tags"] && d.tags.map(t => chip("tag", t.notes, t.name)),
      previous?.title !== d.title && chip("dictionary", null, d.title),
      tool("fold", "fold", "Show or hide this definition")),
    el("div", { className: "gloss yomitan-glossary" }, el("div", { data: { dictionary: d.title }, html })));
};

const makeKanji = (view, kanji) => drawnLater(view, el("article", { className: "entry kanji", data: { entry: "kanji" } }), view.data.terms.length, () => [
  el("header", {},
    el("div", { className: "character", lang: learned(), textContent: kanji.character }),
    el("div", { className: "tools" }, tool("add", "add", "Add to Anki", { hidden: true }))),
  kanji.frequencies.length > 0 && el("div", { className: "chips" }, kanji.frequencies.map(f => chip("frequency", null, `${f.title} `, el("b", { textContent: f.text })))),
  kanji.entries.map(e => el("div", { className: "kanji-info" },
    el("div", { className: "head" }, e.tags.map(t => chip("tag", t.notes, t.name)), chip("dictionary", null, e.title)),
    e.onyomi.length > 0 && el("div", { className: "readings", lang: learned() }, el("b", { textContent: "On " }), e.onyomi.join("、")),
    e.kunyomi.length > 0 && el("div", { className: "readings", lang: learned() }, el("b", { textContent: "Kun " }), e.kunyomi.join("、")),
    e.meanings.length > 0 && el("ol", { className: "meanings" }, e.meanings.map(m => el("li", { textContent: m }))),
    e.stats.length > 0 && el("div", { className: "stats" }, e.stats.filter(s => s.value).map(s => chip("tag", s.notes, `${s.notes || s.name} `, el("b", { textContent: s.value }))))))]);

const select = (view, index, scroll = true) => {
  if (!view.entries.length) return;
  view.current = clamp(index, 0, view.entries.length - 1);
  view.entries.forEach((e, i) => e.classList.toggle("current", i === view.current));
  if (!scroll) return;
  drawParts(view);
  view.entries[view.current].scrollIntoView({ block: "start" });
};

// ---- Cards and audio ----

const termOf = (view, index) => view.data.terms[index];
const checkCards = async view => {
  try {
    view.can = await ask("check", { lookup: view.data.lookup });
    view.notice.textContent = "";
  } catch (error) {
    view.can = null;
    view.notice.textContent = error.message;
  }
  view.entries.forEach((_, i) => drawButtons(view, i));
};
const canAdd = (view, i) => (termOf(view, i) ? view.can?.terms[i][view.kana.has(i) ? "kana" : "word"] : view.can?.kanji);

const drawButtons = (view, i) => {
  const entry = view.entries[i];
  const add = entry.querySelector("[data-do=add]");
  const kana = entry.querySelector("[data-do=kana]");
  if (!add) return; // It is drawn later, with this.
  const known = canAdd(view, i);
  add.hidden = typeof known !== "boolean";
  add.classList.toggle("known", known === false);
  add.innerHTML = icon(known === false ? "open" : "add");
  add.title = known === false ? "Already in Anki: show it" : "Add to Anki. Right click to choose the audio";
  if (kana) {
    kana.hidden = !view.can;
    kana.classList.toggle("on", view.kana.has(i));
  }
};

const selectedText = () => {
  const selection = above.root.getSelection ? above.root.getSelection() : document.getSelection();
  return selection?.toString().trim() || "";
};

const addCard = async (view, i, recording) => {
  if (!config.anki.enabled) return toast("Cards are off. Set enabled = true under [anki] in the settings file", "error");
  const known = canAdd(view, i);
  if (known === false) return tell("browse", { lookup: view.data.lookup, term: termOf(view, i) ? i : null });
  drawParts(view);
  const button = view.entries[i].querySelector("[data-do=add]");
  if (button.classList.contains("busy")) return;
  const term = termOf(view, i);
  const definitions = term && [...view.entries[i].querySelectorAll(".definition")]
    .filter((d, n) => d.querySelector("input")?.checked ?? term.definitions[n].on_card)
    .map(d => { const { dictionary, id } = term.definitions[Number(d.dataset.definition)]; return [dictionary, id]; });
  const selection = selectedText();
  button.hidden = false;
  button.innerHTML = icon("busy");
  button.classList.add("busy");
  try {
    const answer = await ask("add", { lookup: view.data.lookup, term: term ? i : null, kana: view.kana.has(i), definitions, selection: selection ? [selection] : [], recording });
    const name = term ? (view.kana.has(i) ? term.reading : term.expression) : view.data.kanji.character;
    const tagged = answer.tags?.length ? `Added ${name} · ${answer.tags.join(", ")}` : `Added ${name}`;
    toast(answer.problems.length ? `${tagged}, but ${answer.problems.join(". ")}` : tagged, answer.problems.length ? "warning" : "info");
    if (view.can && term) view.can.terms[i][view.kana.has(i) ? "kana" : "word"] = false;
    else if (view.can) view.can.kanji = false;
  } catch (error) {
    toast(error.message, "error");
  }
  button.classList.remove("busy");
  drawButtons(view, i);
};

const play = async (view, i, quiet) => {
  const term = termOf(view, i);
  if (!term) return;
  try {
    await ask("play", { term: term.expression, reading: term.reading });
  } catch (error) {
    if (!quiet) toast(error.message, "error");
  }
};

/** All recordings of a word: to play one, or to choose the one for the card. */
const recordings = async (view, i, x, y, forCard) => {
  const term = termOf(view, i);
  if (!term) return;
  openMenu(x, y, [{ heading: "Looking for recordings…" }]);
  let found = { recordings: [] };
  try {
    found = await ask("recordings", { term: term.expression, reading: term.reading });
  } catch (error) {
    toast(error.message, "error");
  }
  if (!menu.open) return;
  const { recordings: all, website: url } = found;
  openMenu(x, y, [
    { heading: !all.length ? "No recordings of this word" : forCard ? "Add with this recording" : "Recordings" },
    ...all.map(r => ({
      label: r.name,
      run: () => (forCard ? addCard(view, i, r) : tell("play", { recording: r })),
      stay: !forCard,
    })),
    ...(forCard && view.can?.naming && view.can.tags.length ? [{ line: true }, { heading: view.can.tags.join(", ") }, { label: "Change the name in the tag", run: () => openSetting("anki", view.can.naming) }] : []),
    ...(url ? [{ line: true }, { label: `Look on ${new URL(url).hostname.replace(/^www\./, "")}`, run: () => tell("link", { url }) }] : []),
  ]);
};

// ---- Searching for typed text, and text read from the picture ----

const openSearch = () => {
  start();
  popup.input = el("input", { type: "text", className: "field", placeholder: learnsJapanese() ? "Word, kana or romaji" : "Word", spellcheck: false, autocomplete: "off" });
  let timer = 0;
  let last = "";
  popup.input.addEventListener("input", () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(async () => {
      const query = popup.input?.value.trim();
      if (query === undefined || query === last) return;
      last = query;
      if (!query) { closeInner(); popup.views = []; popup.body.replaceChildren(); return; }
      try {
        const data = await ask("search", { query, typed: true });
        if (popup.input?.value.trim() !== query) return;
        replaceView(data);
        popup.input.focus();
        if (!data.terms.length && !data.kanji) popup.body.replaceChildren(el("p", { className: "nothing", textContent: "Nothing found" }));
      } catch (error) {
        toast(error.message, "error");
      }
    }, 160);
  });
  popup.body.replaceChildren();
  drawBar();
  placePopup();
  popup.input.focus();
};

const openText = text => {
  const node = el("div", { className: "source", lang: learned() });
  const chars = [];
  for (const c of text) {
    if (c === "\n") { chars.push(null); node.append(el("br")); continue; }
    const span = el("span", { textContent: c });
    chars.push(span);
    node.append(span);
  }
  start();
  popup.source = { text, node, chars, mark: (index, length) => { const hits = covered(chars, index, length); chars.forEach((c, i) => c?.classList.toggle("hit", hits.includes(i))); } };
  popup.body.replaceChildren();
  drawBar();
  placePopup();
  lookUp({ source: true, index: Math.max(0, chars.findIndex(Boolean)) });
};

const snip = { node: el("div", { className: "snip" }, el("div", { className: "frame" })), open: false, from: null };
above.layer.append(snip.node);
/** Only the video stays while text in it is marked, and until the picture of it is taken. */
const showOnlyVideo = on => document.documentElement.classList.toggle("study-snip", on);
const openSnip = () => {
  if (!config.ocr) return;
  closePopup();
  snip.open = true;
  snip.from = null;
  snip.node.classList.add("open");
  showOnlyVideo(true);
  if (!paused) tell("pause", { value: true });
};
const closeSnip = () => {
  snip.open = false;
  showOnlyVideo(false);
  snip.node.classList.remove("open");
  Object.assign(snip.node.firstChild.style, { width: "0", height: "0" });
};
const dragSnip = (event, done) => {
  if (event.type === "pointerdown") snip.from = { x: event.clientX, y: event.clientY };
  if (!snip.from) return;
  const left = Math.min(snip.from.x, event.clientX);
  const top = Math.min(snip.from.y, event.clientY);
  const w = Math.abs(event.clientX - snip.from.x);
  const h = Math.abs(event.clientY - snip.from.y);
  Object.assign(snip.node.firstChild.style, { left: `${left}px`, top: `${top}px`, width: `${w}px`, height: `${h}px` });
  if (!done) return;
  closeSnip();
  if (w < 8 || h < 8) return;
  showOnlyVideo(true);
  // Until the frame is gone from the screen too.
  window.setTimeout(() => ask("ocr", { x: left / window.innerWidth, y: top / window.innerHeight, w: w / window.innerWidth, h: h / window.innerHeight })
    .then(openText, error => toast(error.message, "error"))
    .finally(() => showOnlyVideo(snip.open)), 200);
};

// ---- Menus and messages ----

const menu = { open: false, node: el("div", { className: "menu" }), items: [] };
above.layer.append(menu.node);
const openMenu = (x, y, items) => {
  menu.items = items;
  menu.node.replaceChildren(...items.map((item, i) => {
    if (item.line) return el("hr");
    if (item.heading) return el("div", { className: "heading", textContent: item.heading });
    return el("button", { type: "button", className: `item${item.on ? " on" : ""}`, data: { item: i } },
      el("span", { className: "name", textContent: item.label }), item.note && el("span", { className: "note", textContent: item.note }));
  }));
  menu.open = true;
  menu.node.classList.add("open");
  menu.node.style.maxHeight = `${Math.round(height() * 0.7)}px`;
  const r = menu.node.getBoundingClientRect();
  menu.node.style.left = `${clamp(x, 8, window.innerWidth - r.width - 8)}px`;
  menu.node.style.top = `${clamp(y - r.height - 10 > 8 && y > height() * 0.55 ? y - r.height - 10 : y, 8, height() - r.height - 8)}px`;
  menu.node.scrollTop = 0;
  keepDrawing();
};
const closeMenu = () => {
  menu.open = false;
  menu.node.classList.remove("open");
};

const toasts = el("div", { className: "toasts" });
above.layer.append(toasts);
/** Messages go to the other side when the popup is in their corner. */
const placeToasts = () => {
  toasts.classList.remove("aside");
  toasts.style.setProperty("--from-left", `${originX()}px`);
  toasts.style.setProperty("--from-right", `${dock.width - originX()}px`);
  const mine = toasts.getBoundingClientRect();
  const other = popup.node.getBoundingClientRect();
  toasts.classList.toggle("aside", popup.open && mine.right > other.left && mine.left < other.right && mine.bottom > other.top);
};
const toast = (text, level = "info", offer = null) => {
  for (const old of [...toasts.children]) if (old.dataset.text === text) old.remove();
  const node = el("div", { className: `toast ${level}`, textContent: text });
  node.dataset.text = text;
  if (offer) {
    const press = el("button", { type: "button", textContent: offer.label });
    press.dataset.do = offer.do;
    node.append(press);
  }
  toasts.append(node);
  while (toasts.childElementCount > 4) toasts.firstChild.remove();
  placeToasts();
  window.setTimeout(() => node.remove(), offer ? 30000 : Math.max(level === "info" ? 2600 : 7000, text.length * 70));
  keepDrawing();
};
/** Something in Nuvio changed too much for the mod. The prompt tells an AI agent what to repair. */
const copyPrompt = () => ask("repair").then(() => toast("The prompt is copied. Paste it to an AI agent that can edit code, like Claude Code or Codex"), error => toast(error.message, "error"));

const languageName = code => {
  if (!code) return "Unknown language";
  try {
    const name = new Intl.DisplayNames(["en"], { type: "language" }).of(code.split(/[_ (]/)[0]);
    return name && name !== code ? name : code.toUpperCase();
  } catch {
    return code;
  }
};
const keyOf = action => [config.keys[action]].flat()[0]?.replace("Comma", ",") || "";

/** The menu of the button in Nuvio's control bar. */
const openSubtitleMenu = (x, y) => {
  const { wanted } = tracks;
  const rank = language => { const i = wanted.findIndex(w => languageName(w) === languageName(language)); return i < 0 ? 99 : i; };
  const usable = tracks.tracks.filter(t => t.id !== tracks.primary && !t.file);
  const describe = t => [t.title && t.title !== languageName(t.language) ? t.title : "", t.forced ? "signs" : "", t.image ? "picture" : ""].filter(Boolean).join(", ");
  const addons = tracks.addons
    .map((a, i) => ({ ...a, i }))
    .sort((a, b) => rank(a.language) - rank(b.language) || languageName(a.language).localeCompare(languageName(b.language)) || a.i - b.i);
  const loaded = tracks.tracks.find(t => t.id === tracks.secondary)?.file;
  const toggle = (label, setting, action) => {
    const [section, key] = setting.split(/\.(?=[^.]+$)/);
    const on = section.split(".").reduce((o, k) => o[k], config)[key];
    return { label, on, note: keyOf(action), run: () => tell("set", { setting, value: !on }) };
  };
  openMenu(x, y, [
    { heading: "Second subtitle" },
    { label: "Automatic", on: tracks.auto, note: wanted.map(languageName).filter((n, i, all) => all.indexOf(n) === i).join(", "), run: () => tell("second", { auto: true }) },
    { label: "Off", on: !tracks.auto && tracks.secondary === null, run: () => tell("second") },
    ...usable.map(t => ({ label: languageName(t.language), note: describe(t), on: !tracks.auto && t.id === tracks.secondary, run: () => tell("second", { track: t.id }) })),
    ...addons.map(a => ({ label: languageName(a.language), note: [a.title !== languageName(a.language) ? a.title : "", a.addon].filter(Boolean).join(" · "), on: !tracks.auto && a.url === loaded, run: () => tell("second", { addon: a.url }) })),
    { line: true },
    { label: "Swap the two subtitles", note: keyOf("swap-subtitles"), run: run["swap-subtitles"] },
    { label: "Subtitle list", note: keyOf("subtitle-list"), on: list.open, run: run["subtitle-list"] },
    { label: "Search for a word", note: keyOf("search"), run: openSearch },
    { label: "Read text in the picture", note: keyOf("ocr"), run: openSnip },
    toggle("Pause after every line", "subtitle.pause-at-end", "toggle-pause-at-end"),
    toggle("Readings above kanji", `subtitle.${tracks.learned}.furigana`, "furigana"),
    { line: true },
    { label: "Settings", note: keyOf("open-config"), on: panel.open, run: run["open-config"] },
    ...(config.repair ? [{ line: true }, { heading: `The study tools need a repair for Nuvio ${config.repair}` }, { label: "Copy the prompt for an AI agent", run: copyPrompt }] : []),
  ]);
};

const barButton = (name, label, title) => el("button", { type: "button", className: "action", ariaLabel: title, title, html: `${icon(name)}<span>${label}</span>` });
const button = barButton("menu", "Words", "Second subtitle and word tools");
const gear = barButton("gear", "Settings", "Settings of the study tools");
const reader = barButton("read", "Read", "Read text in the picture");
const logger = barButton("log", "Log", "Log this video in NihongoTracker or AniList");
/** What of this video can be logged now. */
const openLogMenu = async () => {
  const { left, top } = logger.getBoundingClientRect();
  const about = await ask("tracking").catch(error => toast(error.message, "error"));
  if (!about) return;
  const settings = { label: "Settings", run: () => { panel.page = "tracking"; if (!panel.open) run["open-config"](); else refresh(); } };
  if (!about.nihongotracker && !about.anilist) return openMenu(left, top, [{ heading: "Neither NihongoTracker nor AniList is connected" }, settings]);
  if (!about.name) return openMenu(left, top, [{ heading: "Nuvio has not said yet what this video is" }, settings]);
  const whole = about.film ? "The whole film" : "The whole episode";
  openMenu(left, top, [
    { heading: about.name },
    about.nihongotracker && { label: "What you have watched", note: about.watched ? `${about.watched} min` : "Nothing new yet", run: () => tell("track") },
    { label: whole, note: about.counted ? "Logged already" : about.nihongotracker ? `${about.length} min` : "", on: about.counted, run: () => tell("track", { whole: true }) },
  ].filter(Boolean));
};
/** Next to Nuvio's button for the subtitles. */
const placeButtons = () => {
  let next = nuvio.querySelector('.action-pill [data-command="subtitles"]');
  for (const [node, wanted] of [[button, config?.player.button], [reader, config?.player["picture-button"]], [gear, config?.player["settings-button"]], [logger, config?.tracking?.button]]) {
    if (!wanted || !next) { node.remove(); continue; }
    if (next.nextElementSibling !== node) next.after(node);
    next = node;
  }
};
const onOurs = event => [button, reader, gear, logger].find(node => event.composedPath().includes(node));

// ---- The place at the side ----

/** The list or the settings. One closes the other, and the video makes room for them. */
const dock = { open: null, width: 0, side: "right", told: "" };

const sizeDock = () => {
  const { open } = dock;
  dock.side = config["subtitle-list"].side;
  // Nuvio's small window in the corner shows the video alone.
  const wide = open && !nuvio.classList.contains("pip-mode") ? Math.round(open.wide()) : 0;
  // A small window has no room for both, so it lies over the video.
  const covers = wide > 0 && window.innerWidth - wide < 260;
  dock.width = covers ? 0 : wide;
  if (open) {
    open.node.dataset.side = dock.side;
    open.node.style.width = covers ? "100%" : `${wide}px`;
  }
  const root = document.documentElement;
  root.classList.toggle("study-docked", dock.width > 0);
  root.style.setProperty("--study-dock", `${dock.width}px`);
  root.style.setProperty("--study-left", dock.side === "left" ? `${dock.width}px` : "0px");
  const place = { side: dock.side, size: dock.width / window.innerWidth };
  const told = JSON.stringify(place);
  if (told === dock.told || (!dock.width && !dock.told)) return;
  dock.told = told;
  tell("dock", place);
};
const openDock = what => {
  dock.open?.close();
  dock.open = what;
  what.open = true;
  what.node.classList.add("open");
  sizeDock();
  layout();
};
const closeDock = what => {
  what.open = false;
  what.node.classList.remove("open");
  dock.open = null;
  sizeDock();
  nuvio.focus({ preventScroll: true });
  layout();
};

// ---- Subtitle list ----

const list = { open: false, slot: "primary", chosen: false, lines: [], rows: [], picked: new Set(), anchor: null, now: -1, matches: [], match: -1, stamp: 0 };
list.input = el("input", { type: "text", className: "field", placeholder: "Find", spellcheck: false, autocomplete: "off" });
list.count = el("span", { className: "count" });
list.body = el("div", { className: "rows" });
list.foot = el("footer", {}, el("span"), el("button", { type: "button", className: "button", textContent: "Copy", data: { do: "copy-picked" } }), el("button", { type: "button", className: "button", textContent: "Clear", data: { do: "clear-picked" } }));
list.tabs = ["primary", "secondary"].map(slot => el("button", { type: "button", className: "tab", data: { do: "tab", slot }, textContent: slot === "primary" ? "First" : "Second" }));
list.node = el("aside", { className: "list" },
  el("header", {}, list.tabs, tool("list-close", "close", "Close the list")),
  el("div", { className: "find" }, list.input, list.count, tool("find-previous", "up", "Previous"), tool("find-next", "fold", "Next")),
  list.body, list.foot);
above.layer.append(list.node);

/** As wide as in the settings, but never too narrow to read or wider than the video. */
list.wide = () => clamp(window.innerWidth * config["subtitle-list"].width, 240, window.innerWidth * 0.6);
const openList = () => {
  if (list.open) return;
  openDock(list);
  loadList();
};
const closeList = () => list.open && closeDock(list);
list.close = closeList;
const clock = s => {
  const two = n => String(Math.floor(n)).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${two((s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
};
const loadList = async () => {
  const stamp = ++list.stamp;
  const { slot } = list;
  let lines;
  try {
    lines = await ask("lines", { slot });
  } catch {
    lines = [];
  }
  if (stamp !== list.stamp) return;
  const times = new Set([...list.picked].map(i => list.lines[i]?.[0]));
  list.lines = lines;
  list.picked = new Set(lines.flatMap((l, i) => (times.has(l[0]) ? [i] : [])));
  list.rows = lines.map(([start, , text], i) => el("div", { className: "line", data: { line: i } },
    config["subtitle-list"].timestamps && el("time", { textContent: clock(start) }), el("span", { textContent: text })));
  list.body.replaceChildren(...(list.rows.length ? list.rows : [el("p", { className: "nothing", textContent: "No lines yet" })]));
  for (const tab of list.tabs) tab.classList.toggle("on", tab.dataset.slot === slot);
  list.now = -1;
  drawPicked();
  findAll(false);
  follow(true);
};
/** Subtitles inside a video are read bit by bit, so the list grows while it plays. */
const seen = (slot, text) => {
  if (slot !== list.slot || list.lines.some(l => l[2] === text && Math.abs(l[0] - position) < 60)) return;
  window.setTimeout(() => { if (list.open && slot === list.slot) loadList(); }, 250);
};
const follow = force => {
  if (!list.open) return;
  let now = -1;
  for (let i = 0; i < list.lines.length && list.lines[i][0] <= position + 0.05; i++) now = i;
  if (now === list.now && !force) return;
  list.rows[list.now]?.classList.remove("now");
  list.now = now;
  const row = list.rows[now];
  row?.classList.add("now");
  // It does not scroll away under the pointer.
  if (row && !within(list.body.getBoundingClientRect(), pointer.x, pointer.y)) center(row);
};
const center = row => { list.body.scrollTop = row.offsetTop - list.body.clientHeight / 2 + row.offsetHeight / 2; };

const pick = (i, event) => {
  if (event.shiftKey && list.anchor !== null) {
    const [from, to] = [Math.min(list.anchor, i), Math.max(list.anchor, i)];
    if (!event.ctrlKey && !event.metaKey) list.picked.clear();
    for (let n = from; n <= to; n++) list.picked.add(n);
  } else if (event.ctrlKey || event.metaKey) {
    if (!list.picked.delete(i)) list.picked.add(i);
    list.anchor = i;
  } else {
    list.anchor = i;
    list.picked.clear();
    tell("seek", { to: list.lines[i][0] + 0.01 });
  }
  drawPicked();
};
const drawPicked = () => {
  list.rows.forEach((row, i) => row.classList.toggle("picked", list.picked.has(i)));
  const lines = [...list.picked].sort((a, b) => a - b).map(i => list.lines[i]);
  list.foot.classList.toggle("open", lines.length > 0);
  list.foot.firstChild.textContent = `${lines.length} ${lines.length === 1 ? "line" : "lines"} as context`;
  tell("context", { slot: list.slot, lines });
  return lines;
};
const copyPicked = () => {
  const text = [...list.picked].sort((a, b) => a - b).map(i => list.lines[i][2]).join("\n");
  if (text) tell("copy", { text }).then(() => toast("Copied"));
};

const findAll = (move = true) => {
  const plain = text => (config["subtitle-list"]["ignore-whitespace"] ? text.replace(/\s+/gu, "") : text).toLowerCase();
  const query = plain(list.input.value);
  list.matches = query ? list.lines.flatMap((l, i) => (plain(l[2]).includes(query) ? [i] : [])) : [];
  list.rows.forEach((row, i) => row.classList.toggle("found", list.matches.includes(i)));
  list.match = list.matches.length ? Math.max(0, list.matches.findIndex(i => i >= list.now)) : -1;
  drawMatch(move);
};
const drawMatch = move => {
  list.rows.forEach((row, i) => row.classList.toggle("match", list.matches[list.match] === i));
  list.count.textContent = list.input.value ? `${list.match + 1} of ${list.matches.length}` : "";
  const i = list.matches[list.match];
  if (!move || i === undefined) return;
  center(list.rows[i]);
  if (config["subtitle-list"]["search-seeks"]) tell("seek", { to: list.lines[i][0] + 0.01 });
};
const findNext = by => {
  if (!list.open) return openFind();
  if (!list.matches.length) return;
  list.match = (list.match + by + list.matches.length) % list.matches.length;
  drawMatch(true);
};
const openFind = () => {
  if (panel.open) {
    if (panel.page) openPage("");
    return panel.finder.input.focus();
  }
  openList();
  list.input.focus();
  list.input.select();
};
list.input.addEventListener("input", () => findAll());

// ---- Settings ----

// The program describes all of its settings, and this draws the description. Nothing here knows a setting by
// name, so a new one shows up by itself. What a click, a drag and a key do with something is in its `act`, `grab`
// and `keys`: the listeners at the end of this file look for them, so that nothing in here reaches Nuvio.

const panel = {
  open: false, about: null, newest: 0, page: "", trouble: "", waits: 0, loading: false,
  rows: new Map(), groups: new Map(), places: new Map(), opened: new Set(),
  unfolded: null, drag: null, recording: null, answer: null, upcoming: null, stamp: 0,
  wide: () => Math.max(clamp(window.innerWidth * 0.34, 400, 520), Math.min(window.innerWidth * 0.265, 680)),
};

/** Shows a text, or nothing at all. What stays the same is not touched. */
const say = (node, text) => {
  if (node.textContent !== (text || "")) node.textContent = text || "";
  node.hidden = !text;
};
/** Makes these the children of a node. Those in place stay as they are: what is typed in them, their focus, where they are scrolled to. */
const arrange = (parent, nodes) => {
  const held = above.root.activeElement;
  for (const child of [...parent.children]) if (!nodes.includes(child)) child.remove();
  nodes.forEach((node, i) => { if (parent.children[i] !== node) parent.insertBefore(node, parent.children[i] || null); });
  if (held && parent.contains(held) && above.root.activeElement !== held) held.focus({ preventScroll: true });
};
/** Fills a node from a list, unless it already shows the same one. */
const refill = (node, list, make) => {
  const made = JSON.stringify(list);
  if (node.made === made) return;
  node.made = made;
  node.replaceChildren(...list.map(make));
};
const push = (text, act, kind = "") => el("button", { type: "button", className: `push ${kind}`, textContent: text, act });
const small = (name, title, act, kind = "") => el("button", { type: "button", className: `small ${kind}`, title, ariaLabel: title, html: icon(name), act });

// What is sent, and what comes back.

/** One after the other, so that an older change never arrives after a newer one. */
let turn = Promise.resolve();
const inTurn = job => (turn = turn.then(job, job));
const request = what => ask("settings", { request: what });

const learn = about => {
  if (about && !(about.revision < panel.about?.revision)) panel.about = about;
};
const refresh = async () => {
  if (panel.loading) return;
  panel.loading = true;
  try {
    learn((await request({ do: "get" })).settings);
    panel.trouble = "";
    window.setTimeout(catchUp, 100);
  } catch (error) {
    panel.trouble = error.message;
  }
  panel.loading = false;
  drawPanel();
};
/** Asks again when something has changed that no answer has told yet. */
const catchUp = () => {
  if (panel.open && !panel.waits && !panel.drag && panel.newest > (panel.about?.revision ?? -1)) refresh();
};

/** Sends a change from a row, and shows there what went wrong. Gives whether it worked. */
const send = async (row, what) => {
  const wait = ["set", "reset", "add", "remove", "move"].includes(what.do) ? inTurn : job => job();
  panel.upcoming = null;
  panel.waits++;
  row.waits++;
  row.trouble = "";
  showRow(row, row.item);
  if (["set", "reset"].includes(what.do)) reveal();
  let answer;
  try {
    answer = await wait(() => request(what)) || {};
  } catch (error) {
    answer = { error: error.message };
  }
  panel.waits--;
  row.waits--;
  row.trouble = answer.error || "";
  if (answer.error) row.control.refuse?.();
  learn(answer.settings);
  drawPanel();
  if (answer.message) toast(answer.message);
  if (answer.error && !row.node.isConnected) toast(answer.error, "error");
  catchUp();
  return !answer.error;
};
/** Shows a value while it still changes. Only the newest one counts, and the next goes out when the last has arrived. */
const preview = (id, value) => {
  const busy = Boolean(panel.upcoming);
  panel.upcoming = { id, value };
  reveal();
  if (!busy) inTurn(async () => {
    while (panel.upcoming) {
      const { upcoming } = panel;
      try { await request({ do: "set", ...upcoming, preview: true }); } catch { /* The final one tells what is wrong. */ }
      if (panel.upcoming === upcoming) panel.upcoming = null;
    }
  });
};

// Rows: what stands around every control.

const makeRow = item => {
  const row = { item, shape: shapeOf(item), waits: 0, held: false, trouble: "" };
  row.name = el("span", { className: "name" });
  row.reset = small("undo", "", () => resetRow(row), "reset");
  row.note = el("p", { className: "note" });
  row.warning = el("p", { className: "warning" });
  row.error = el("p", { className: "error", role: "alert" });
  row.save = value => {
    row.control.undo?.();
    row.held = false;
    row.item = { ...row.item, value };
    return send(row, { do: "set", id: row.item.id, value });
  };
  /** A value on its way, from a drag. `settle` keeps it. */
  row.slide = value => {
    row.control.undo?.();
    row.held = true;
    row.item = { ...row.item, value };
    row.control.show(row.item);
    preview(row.item.id, value);
  };
  row.settle = () => {
    window.clearTimeout(row.timer);
    if (row.held) row.save(row.item.value);
  };
  /** A small step, by a key or a button. It is kept when no other follows. */
  row.nudge = value => {
    row.slide(value);
    window.clearTimeout(row.timer);
    row.timer = window.setTimeout(row.settle, 450);
  };
  row.control = KINDS[item.kind](row);
  const { side, under, act } = row.control;
  row.head = el("div", { className: "head-line", act }, el("div", { className: "about" }, el("div", { className: "title" }, row.name, row.reset), row.note), side);
  row.node = el("div", { className: `setting is-${item.kind}` }, row.head, under, row.warning, row.error);
  row.node.row = row;
  return row;
};
/** What a control is built for. With another shape it is built again. */
const shapeOf = item => [item.kind, item.slider, item.long, item.code, item.secret, item.alpha, item.free, item.fonts, item.markers, item.movable, isShort(item)].join();

const showRow = (row, item) => {
  row.item = row.waits || row.held ? { ...item, value: row.item.value } : item;
  const off = item.enabled === false;
  row.node.classList.toggle("off", off);
  row.node.inert = off;
  say(row.name, row.untitled ? "" : item.title);
  say(row.note, item.note);
  row.head.hidden = !row.name.textContent && !item.note && !row.control.side;
  say(row.warning, item.warning);
  say(row.error, row.trouble);
  row.reset.hidden = !item.changed || off;
  if (item.changed) row.reset.title = row.reset.ariaLabel = `Back to the default: ${inWords(item, item.default)}`;
  row.control.show(row.item);
};
/** The node of an item, with the row it had before if there is one. */
const drawRow = (item, untitled = false) => {
  let row = panel.rows.get(item.id);
  if (row?.shape !== shapeOf(item)) panel.rows.set(item.id, row = makeRow(item));
  row.drawn = panel.stamp;
  row.untitled = untitled;
  showRow(row, item);
  return row.node;
};
const resetRow = row => {
  row.held = false;
  row.control.undo?.();
  send(row, { do: "reset", id: row.item.id });
};

const inUnit = (item, n) => `${(n * (item.scale || 1)).toFixed(item.decimals || 0)}${item.unit ? ` ${item.unit}` : ""}`;
const inWords = (item, value) => {
  const text = {
    switch: () => (value ? "on" : "off"),
    choice: () => item.choices.find(c => c.value === value)?.title || value,
    number: () => inUnit(item, value),
    lines: () => value.join(", "),
    key: () => value.map(shownKey).join(", ") || "off",
  }[item.kind];
  const said = String(text ? text() : value ?? "") || "empty";
  return said.length > 80 ? `${said.slice(0, 80)}…` : said;
};

/** Opens what a row keeps folded, like a list of choices. The one that was open before closes. */
const unfold = (row, on = panel.unfolded !== row) => {
  const before = panel.unfolded;
  panel.unfolded = on ? row : null;
  if (before && before !== row) showFold(before, false);
  if (row) showFold(row, on);
};
const showFold = (row, on) => {
  const { fold, handle, unfolded } = row.control;
  const held = fold.contains(above.root.activeElement);
  fold.hidden = !on;
  handle.ariaExpanded = on;
  if (on) {
    unfolded?.();
    fold.scrollIntoView({ block: "nearest" });
  } else if (held) {
    handle.focus({ preventScroll: true });
  }
};

// The parts that controls are made of.

/** A text field. It saves with Enter and when it is left, and nothing from outside changes what somebody types in it. */
const makeField = ({ long, code, secret, placeholder, marks, save, enter = true }) => {
  const input = el(long ? "textarea" : "input", { className: "in", placeholder: placeholder || "", spellcheck: false, autocomplete: "off", ...(long ? { rows: 1 } : { type: secret ? "password" : "text" }) });
  // The same text behind it gives the field its size, and the markers in it their colour.
  const copy = el("div", { className: "copy", ariaHidden: true });
  const field = { input, saved: "", refused: null, node: el("div", { className: `box${long ? " long" : ""}${code ? " code" : ""}` }, copy, input) };
  // Nothing but spaces would look like nothing at all.
  const plain = text => (/^ +$/.test(text) ? el("span", { className: "blank", textContent: text.replaceAll(" ", "␣") }) : text || input.placeholder);
  field.draw = () => copy.replaceChildren(...(marks ? marks(input.value) : [plain(input.value)]), "\u200b");
  field.show = text => {
    const typing = input.value !== field.saved || field.refused !== null;
    field.saved = text;
    if (typing || input.value === text) return;
    input.value = text;
    field.draw();
  };
  field.keep = (again = false) => {
    const text = input.value;
    if (!save || text === field.saved || (text === field.refused && !again)) return;
    field.refused = null;
    field.saved = text;
    save(text);
  };
  field.undo = () => {
    field.refused = null;
    input.value = field.saved;
    field.draw();
  };
  field.refuse = () => { field.refused = input.value; };
  input.field = field;
  input.addEventListener("input", field.draw);
  input.addEventListener("blur", () => field.keep());
  input.keys = event => {
    if (event.key !== "Enter" || event.isComposing || (enter ? event.shiftKey : !event.ctrlKey && !event.metaKey)) return false;
    field.keep(true);
    return true;
  };
  field.node.act = () => input.focus();
  field.draw();
  return field;
};

const KNOB = 20;
/** A line with a knob. `on` says what happens with each value on the way, with small steps, and at the end. */
const makeSlider = ({ min, max, step = 1 }, on, kind = "") => {
  const node = el("div", { className: `slider ${kind}`, role: "slider", tabIndex: 0, ariaValueMin: min, ariaValueMax: max }, el("i", { className: "track" }), el("i", { className: "knob" }));
  const digits = (String(step).split(".")[1] || "").length;
  const fit = n => clamp(Number((Math.round(n / step) * step).toFixed(digits)), min, max);
  const share = n => clamp((n - min) / (max - min), 0, 1);
  let now = min;
  node.fit = fit;
  node.show = (n, words, usual) => {
    now = n;
    node.style.setProperty("--at", share(n));
    // A mark at the default, once the knob is somewhere else.
    node.classList.toggle("marked", usual !== undefined && usual !== n);
    if (usual !== undefined) node.style.setProperty("--usual", share(usual));
    node.ariaValueNow = n;
    node.ariaValueText = words;
  };
  node.grab = event => {
    const before = now;
    const r = node.getBoundingClientRect();
    const room = r.width - KNOB;
    const away = event.clientX - (r.left + KNOB / 2 + room * share(now));
    const onKnob = Math.abs(away) <= KNOB / 2;
    const move = ({ clientX }) => {
      const n = fit(min + clamp((clientX - (onKnob ? away : 0) - r.left - KNOB / 2) / room, 0, 1) * (max - min));
      if (n !== now) on.slide(n);
    };
    if (!onKnob) move(event);
    return { move, drop: on.drop, cancel: () => on.cancel(before) };
  };
  node.keys = ({ key, shiftKey }) => {
    const by = { ArrowLeft: -1, ArrowRight: 1, PageDown: -10, PageUp: 10 }[key] * (shiftKey ? 10 : 1);
    const n = key === "Home" ? min : key === "End" ? max : by ? fit(now + by * step) : null;
    if (n === null) return false;
    if (n !== now) on.nudge(n);
    return true;
  };
  return node;
};
/** What a slider does with the value of a row. */
const slides = row => ({
  slide: row.slide,
  nudge: row.nudge,
  drop: row.settle,
  cancel: before => { row.slide(before); row.held = false; },
});

const matches = (text, words) => words.toLowerCase().split(/\s+/).every(word => text.toLowerCase().includes(word));
const makeFinder = (placeholder, changed) => {
  const input = el("input", { type: "text", className: "in", placeholder, ariaLabel: placeholder, spellcheck: false, autocomplete: "off" });
  input.addEventListener("input", changed);
  return { input, node: el("div", { className: "box finder", act: () => input.focus() }, el("span", { html: icon("search") }), input) };
};
/** A list to choose from. A long one has a field to find something, which also takes a text of one's own where that is allowed. */
const makeOptions = ({ free, fonts, chosen, choose }) => {
  const list = el("div", { className: "options", role: "listbox" });
  const none = el("p", { className: "none", textContent: "Nothing found" });
  const finder = makeFinder("Find", () => options.draw());
  const pick = value => {
    finder.input.value = "";
    choose(value);
  };
  const options = { all: [], node: el("div", { className: "fold", hidden: true }, finder.node, list, none) };
  options.draw = () => {
    const words = finder.input.value.trim();
    const own = free && words && !options.all.some(o => o.value === words || o.title === words);
    const found = options.all.filter(o => matches(`${o.title} ${o.value}`, words));
    if (own) found.unshift({ value: words, title: `Use “${words}”` });
    finder.input.placeholder = finder.input.ariaLabel = !free ? "Find" : options.all.length ? "Find or type one" : "Type one";
    finder.node.hidden = !free && options.all.length < 11;
    none.hidden = found.length > 0 || !words;
    refill(list, found, o => el("button", { type: "button", className: "option", role: "option", act: () => pick(o.value) },
      el("span", { textContent: o.title, style: fonts && o.value ? `font-family: ${fontList(o.value)}` : "" }), o.note && el("small", { textContent: o.note })));
    [...list.children].forEach((node, i) => { node.ariaSelected = found[i].value === chosen?.(); });
  };
  options.unfolded = () => {
    options.draw();
    const now = list.querySelector("[aria-selected=true]");
    if (now) list.scrollTop = now.offsetTop - list.clientHeight / 2;
    if (!finder.node.hidden) finder.input.focus({ preventScroll: true });
    else if (byKeys) (now || list.firstChild)?.focus({ preventScroll: true });
  };
  finder.input.keys = event => {
    if (event.key !== "Enter") return false;
    list.firstChild?.act();
    return true;
  };
  return options;
};

// One control for every kind of setting. `side` is next to the title, `under` below it, and `fold` opens on demand.

const isShort = ({ kind, free, fonts, choices }) => kind === "choice" && !free && !fonts && [2, 3, 4].includes(choices.length)
  && choices.every(c => !c.note) && choices.reduce((sum, c) => sum + c.title.length, 0) <= 34;

const KINDS = {
  switch(row) {
    const act = () => row.save(!row.item.value);
    const side = el("button", { type: "button", className: "switch", role: "switch", act });
    return { side, act, show: item => Object.assign(side, { ariaChecked: Boolean(item.value), ariaLabel: item.title }) };
  },

  choice(row) {
    if (isShort(row.item)) {
      const node = el("div", { className: "segments", role: "radiogroup" });
      node.keys = ({ key }) => {
        const by = { ArrowLeft: -1, ArrowRight: 1 }[key];
        if (!by) return false;
        const { choices, value } = row.item;
        const next = (choices.findIndex(c => c.value === value) + by + choices.length) % choices.length;
        row.save(choices[next].value);
        node.children[next].focus();
        return true;
      };
      return {
        under: node,
        show: item => {
          node.ariaLabel = item.title;
          refill(node, item.choices, c => el("button", { type: "button", role: "radio", textContent: c.title, act: () => row.save(c.value) }));
          const now = item.choices.findIndex(c => c.value === item.value);
          [...node.children].forEach((b, i) => Object.assign(b, { ariaChecked: i === now, tabIndex: i === Math.max(now, 0) ? 0 : -1 }));
        },
      };
    }
    const said = el("span", { className: "said" });
    const handle = el("button", { type: "button", className: "handle", ariaHasPopup: "listbox", ariaExpanded: false }, said, el("span", { html: icon("fold") }));
    const options = makeOptions({
      free: row.item.free, fonts: row.item.fonts,
      chosen: () => row.item.value,
      choose: value => {
        row.save(value);
        // Fonts are tried one after the other.
        if (!row.item.fonts) unfold(row, false);
      },
    });
    return {
      side: handle, handle, fold: options.node, under: options.node, unfolded: options.unfolded,
      act: () => unfold(row),
      show: item => {
        const now = item.choices.find(c => c.value === item.value);
        say(said, now?.title || item.value || "Not set");
        said.style.fontFamily = item.fonts && item.value ? fontList(item.value) : "";
        handle.ariaLabel = `${item.title}: ${said.textContent}`;
        options.all = item.choices;
        if (!options.node.hidden) options.draw();
      },
    };
  },

  number(row) {
    const { item } = row;
    const field = makeField({ save: text => {
      const { min, max, scale = 1 } = row.item;
      const n = Number(text.replace(",", ".").replace(/[^\d.eE+-]+$/, ""));
      const value = Number((n / scale).toPrecision(12));
      if (!text.trim() || !Number.isFinite(n)) return refuse(row, `Write a number, like ${inUnit(row.item, row.item.default ?? min)}`);
      if (value < min || value > max) return refuse(row, `Between ${inUnit(row.item, min)} and ${inUnit(row.item, max)}`);
      row.save(value);
    } });
    const slider = makeSlider(item, slides(row));
    const step = by => row.nudge(slider.fit(row.item.value + by * (row.item.step || 1)));
    const { keys } = field.input;
    field.input.inputMode = "decimal";
    field.input.keys = event => {
      const by = { ArrowUp: 1, ArrowDown: -1 }[event.key];
      if (by) step(by);
      return by ? true : keys(event);
    };
    const unit = el("span", { className: "unit" });
    field.node.append(unit);
    field.node.classList.add("amount");
    return {
      side: item.slider ? field.node : el("div", { className: "stepper" }, small("minus", "Less", () => step(-1)), field.node, small("add", "More", () => step(1))),
      under: item.slider && slider,
      refuse: field.refuse, undo: field.undo,
      show: item => {
        say(unit, item.unit);
        field.input.ariaLabel = slider.ariaLabel = item.title;
        slider.show(item.value, inUnit(item, item.value), item.default);
        field.show((item.value * (item.scale || 1)).toFixed(item.decimals || 0));
      },
    };
  },

  text(row) {
    const { long, code, secret, placeholder } = row.item;
    // Addresses and paths are one line, but one that has to be seen as a whole.
    const field = makeField({ long: long || (code && !secret), code, secret, placeholder, enter: !long, save: text => row.save(long ? text : text.replaceAll("\n", " ")) });
    const eye = secret && small("eye", "Show or hide it", () => { field.input.type = field.input.type === "text" ? "password" : "text"; });
    if (eye) field.node.append(eye);
    return {
      under: field.node, act: () => field.input.focus(), refuse: field.refuse, undo: field.undo,
      show: item => { field.input.ariaLabel = item.title; field.show(item.value || ""); },
    };
  },

  lines(row) {
    const field = makeField({ long: true, code: row.item.code, placeholder: row.item.placeholder || "One per line", enter: false, save: text => row.save(text.split("\n").filter(line => line.trim())) });
    return {
      under: field.node, act: () => field.input.focus(), refuse: field.refuse, undo: field.undo,
      show: item => { field.input.ariaLabel = item.title; field.show(item.value.join("\n")); },
    };
  },

  template(row) {
    const known = () => panel.about.markers?.[row.item.markers] || [];
    const field = makeField({
      long: true, code: true, save: row.save,
      marks: text => text.split(/(\{[^{}\s]*\})/).map(part => {
        if (!/^\{.*\}$/.test(part)) return part;
        const name = part.slice(1, -1).split(":")[0];
        return el("mark", { className: known().some(m => m.value.slice(1, -1) === name) ? "" : "unknown", textContent: part });
      }),
    });
    const options = makeOptions({ choose: marker => {
      const { input } = field;
      input.setRangeText(marker, input.selectionStart, input.selectionEnd, "end");
      field.draw();
      input.focus();
    } });
    options.node.classList.add("coded");
    const handle = el("button", { type: "button", className: "push slim", ariaExpanded: false, textContent: "Insert", act: () => unfold(row) });
    return {
      side: handle, handle, fold: options.node, under: [field.node, options.node], unfolded: options.unfolded,
      act: () => field.input.focus(), refuse: field.refuse, undo: field.undo,
      show: item => {
        field.input.ariaLabel = item.title;
        field.show(item.value || "");
        options.all = known().map(m => ({ value: m.value, title: m.title, note: m.value }));
        if (!options.node.hidden) options.draw();
      },
    };
  },

  color(row) {
    const handle = el("button", { type: "button", className: "swatch", ariaExpanded: false, act: () => unfold(row) });
    let look = { h: 0, s: 0, v: 1, a: 1 };
    const pick = (part, how = row.slide) => {
      look = { ...look, ...part };
      how(colorCode(look, row.item.alpha));
    };
    const area = el("div", { className: "area", role: "slider", tabIndex: 0, ariaLabel: "Strength and brightness" }, el("i", { className: "knob" }));
    const cancel = before => { look = before; pick({}); row.held = false; };
    area.grab = event => {
      const before = look;
      const r = area.getBoundingClientRect();
      const move = ({ clientX, clientY }) => pick({ s: clamp((clientX - r.left) / r.width, 0, 1), v: 1 - clamp((clientY - r.top) / r.height, 0, 1) });
      move(event);
      return { move, drop: row.settle, cancel: () => cancel(before) };
    };
    area.keys = ({ key, shiftKey }) => {
      const by = shiftKey ? 0.1 : 0.01;
      const [s, v] = { ArrowLeft: [-by, 0], ArrowRight: [by, 0], ArrowDown: [0, -by], ArrowUp: [0, by] }[key] || [];
      if (s === undefined) return false;
      pick({ s: clamp(look.s + s, 0, 1), v: clamp(look.v + v, 0, 1) }, row.nudge);
      return true;
    };
    const line = (part, max, kind) => {
      let before;
      return makeSlider({ min: 0, max }, {
        slide: n => { before ||= look; pick({ [part]: n / (part === "h" ? 1 : max) }); },
        nudge: n => pick({ [part]: n / (part === "h" ? 1 : max) }, row.nudge),
        drop: () => { before = null; row.settle(); },
        cancel: () => { if (before) cancel(before); before = null; },
      }, kind);
    };
    const hue = line("h", 359, "hue");
    const alpha = line("a", 100, "alpha");
    hue.ariaLabel = "Color";
    alpha.ariaLabel = "How solid it is";
    const field = makeField({ code: true, save: text => {
      const written = readColor(text, row.item.alpha);
      return written ? row.save(written) : refuse(row, `Write it like ${row.item.alpha ? "#FFCC00, or #FFCC0080 to see through it" : "#FFCC00"}`);
    } });
    field.node.classList.add("amount");
    const ready = el("div", { className: "swatches" }, (row.item.alpha ? ["#00000000", "#0000008C", ...SWATCHES] : SWATCHES).map(c =>
      el("button", { type: "button", className: "swatch", title: c, ariaLabel: c, style: `--colour: ${c}`, act: () => row.save(c) })));
    const fold = el("div", { className: "fold picker", hidden: true }, area, hue, row.item.alpha && alpha, ready);
    return {
      side: el("div", { className: "paint" }, field.node, handle), handle, fold, under: fold, act: () => unfold(row), refuse: field.refuse, undo: field.undo,
      show: item => {
        // Black and grey have no hue of their own, so the one that was chosen stays.
        if (colorCode(look, item.alpha) !== plainly(item.value)) look = colorLook(item.value, look.h);
        field.input.ariaLabel = `${item.title}, code`;
        handle.ariaLabel = `${item.title}: ${item.value}`;
        handle.style.setProperty("--colour", item.value);
        fold.style.setProperty("--hue", look.h);
        fold.style.setProperty("--plain", item.value.slice(0, 7));
        area.style.setProperty("--x", look.s);
        area.style.setProperty("--y", 1 - look.v);
        area.ariaValueText = `${Math.round(look.s * 100)} % strong, ${Math.round(look.v * 100)} % bright`;
        hue.show(Math.round(look.h), `${Math.round(look.h)}°`);
        alpha.show(Math.round(look.a * 100), `${Math.round(look.a * 100)} %`);
        field.show(plainly(item.value));
        for (const b of ready.children) b.ariaPressed = b.title === plainly(item.value);
      },
    };
  },

  key(row) {
    const side = el("div", { className: "combos" });
    const without = i => row.save(row.item.value.filter((_, n) => n !== i));
    const makeCombo = ({ name, i, listens, held }) => {
      if (listens) return el("button", { type: "button", className: "caps listens", act: stopListening }, held?.length ? [held, "…"].flat().map(k => el("kbd", { textContent: k })) : "Press the keys");
      if (!name) return el("button", { type: "button", className: "caps none", textContent: "Off", title: "Press to choose a key", act: () => listen(row, i) });
      const caps = el("button", { type: "button", className: "caps", title: "Press to choose another key", act: () => listen(row, i) }, shownKey(name, true).map(k => el("kbd", { textContent: k })));
      caps.keys = ({ key }) => ["Delete", "Backspace"].includes(key) && (without(i), true);
      return el("span", { className: "combo" }, caps, small("close", `Turn ${shownKey(name)} off`, () => without(i), "off-badge"));
    };
    return {
      side,
      focus: i => side.querySelectorAll(".caps")[i]?.focus(),
      show: item => {
        const { at = -1, held } = panel.recording?.row === row ? panel.recording : {};
        const all = item.value.map((name, i) => ({ name, i, listens: i === at, held: i === at && held }));
        if (!all.length || at === all.length) all.push({ i: all.length, listens: at === all.length, held });
        if (item.value.length && at < 0 && !item.single) all.unshift({ more: true });
        refill(side, all, one => (one.more ? small("add", "One more key for the same", () => listen(row, item.value.length), "more") : makeCombo(one)));
      },
    };
  },

  records(row) {
    const list = el("div", { className: "records" });
    const add = el("div", {});
    const known = new Map();
    return {
      list, under: [list, add],
      show: item => {
        const ids = item.records.map(r => r.id);
        const added = row.adding && ids.find(id => !known.has(id));
        if (added) panel.opened.add(`${item.id} ${added}`);
        for (const id of known.keys()) if (!ids.includes(id)) known.delete(id);
        arrange(list, item.records.map((record, i) => {
          if (!known.has(record.id)) known.set(record.id, makeRecord(row, record.id, list));
          known.get(record.id).show(record, i, ids.length);
          return known.get(record.id).node;
        }));
        arrange(add, item.add ? [drawRow(item.add)] : []);
        if (item.add) panel.rows.get(item.add.id).adds = row;
        if (added) row.added = known.get(added).node;
      },
    };
  },

  action(row) {
    const side = push("", () => doIt(row), "slim");
    return {
      side,
      show: item => {
        side.textContent = item.button;
        side.classList.toggle("busy", row.waits > 0);
      },
    };
  },

  info(row) {
    const side = el("span", { className: "said" });
    const sign = el("span", { className: "sign" });
    return {
      side: el("div", { className: "fact" }, sign, side),
      show: item => {
        say(side, item.value || "");
        sign.className = `sign ${item.state || ""}`;
        refill(sign, item.state ? [item.state] : [], state => el("span", { html: icon(state === "ok" ? "check" : "warning") }));
      },
    };
  },
};
/** Something typed that cannot be a value. It stays there to be corrected. */
const refuse = (row, why) => {
  row.trouble = why;
  row.control.refuse();
  showRow(row, row.item);
};

// Colours: "#RRGGBB" or "#RRGGBBAA", and what the picker works with (h 0 to 359, the others 0 to 1).

const SWATCHES = ["#FFFFFF", "#FFD700", "#00E5FF", "#FF5C5C", "#00FF88", "#F97316", "#3B82F6", "#000000"];
/** In capitals, and without the part for transparency when there is none. */
const plainly = code => code.toUpperCase().replace(/^(#.{6})FF$/, "$1");
const colorCode = ({ h, s, v, a }, alpha) => {
  const part = n => {
    const k = (n + h / 60) % 6;
    return v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
  };
  return plainly(`#${[part(5), part(3), part(1), ...(alpha ? [a] : [])].map(c => Math.round(c * 255).toString(16).padStart(2, "0")).join("")}`);
};
const colorLook = (code, hue = 0) => {
  const [r, g, b, a = 1] = code.match(/[\da-f]{2}/gi).map(c => parseInt(c, 16) / 255);
  const v = Math.max(r, g, b);
  const span = v - Math.min(r, g, b);
  const h = !span ? hue : 60 * (v === r ? ((g - b) / span + 6) % 6 : v === g ? (b - r) / span + 2 : (r - g) / span + 4);
  return { h, s: v ? span / v : 0, v, a };
};
/** What somebody typed as a colour, or null. Short forms like "fc0" count too. */
const readColor = (text, alpha) => {
  let code = text.trim().replace(/^#/, "");
  if (/^[\da-f]{3,4}$/i.test(code)) code = [...code].map(c => c + c).join("");
  if (!/^([\da-f]{6}|[\da-f]{8})$/i.test(code) || (code.length === 8 && !alpha)) return null;
  return plainly(`#${code}`);
};

// Keys: the next ones pressed become the setting.

const listen = (row, at) => {
  stopListening();
  panel.recording = { row, at, held: [] };
  row.control.show(row.item);
};
const stopListening = (focus = false) => {
  const { recording } = panel;
  panel.recording = null;
  if (!recording) return;
  recording.row.control.show(recording.row.item);
  if (focus) recording.row.control.focus(recording.at);
};
const hear = event => {
  const { row, at } = panel.recording;
  const held = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && SHOWN.super].filter(Boolean);
  if (event.key === "Escape" && !held.length) return stopListening(true);
  if (event.type === "keyup" || MODIFIERS[event.key] || event.key === "AltGraph") {
    panel.recording.held = held;
    return row.control.show(row.item);
  }
  const name = keyName(event);
  if (!name || event.repeat) return;
  const value = [...row.item.value];
  value[at] = name;
  panel.recording = null;
  row.save(value.filter((k, i) => value.findIndex(other => readKey(other) === readKey(k)) === i));
  row.control.focus(at);
};
// Records: things that can be added, moved and removed, each with settings of its own.

/**
 * Sends a record to another place, or away without one. What is open stays open and the keyboard stays with it,
 * also where the names of records are only their places in the list.
 */
const rearrange = async (row, id, to) => {
  const { item } = row;
  const list = row.control.list;
  const name = record => `${item.id} ${record.id}`;
  const from = item.records.findIndex(r => r.id === id);
  if (row.waits || from < 0) return;
  const put = all => {
    const [one] = all.splice(from, 1);
    if (to !== undefined) all.splice(to, 0, one);
    return all;
  };
  const parts = node => (node ? [...node.querySelectorAll("button")] : []);
  const at = parts(list.children[from]).indexOf(above.root.activeElement);
  // It is there at once, and the answer only confirms it.
  const records = put([...item.records]);
  row.item = { ...item, records };
  row.control.show(row.item);
  const worked = await send(row, { do: to === undefined ? "remove" : "move", id: item.id, record: id, to });
  if (worked && row.item.records.length === records.length) {
    // Somebody can have opened one since.
    const opened = records.map(r => panel.opened.has(name(r)));
    row.item.records.forEach((r, i) => panel.opened[opened[i] ? "add" : "delete"](name(r)));
    drawPanel();
  }
  const there = parts(list.children[worked && to !== undefined ? to : from]);
  if (at >= 0 && there.length) (there[at] && !there[at].disabled ? there[at] : there.at(-1)).focus({ preventScroll: true });
};

const makeRecord = (row, id, list) => {
  const record = {};
  const key = `${row.item.id} ${id}`;
  const toggle = () => {
    const on = !panel.opened.delete(key);
    if (on) panel.opened.add(key);
    row.control.show(row.item);
    if (on) node.scrollIntoView({ block: "nearest" });
  };
  const grip = small("grip", "Drag to move it, or use the arrow keys", null, "grip");
  const name = el("span", { className: "name" });
  const note = el("p", { className: "note" });
  const handle = el("button", { type: "button", className: "handle", ariaExpanded: false, html: icon("fold") });
  const about = el("div", { className: "about" }, el("div", { className: "title" }, name), note);
  const head = el("div", { className: "head-line", act: toggle });
  const said = el("div", {});
  const body = el("div", { className: "inside" });
  const remove = push("Remove", async () => {
    const { confirm, title } = record.now;
    if (await question({ title: confirm || `Remove ${title}?`, button: "Remove", danger: true })) rearrange(row, id);
  }, "slim");
  const up = small("up", "Move up", () => move(-1));
  const down = small("fold", "Move down", () => move(1));
  const foot = el("div", { className: "foot" }, up, down, remove);
  const node = el("div", { className: "record" }, head, said, body);
  const move = by => {
    const to = record.at + by;
    if (to >= 0 && to < list.children.length) rearrange(row, id, to);
  };
  grip.keys = event => {
    const by = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (by) move(by);
    return Boolean(by);
  };
  grip.grab = event => dragRecord(row, id, node, list, event);
  record.node = node;
  record.show = (now, at, count) => {
    Object.assign(record, { now, at });
    const open = panel.opened.has(key);
    const main = now.items.find(i => i.id === now.on);
    const others = now.items.filter(i => i !== main);
    if (main) drawRow(main);
    const mine = main && panel.rows.get(main.id);
    const movable = row.item.movable && count > 1;
    say(name, now.title);
    say(note, now.note);
    grip.hidden = !movable;
    up.hidden = down.hidden = !movable;
    up.disabled = at === 0;
    down.disabled = at === count - 1;
    remove.hidden = !now.removable;
    handle.hidden = !others.length && !now.removable && !movable;
    handle.ariaExpanded = open;
    handle.ariaLabel = `${now.title}: ${open ? "close" : "open"}`;
    node.classList.toggle("open", open);
    node.classList.toggle("off", main?.value === false);
    // The main switch stands in the first line, also while the record is closed.
    arrange(head, [grip, about, ...(mine ? [mine.control.side] : []), handle]);
    arrange(said, mine ? [mine.warning, mine.error] : []);
    body.hidden = !open;
    if (open) arrange(body, [...(mine ? [mine.note] : []), ...others.map(item => drawRow(item)), foot]);
    foot.hidden = !now.removable && !movable;
  };
  return record;
};
/** Moves a record with the pointer. The others make room, and only the final place is sent. */
const dragRecord = (row, id, node, list, event) => {
  const nodes = [...list.children];
  const from = nodes.indexOf(node);
  const boxes = nodes.map(n => n.getBoundingClientRect());
  const step = boxes[from].height + (nodes.length > 1 ? boxes[1].top - boxes[0].bottom : 0);
  const start = event.clientY + panel.sheet.scrollTop;
  let y = event.clientY;
  let to = from;
  const place = () => {
    const by = y + panel.sheet.scrollTop - start;
    const middle = boxes[from].top + boxes[from].height / 2 + by;
    to = boxes.filter((b, i) => i !== from && (i < from ? b.top + b.height / 2 <= middle : b.top + b.height / 2 < middle)).length;
    nodes.forEach((n, i) => {
      const aside = i === from ? by : i > from && i <= to ? -step : i < from && i >= to ? step : 0;
      n.style.transform = aside ? `translateY(${aside}px)` : "";
    });
  };
  const roll = window.setInterval(() => {
    const r = panel.sheet.getBoundingClientRect();
    const by = y < r.top + 40 ? -12 : y > r.bottom - 40 ? 12 : 0;
    if (!by) return;
    panel.sheet.scrollTop += by;
    place();
  }, 16);
  const end = () => {
    window.clearInterval(roll);
    list.classList.remove("sorting");
    node.classList.remove("lifted");
    for (const n of nodes) n.style.transform = "";
    row.held = false;
  };
  row.held = true;
  list.classList.add("sorting");
  node.classList.add("lifted");
  return {
    move: e => { y = e.clientY; place(); },
    drop: () => {
      end();
      if (to !== from) rearrange(row, id, to);
    },
    cancel: end,
  };
};

// Buttons, and what they ask first.

const doIt = async row => {
  const { item } = row;
  if (row.waits) return;
  if (item.confirm && !await question({ title: item.confirm, button: item.button })) return;
  if (!item.ask) return add(row, item.request);
  question({ ...item.ask, button: item.button, field: true, go: async value => {
    await add(row, { ...item.request, value });
    // The question tells it, so the row does not have to.
    const { trouble } = row;
    row.trouble = "";
    showRow(row, row.item);
    return trouble;
  } });
};
/** Sends what a button is for. A record that is there with the answer opens, to be filled in. What takes longer appears in its time. */
const add = async (row, what) => {
  const { adds } = row;
  if (adds) adds.adding = true;
  await send(row, what);
  if (!adds) return;
  adds.adding = false;
  adds.added?.scrollIntoView({ block: "start" });
  adds.added = null;
};
/** Asks something in the middle of the panel. Gives true, or false. With a field, `go` gets the text, and the question stays until that worked. */
const question = ({ title, value = "", placeholder, button, field, go, danger }) => new Promise(done => {
  panel.answer?.(false);
  const before = above.root.activeElement;
  const entry = field && makeField({ placeholder });
  const end = answer => {
    panel.answer = null;
    panel.ask.hidden = true;
    panel.ask.replaceChildren();
    if (byKeys && before?.isConnected) before.focus({ preventScroll: true });
    done(answer);
  };
  const error = el("p", { className: "error", role: "alert", hidden: true });
  const yes = push(button, async () => {
    if (!entry) return end(true);
    yes.classList.add("busy");
    const trouble = await go(entry.input.value.trim());
    yes.classList.remove("busy");
    if (panel.answer !== end) return;
    if (!trouble) return end(true);
    say(error, trouble);
    entry.input.focus();
  }, danger ? "main danger" : "main");
  if (entry) {
    entry.show(value);
    entry.input.ariaLabel = title;
    entry.input.keys = event => event.key === "Enter" && !event.isComposing && (yes.act(), true);
  }
  panel.answer = end;
  panel.ask.replaceChildren(el("div", { className: "question", role: "alertdialog", ariaLabel: title },
    el("h3", { textContent: title }), entry?.node, error, el("div", { className: "answers" }, push("Cancel", () => end(false)), yes)));
  panel.ask.hidden = false;
  (entry?.input || yes).focus();
  entry?.input.select();
});

// The panel itself: all pages, and inside of one.

panel.back = small("back", "Back", () => openPage(""), "round");
panel.title = el("h2", {});
panel.sheet = el("div", { className: "sheet" });
panel.jobs = el("div", { className: "jobs", role: "status" });
panel.ask = el("div", { className: "ask", hidden: true });
panel.node = el("aside", { className: "settings", role: "dialog", ariaLabel: "Settings", tabIndex: -1 },
  el("header", {}, panel.back, panel.title, push("Close", () => panel.close())), panel.sheet, panel.jobs, panel.ask);
above.layer.append(panel.node);

panel.notices = el("div", { className: "notices" });
panel.pages = el("nav", { className: "pages" });
panel.none = el("p", { className: "none" });
panel.finder = makeFinder("Find a setting", () => drawPanel());
panel.finder.input.keys = event => event.key === "Enter" && (panel.pages.firstChild?.act(), true);

panel.close = () => {
  leavePage();
  stopListening();
  panel.answer?.(false);
  closeDock(panel);
};
const openPanel = () => {
  if (panel.open) return;
  openDock(panel);
  refresh();
  drawPanel();
  // From here the keyboard finds its way in, and Nuvio's own keys keep working.
  if (byKeys) panel.node.focus({ preventScroll: true });
};

const makeGroup = () => {
  const title = el("h3", {});
  const note = el("p", { className: "note" });
  const card = el("div", { className: "card" });
  const node = el("section", { className: "group" }, title, note, card);
  return { node, show: group => {
    // One title is enough for the same thing. A list has the one of its group, and anything else its own.
    const alone = group.items.length === 1;
    const untitled = item => item.kind === "records" && Boolean(group.title) && (alone || item.title === group.title);
    say(title, alone && group.items[0].title === group.title && !untitled(group.items[0]) ? "" : group.title);
    say(note, group.note);
    arrange(card, group.items.map(item => drawRow(item, untitled(item))));
  } };
};
const makePage = ({ icon: name, title, note, open }) => el("button", { type: "button", className: "page", act: () => openPage(...open) },
  name && el("span", { className: "sign", html: icon(name) }),
  el("span", { className: "about" }, el("span", { className: "name", textContent: title }), note && el("span", { className: "note", textContent: note })),
  el("span", { className: "next", html: icon("next") }));

/** Settings with these words in them. Those with the words in their name come first. */
const findSettings = words => {
  const found = [];
  for (const page of panel.about.pages) if (!page.elsewhere) for (const group of page.groups) for (const item of group.items) {
    const place = group.title && ![page.title, item.title].includes(group.title) ? `${page.title} › ${group.title}` : page.title;
    const choices = (item.choices || []).slice(0, 12).map(c => c.title).join(" ");
    if (matches(`${item.title} ${item.note || ""} ${choices} ${place}`, words)) found.push({ icon: page.icon, title: item.title || group.title || page.title, note: place, open: [page.id, item.id], first: matches(item.title, words) });
    for (const record of item.records || []) if (matches(record.title, words)) found.push({ icon: page.icon, title: record.title, note: place, open: [page.id, item.id], first: true });
  }
  return [...found.filter(f => f.first), ...found.filter(f => !f.first)].slice(0, 60);
};

const drawPanel = () => {
  if (!panel.open) return;
  const { about, sheet } = panel;
  const page = about?.pages.find(p => p.id === panel.page);
  // What is in sight stays where it is, whatever appears or goes above it.
  const top = sheet.getBoundingClientRect().top;
  const held = sheet.contains(above.root.activeElement) && reachable(sheet).indexOf(above.root.activeElement);
  const still = sheet.scrollTop > 0 && [...sheet.querySelectorAll(".setting, .page")].find(node => node.getBoundingClientRect().bottom > top);
  const before = still && still.getBoundingClientRect().top;
  panel.stamp++;
  panel.back.hidden = !page;
  say(panel.title, page ? page.title : "Settings");
  panel.title.classList.toggle("long", panel.title.textContent.length > 20);
  refill(panel.notices, about?.notices || [], n => el("p", { className: `notice-card ${n.level}` }, el("span", { html: icon(n.level === "info" ? "check" : "warning") }), n.text));
  refill(panel.jobs, (about?.jobs || []).map(({ id, title }) => ({ id, title })), job => el("div", { className: "job" }, el("span", { textContent: job.title }), el("div", { className: "progress" }, el("i"))));
  (about?.jobs || []).forEach(({ progress }, i) => {
    const line = panel.jobs.children[i].querySelector(".progress");
    line.classList.toggle("unknown", typeof progress !== "number");
    line.firstChild.style.width = typeof progress === "number" ? `${Math.round(progress * 100)}%` : "";
  });
  if (page) {
    arrange(sheet, [panel.notices, ...page.groups.map((group, i) => {
      const key = group.id || i;
      if (!panel.groups.has(key)) panel.groups.set(key, makeGroup());
      panel.groups.get(key).show(group);
      return panel.groups.get(key).node;
    })]);
    for (const [id, row] of panel.rows) if (row.drawn !== panel.stamp) panel.rows.delete(id);
  } else {
    const words = panel.finder.input.value.trim();
    const pages = !about ? [] : words ? findSettings(words) : about.pages.filter(p => !p.elsewhere).map(p => ({ icon: p.icon, title: p.title, note: p.note, open: [p.id] }));
    refill(panel.pages, pages, makePage);
    say(panel.none, about ? words && !pages.length && "Nothing found" : panel.trouble);
    arrange(sheet, [panel.notices, ...(about ? [panel.finder.node] : []), panel.pages, panel.none]);
  }
  if (still?.isConnected) sheet.scrollTop += still.getBoundingClientRect().top - before;
  // What had the keyboard is gone, so what stands there now gets it.
  if (typeof held === "number" && !sheet.contains(above.root.activeElement)) (reachable(sheet)[Math.max(held, 0)] || panel.node).focus({ preventScroll: true });
};

/** Keeps what was typed or moved last, before the page goes away. */
const leavePage = () => {
  if (popup.sample) closePopup();
  panel.drag?.drop?.();
  panel.drag = null;
  above.root.activeElement?.field?.keep();
  for (const row of panel.rows.values()) row.settle();
};
/** Opens a page, or all of them with "". With a setting, it goes there. */
const openPage = (id, setting) => {
  const from = panel.page;
  leavePage();
  stopListening();
  panel.places.set(from, panel.sheet.scrollTop);
  panel.page = id;
  panel.rows.clear();
  panel.groups.clear();
  panel.unfolded = null;
  panel.sheet.classList.remove("forward", "backward");
  arrange(panel.sheet, []);
  drawPanel();
  panel.sheet.scrollTop = id ? 0 : panel.places.get("") || 0;
  void panel.sheet.offsetWidth;
  panel.sheet.classList.add(id ? "forward" : "backward");
  const goal = setting ? panel.rows.get(setting) : null;
  if (goal) {
    goal.node.scrollIntoView({ block: "center" });
    goal.node.classList.add("found");
  }
  showSample();
  if (!byKeys) return panel.node.contains(above.root.activeElement) && panel.node.focus({ preventScroll: true });
  const at = panel.about.pages.findIndex(p => p.id === from);
  const next = id ? reachable(goal?.node || panel.sheet)[0] : panel.finder.input.value ? panel.finder.input : panel.pages.children[at];
  (next || panel.node).focus({ preventScroll: !goal });
};
/** Opens the panel at one setting. */
const openSetting = async (page, setting) => {
  openPanel();
  await refresh();
  if (panel.about) openPage(page, setting);
};
/** One step out: of what is open inside of a page, of the page, and of the settings. */
const goOut = () => {
  const field = above.root.activeElement?.field;
  if (panel.answer) return panel.answer(false);
  if (panel.drag) {
    panel.drag.cancel?.();
    panel.drag = null;
    return;
  }
  if (panel.unfolded) return unfold(panel.unfolded, false);
  if (field && field.input.value !== field.saved) {
    const row = field.input.closest(".setting")?.row;
    field.undo();
    if (row) { row.trouble = ""; showRow(row, row.item); }
    return;
  }
  if (!panel.page && panel.finder.input.value) {
    panel.finder.input.value = "";
    return drawPanel();
  }
  if (panel.page) return openPage("");
  panel.close();
};

/** What the keyboard can reach, in order. */
const reachable = (inside = panel.answer ? panel.ask : panel.node) => [...inside.querySelectorAll("button, input, textarea, [tabindex='0']")]
  .filter(node => node.tabIndex >= 0 && !node.disabled && !node.closest("[inert]") && node.getClientRects().length);
const step = by => {
  const all = reachable();
  const at = all.indexOf(above.root.activeElement);
  const next = all[at < 0 ? (by > 0 ? 0 : all.length - 1) : (at + by + all.length) % all.length];
  next?.focus();
  next?.closest(".setting, .page")?.scrollIntoView({ block: "nearest" });
  next?.select?.();
};
/** The nearest thing around an element that has something to do. */
const nearest = (node, what) => {
  for (; node && node !== panel.node; node = node.parentElement) if (node[what]) return node;
  return null;
};

/** A key while the keyboard is in the panel. Gives whether it did something. */
const pressInPanel = event => {
  const target = event.composedPath()[0];
  if (nearest(target, "keys")?.keys(event)) return true;
  const plain = !event.ctrlKey && !event.altKey && !event.metaKey;
  const text = isField(target);
  if (!plain) return false;
  if (event.key === "Tab") step(event.shiftKey ? -1 : 1);
  else if (event.key === "ArrowDown" && target.tagName !== "TEXTAREA") step(1);
  else if (event.key === "ArrowUp" && target.tagName !== "TEXTAREA") step(-1);
  else if (!text && target !== panel.node && ["Enter", " "].includes(event.key)) event.repeat || nearest(target, "act")?.act();
  else if (!text && ["PageDown", "PageUp"].includes(event.key)) panel.sheet.scrollBy(0, panel.sheet.clientHeight * (event.key === "PageDown" ? 0.8 : -0.8));
  else return false;
  return true;
};

// ---- What buttons and keys do ----

/** What the newest popup shows. */
const view = () => (popup.open ? newest().views.at(-1) : undefined);
const change = (() => {
  // Shown at once, written to the settings file when the key is released.
  let timer = 0;
  return (slot, key, value) => {
    config.subtitle[slot][key] = clamp(value, key === "size" ? 0.01 : 0, key === "size" ? 0.3 : 0.9);
    subs[slot].placed = null;
    layout();
    window.clearTimeout(timer);
    timer = window.setTimeout(() => tell("set", { setting: `subtitle.${slot}.${key}`, value: config.subtitle[slot][key] }), 500);
  };
})();
/** Keys for size and place act on the subtitle under the pointer, otherwise on the first. */
const aimed = () => (isOver(subs.secondary) ? "secondary" : "primary");
const move = up => {
  const slot = aimed();
  const away = (config.subtitle[slot].position === "top") !== up;
  change(slot, "offset", config.subtitle[slot].offset + (away ? 0.01 : -0.01));
};
const flip = (setting, on) => tell("set", { setting, value: !on });

const run = {
  "add-card": () => (view() ? addCard(view(), view().current) : toast("Point at a word first")),
  "next-word": () => view() && select(view(), view().current + 1),
  "previous-word": () => view() && select(view(), view().current - 1),
  "play-audio": () => view() && play(view(), view().current),
  "search": openSearch,
  "subtitle-list": () => (list.open ? closeList() : openList()),
  "find": openFind,
  "find-next": () => findNext(1),
  "find-previous": () => findNext(-1),
  "copy-selected": copyPicked,
  "copy-line": () => {
    const text = selectedText() || subs[tracks.learned].text;
    if (text) tell("copy", { text }).then(() => toast("Copied"));
  },
  "previous-line": () => tell("step", { by: -1 }),
  "next-line": () => tell("step", { by: 1 }),
  "replay-line": () => tell("replay"),
  "toggle-pause-at-end": () => {
    const on = config.subtitle["pause-at-end"];
    flip("subtitle.pause-at-end", on);
    toast(on ? "Lines play without pausing" : "Pauses after every line");
  },
  "toggle-subtitles": () => tell("hide", { slot: "primary" }),
  "toggle-secondary": () => tell("hide", { slot: "secondary" }),
  "choose-secondary": () => openSubtitleMenu(originX() + width() / 2 - 140, height() * 0.2),
  "swap-subtitles": () => tell("swap"),
  "smaller-text": () => change(aimed(), "size", config.subtitle[aimed()].size / 1.06),
  "larger-text": () => change(aimed(), "size", config.subtitle[aimed()].size * 1.06),
  "move-up": () => move(true),
  "move-down": () => move(false),
  "furigana": () => flip(`subtitle.${tracks.learned}.furigana`, config.subtitle[tracks.learned].furigana),
  "hide-controls": () => { document.documentElement.classList.toggle("study-bare"); layout(); },
  "ocr": openSnip,
  "next-anki-profile": () => ask("profile").then(name => { toast(`Anki profile: ${name}`); if (view()) checkCards(view()); }, error => toast(error.message, "error")),
  "open-config": () => (panel.open ? panel.close() : openPanel()),
};

/** The entry of the popup that an element belongs to. */
const entryOf = node => viewOf(node).entries.indexOf(node.closest(".entry"));
const press = {
  "back": node => goBack(popupOf(node)),
  "close": node => (popupOf(node) === popup ? closePopup() : closeInner(levels()[levels().indexOf(popupOf(node)) - 1])),
  "add": node => addCard(viewOf(node), entryOf(node)),
  "audio": node => play(viewOf(node), entryOf(node)),
  "kana": node => {
    const i = entryOf(node);
    const own = viewOf(node);
    if (!own.kana.delete(i)) own.kana.add(i);
    drawButtons(own, i);
  },
  "fold": node => node.closest(".definition").classList.toggle("folded"),
  "starter": () => { closePopup(); tell("starter"); },
  "repair": node => { node.closest(".toast").remove(); copyPrompt(); },
  "folder": () => tell("folder"),
  "list-close": closeList,
  "tab": node => { list.slot = node.dataset.slot; list.chosen = true; list.picked.clear(); list.anchor = null; loadList(); },
  "copy-picked": copyPicked,
  "clear-picked": () => { list.picked.clear(); drawPicked(); },
  "find-next": () => findNext(1),
  "find-previous": () => findNext(-1),
};

// ---- Pointer ----

const inWindows = event => event.composedPath().includes(above.host);
const inPanel = event => event.composedPath().includes(panel.node);
/** Whether the last thing somebody did was with the keyboard. */
let byKeys = false;
/** Nuvio's own buttons and panels lie over the subtitles. */
const onControls = event => Boolean(event.target.closest?.("button, input, textarea, select, a, .action-row, .time-row, .modal-layer, .opening-overlay"));
const overSubtitle = event => !inWindows(event) && !onControls(event) && config && !nuvio.classList.contains("pip-mode") && Object.values(subs).find(s => s.node.classList.contains("shown") && within(s.node.getBoundingClientRect(), event.clientX, event.clientY));

const follows = event => {
  Object.assign(pointer, { shift: event.shiftKey, ctrl: event.ctrlKey, alt: event.altKey, super: event.metaKey });
};

let cursorShown = 0;
let cursorTimer = 0;
/** Nuvio on Linux hides the pointer with its controls, and does not see it move over our windows. */
const keepCursor = () => {
  if (platform !== "linux") return;
  const now = performance.now();
  if (now - cursorShown > 400) {
    cursorShown = now;
    tellNuvio("studyCursor");
  }
  window.clearTimeout(cursorTimer);
  cursorTimer = window.setTimeout(function hide() {
    if (controlsShown()) return;
    if (popup.open || menu.open || list.open || paused) { cursorTimer = window.setTimeout(hide, 2000); return; }
    tellNuvio("hideChrome");
  }, 3000);
};

window.addEventListener("pointermove", event => {
  follows(event);
  const was = pointer.inside && [pointer.x, pointer.y];
  Object.assign(pointer, { x: event.clientX, y: event.clientY, inside: true });
  if (!config) return;
  if (panel.drag) {
    event.stopImmediatePropagation();
    // The button may have been released outside of the window.
    return event.buttons ? panel.drag.move(event) : dropInPanel();
  }
  const mine = inWindows(event);
  if (mine) {
    event.stopImmediatePropagation();
    keepCursor();
    if (snip.open) return dragSnip(event);
  }
  if (!was || was[0] !== pointer.x || was[1] !== pointer.y) {
    layout();
    hoverPause();
    if (!event.buttons) letGo();
    consider(event.buttons ? null : spotAt(event.clientX, event.clientY, mine, !mine && onControls(event)));
  }
}, true);

const leave = () => {
  if (!pointer.inside) return;
  pointer.inside = false;
  consider(null);
  hoverPause();
  letGo();
  layout();
};
document.documentElement.addEventListener("pointerleave", leave);
window.addEventListener("pointerout", event => { if (!event.relatedTarget) leave(); }, true);

let wasOver = false;
const hoverPause = () => {
  const over = Object.values(subs).some(isOver);
  if (over === wasOver) return;
  wasOver = over;
  if (waitsAtLine() && !paused) {
    pausedByUs = true;
    tell("pause", { value: true });
  } else if (!over && pausedByUs && paused && !popup.open) {
    resume();
  }
};

const setPaused = now => {
  paused = now;
  if (!paused) {
    pausedByUs = false;
    closePopup();
  }
  layout();
  // The pointer may already be on a word.
  if (paused && pointer.inside && !popup.open) {
    rest.key = null;
    consider(spotAt(pointer.x, pointer.y, false, false));
  }
};

const dropInPanel = () => {
  const { drag } = panel;
  panel.drag = null;
  drag?.drop?.();
  catchUp();
};
let clicked = 0;
window.addEventListener("pointerdown", event => {
  byKeys = false;
  follows(event);
  const at = event.composedPath()[0];
  // A click anywhere else keeps what was typed, and ends the wait for a key.
  if (panel.recording && !at.closest?.(".listens")) stopListening();
  const field = above.root.activeElement?.field;
  if (field && !event.composedPath().includes(field.node)) field.input.blur();
  if (inWindows(event)) {
    event.stopImmediatePropagation();
    if (snip.open) { event.preventDefault(); dragSnip(event); }
    if (menu.open && !event.composedPath().includes(menu.node)) closeMenu();
    if (inPanel(event)) {
      if (!isField(at) && !at.closest(".fact .said")) event.preventDefault();
      if (event.button === 0) panel.drag = nearest(at, "grab")?.grab(event) || null;
      return;
    }
    // Buttons do not take the text selection away.
    if (event.composedPath()[0].closest?.("button")) event.preventDefault();
    return;
  }
  if (onOurs(event)) return;
  if (menu.open) {
    closeMenu();
    swallow(event);
  } else if (popup.open && event.button === 0) {
    closePopup();
    swallow(event);
  } else if (overSubtitle(event) && event.button !== 3 && event.button !== 4) {
    event.stopImmediatePropagation();
    if (event.button === 1) event.preventDefault();
  }
}, true);

/** The click that closes something of ours does nothing else. */
let swallowed = false;
const swallow = event => {
  swallowed = true;
  event.stopImmediatePropagation();
  event.preventDefault();
};

// Some systems move the focus with this one.
window.addEventListener("mousedown", event => {
  if (onOurs(event) || (inPanel(event) && !isField(event.composedPath()[0]) && !event.composedPath()[0].closest(".fact .said"))) event.preventDefault();
}, true);

window.addEventListener("pointerup", event => {
  if (panel.drag) {
    event.stopImmediatePropagation();
    panel.dragged = true;
    window.setTimeout(() => { panel.dragged = false; }, 0);
    dropInPanel();
  } else if (inWindows(event)) {
    event.stopImmediatePropagation();
    if (snip.open) dragSnip(event, true);
  } else if (swallowed) {
    event.stopImmediatePropagation();
  }
}, true);

window.addEventListener("click", event => {
  const ours = onOurs(event);
  if (ours) {
    event.stopImmediatePropagation();
    const wasOpen = menu.open;
    closeMenu();
    if (ours === gear) run["open-config"]();
    else if (ours === reader) openSnip();
    else if (ours === logger) wasOpen || openLogMenu();
    else if (!wasOpen) openSubtitleMenu(button.getBoundingClientRect().left, button.getBoundingClientRect().top);
    return;
  }
  if (panel.dragged) return event.stopImmediatePropagation();
  if (inWindows(event)) {
    event.stopImmediatePropagation();
    const target = event.composedPath()[0];
    if (inPanel(event)) return nearest(target, "act")?.act();
    const item = target.closest?.("[data-item]");
    if (item) {
      const chosen = menu.items[Number(item.dataset.item)];
      if (!chosen.stay) closeMenu();
      return chosen.run();
    }
    const link = target.closest?.("a");
    if (link) {
      event.preventDefault();
      if (link.dataset.query) lookUp({ query: link.dataset.query, kanji: link.dataset.kanji, from: popupOf(link), place: link.getClientRects()[0] });
      else if (link.href) tell("link", { url: link.href });
      return;
    }
    const action = target.closest?.("[data-do]");
    if (action) return press[action.dataset.do](action);
    const line = target.closest?.("[data-line]");
    if (line) return pick(Number(line.dataset.line), event);
    const entry = target.closest?.(".entry");
    if (entry && view()) select(viewOf(entry), entryOf(entry), false);
    const spot = config.search.nested === "click" && !selectedText() && spotAt(event.clientX, event.clientY, true, false);
    if (spot?.query) lookUp(spot);
    else if (target.closest?.(".popup")) closeInner(popupOf(target));
    return;
  }
  if (swallowed) {
    swallowed = false;
    event.stopImmediatePropagation();
    event.preventDefault();
    return;
  }
  if (event.button === 0 && overSubtitle(event)) {
    // Like a click on the video, unless it becomes a double click.
    event.stopImmediatePropagation();
    window.clearTimeout(clicked);
    clicked = window.setTimeout(() => tell("pause", { value: !paused }), 240);
  }
}, true);

window.addEventListener("dblclick", event => {
  if (inWindows(event)) return event.stopImmediatePropagation();
  const s = overSubtitle(event);
  if (!s) return;
  event.stopImmediatePropagation();
  window.clearTimeout(clicked);
  if (config.subtitle["double-click-copies"]) tell("copy", { text: s.text }).then(() => toast("Copied"));
}, true);

window.addEventListener("auxclick", event => {
  if (inWindows(event)) return event.stopImmediatePropagation();
  if (event.button !== 1 || !config?.search["middle-click"] || !overSubtitle(event)) return;
  event.stopImmediatePropagation();
  const spot = spotAt(event.clientX, event.clientY, false, false);
  if (spot) lookUp({ ...spot, click: true });
}, true);

window.addEventListener("contextmenu", event => {
  if (onOurs(event)) event.preventDefault();
  if (!inWindows(event)) return;
  event.stopImmediatePropagation();
  event.preventDefault();
  const target = event.composedPath()[0].closest?.("[data-do=add], [data-do=audio]");
  if (target && view()) recordings(viewOf(target), entryOf(target), event.clientX, event.clientY, target.dataset.do === "add");
}, true);

const scrolls = node => node instanceof Element && node.scrollHeight > node.clientHeight && /auto|scroll/.test(getComputedStyle(node).overflowY);
window.addEventListener("wheel", event => {
  if (!inWindows(event)) return;
  event.stopImmediatePropagation();
  // A wheel turns in steps, and on Linux each of them would be a movement of a few jumps (see the end of study.css).
  const { deltaY, wheelDeltaY } = event;
  if (platform !== "linux" || event.ctrlKey || !wheelDeltaY || wheelDeltaY % 120) return;
  const way = event.composedPath();
  const node = way.slice(0, way.indexOf(above.layer)).find(scrolls);
  if (!node) return;
  event.preventDefault();
  node.scrollTop += deltaY;
}, { capture: true, passive: false });

// ---- Keys ----

const KEY_NAMES = {
  comma: ",", period: ".", dot: ".", space: " ", plus: "+", minus: "-", equal: "=", slash: "/", backslash: "\\", semicolon: ";", quote: "'", backquote: "`",
  del: "delete", ins: "insert", esc: "escape", return: "enter", left: "arrowleft", right: "arrowright", up: "arrowup", down: "arrowdown", pgup: "pageup", pgdn: "pagedown", pgdown: "pagedown",
};
const CODES = { Comma: ",", Period: ".", Slash: "/", Backslash: "\\", Semicolon: ";", Quote: "'", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Space: " " };
const combination = (ctrl, alt, shift, meta, key) => `${ctrl ? "c" : ""}${alt ? "a" : ""}${shift ? "s" : ""}${meta ? "m" : ""}:${key}`;

/** A key as it stands in the settings, in the one form that they are compared in. */
const readKey = name => {
  const parts = name.split("+").map(p => p.trim().toLowerCase()).filter(Boolean);
  if (!parts.length) return "";
  const key = parts.pop();
  const has = (...options) => parts.some(p => options.includes(p));
  return combination(has("ctrl", "control"), has("alt", "option"), has("shift"), has("super", "meta", "cmd", "command", "win"), KEY_NAMES[key] || key);
};
const readKeys = settings => {
  const map = new Map();
  const add = (names, action) => {
    for (const name of [names].flat()) if (readKey(name)) map.set(readKey(name), action);
  };
  for (const [name, value] of Object.entries(settings)) {
    if (name === "mpv") for (const key of Object.keys(value)) add(key, () => tell("key", { key }));
    else if (run[name]) add(value, run[name]);
  }
  return map;
};
/** What stands on the key at this place of an English keyboard. */
const placeOf = code => (/^Key[A-Z]$/.test(code) ? code[3].toLowerCase() : /^Digit\d$/.test(code) ? code[5] : CODES[code]);
const actionOf = event => {
  const typed = event.key.toLowerCase();
  const placed = placeOf(event.code);
  const names = [typed];
  // The place of the key, for layouts and input methods that give no plain letter.
  if (placed && !/^[a-z]$/.test(typed)) names.push(placed);
  for (const name of names) {
    const action = keys.get(combination(event.ctrlKey, event.altKey, event.shiftKey, event.metaKey, name));
    if (action) return action;
  }
  return null;
};

/** Names for the settings file, where they are not what the key writes. */
const WRITTEN = { ",": "Comma", " ": "Space", "+": "Plus", ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down" };
const SHOWN = { comma: ",", period: ".", plus: "+", minus: "-", left: "←", right: "→", up: "↑", down: "↓", super: { windows: "Win", macos: "Cmd" }[platform] || "Super" };
/** A pressed combination as it is written to the settings file, or nothing for a key that cannot be one. */
const keyName = event => {
  let { key } = event;
  // Shift and other alphabets write something else with the same key.
  if ([...key].length === 1 ? !/[\p{Script=Latin}\d]/u.test(key) && (event.shiftKey || !/[!-~]/.test(key)) : ["Dead", "Process", "Unidentified"].includes(key)) key = placeOf(event.code) || key;
  if (["Dead", "Process", "Unidentified"].includes(key)) return "";
  const name = WRITTEN[key] || ([...key].length === 1 && key.toUpperCase().length === 1 ? key.toUpperCase() : key);
  return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && "Super", name].filter(Boolean).join("+");
};
/** The same for people: "Ctrl ,", or its parts. */
const shownKey = (name, parts = false) => {
  const all = name.split("+").map(p => p.trim()).filter(Boolean).map(p => SHOWN[p.toLowerCase()] || p[0].toUpperCase() + p.slice(1));
  return parts ? all : all.join(" ");
};

const isField = node => node instanceof HTMLTextAreaElement || (node instanceof HTMLInputElement && ["text", "password"].includes(node.type));
const typing = event => inWindows(event) && isField(event.composedPath()[0]);

const MODIFIERS = { Shift: "shift", Control: "ctrl", Alt: "alt", Meta: "super" };
const modifier = event => {
  const name = MODIFIERS[event.key];
  if (!name || !config) return;
  pointer[name] = event.type === "keydown";
  if (name === config.search.modifier && pointer.inside && !event.repeat) {
    consider(rest.spot, true);
  }
};

/** Keys that did something here. Nuvio does not hear of their release either. */
const taken = new Set();
/** Nuvio puts the keyboard on its player after its own keys. When it was in the panel, it comes back. */
const stayInPanel = event => {
  if (!panel.open || !inPanel(event)) return;
  const held = above.root.activeElement;
  window.setTimeout(() => {
    if (panel.open && document.activeElement === nuvio && held?.isConnected) held.focus({ preventScroll: true });
  });
};

window.addEventListener("keydown", event => {
  if (!config) return;
  byKeys = true;
  taken.delete(event.code);
  const done = () => { taken.add(event.code); event.preventDefault(); event.stopImmediatePropagation(); };
  if (panel.recording) {
    done();
    return hear(event);
  }
  modifier(event);
  if (event.key === "Escape") {
    const open = menu.open ? closeMenu : snip.open ? closeSnip : panel.open && (inPanel(event) || !popup.open || popup.sample) ? goOut : popup.open ? goBack
      : list.open && typing(event) ? () => nuvio.focus({ preventScroll: true }) : list.open ? closeList : null;
    if (open) { done(); open(); }
    return;
  }
  if (panel.open && inPanel(event) && pressInPanel(event)) return done();
  const inField = typing(event);
  if (!inField && event.target.closest?.("input, textarea, [contenteditable='true']") && !event.ctrlKey && !event.altKey) return;
  const action = actionOf(event);
  // Inside our text fields the usual editing keys keep working. Those of the settings only know the key that closes them.
  const editing = inField && (inPanel(event) ? action !== run["open-config"] : event.ctrlKey && /^[acvxz]$/i.test(event.key));
  if (action && !editing && (!inField || event.ctrlKey || event.altKey || event.metaKey || /^F\d+$/.test(event.key))) {
    done();
    action();
    return;
  }
  if (inField) {
    event.stopImmediatePropagation();
    // Only a field with several lines has a use for it.
    if (event.key === "Enter" && event.composedPath()[0].tagName !== "TEXTAREA") {
      event.preventDefault();
      if (event.composedPath()[0] === list.input) findNext(event.shiftKey ? -1 : 1);
    }
    return;
  }
  stayInPanel(event);
}, true);
window.addEventListener("keyup", event => {
  if (!config) return;
  modifier(event);
  if (panel.recording) hear(event);
  if (taken.delete(event.code) || typing(event)) event.stopImmediatePropagation();
  else stayInPanel(event);
}, true);
window.addEventListener("blur", () => Object.assign(pointer, { shift: false, ctrl: false, alt: false, super: false }));

// ---- Nuvio's own state ----

const wrap = (name, before) => {
  const original = window[name];
  window[name] = value => {
    try { before(value); } catch (error) { console.error(error); }
    return original?.(value);
  };
};
let playing = "";
wrap("playerControls", next => {
  const now = { show: String(next.title || ""), episode: String(next.episodeText || "") };
  const key = JSON.stringify(now);
  if (!now.show || key === playing || socket.readyState !== WebSocket.OPEN) return;
  playing = key;
  tell("now", now);
});
wrap("playerUpdate", update => {
  position = Number(update.position) || 0;
  // mpv calls both subtitles selected. Nuvio only knows about the first.
  for (const t of update.subtitleTracks || []) if (tracks.secondary !== null && Number(t.id) === tracks.secondary) t.selected = false;
  follow(false);
});

connect();
})();
