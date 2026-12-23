// Runs inside Nuvio's player page: draws the subtitles, the dictionary popup and the subtitle list.
// Everything it shows comes from nuvio-memento through a socket on this computer.
(() => {
"use strict";

const { base, platform, css } = window.nuvioMemento;
const nuvio = document.getElementById("playerRoot");
if (!nuvio) return;

// ---- Helpers ----

const el = (tag, props = {}, ...children) => {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === "html") node.innerHTML = value;
    else if (key === "data") Object.assign(node.dataset, value);
    else if (key in node) node[key] = value;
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
};
const icon = name => `<svg viewBox="0 0 24 24" style="fill:none;stroke:currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`;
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
    for (const { reject } of waiting.values()) reject(new Error("nuvio-memento is not running"));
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
  if (socket.readyState !== WebSocket.OPEN) return reject(new Error("nuvio-memento is not running"));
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
    case "config":
      applyConfig(message.config);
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
      if (list.open) loadList();
      break;
    case "picture-taken":
      showOnlyVideo(false);
      toast("Reading the text…");
      break;
    case "closed":
      setLine("primary", "");
      setLine("secondary", "");
      closePopup();
      break;
    case "toast":
      toast(message.text, message.level, message.button);
      break;
  }
};

// ---- The two layers: subtitles below Nuvio's controls, everything else above them ----

const makeLayer = name => {
  const host = el("div", { id: `nuvio-memento-${name}` });
  host.style.cssText = "position:fixed;inset:0;pointer-events:none;margin:0;";
  const root = host.attachShadow({ mode: "open" });
  const style = el("style");
  const layer = el("div", { className: `layer ${name}` });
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
    for (const type of ["scroll", "load", "transitionrun", "transitionend", "animationiteration", "selectstart"]) root.addEventListener(type, mark, true);
  }
  document.addEventListener("selectionchange", mark);
}

// ---- State ----

let config = null;
let keys = new Map();
let paused = false;
let visible = true;
let hidden = [false, false];
let tracks = { tracks: [], addons: [], primary: null, secondary: null, auto: true };
let position = 0;
let pausedByUs = false;
const pointer = { x: -1, y: -1, inside: false, shift: false, ctrl: false, alt: false, super: false };

const width = () => window.innerWidth - (list.open ? list.width : 0);
const originX = () => (list.open && config["subtitle-list"].side === "left" ? list.width : 0);
const height = () => window.innerHeight;
const controlsShown = () => !nuvio.classList.contains("chrome-hidden") && !nuvio.classList.contains("info-open") && !document.documentElement.classList.contains("nuvio-memento-bare");

const FONTS = '"Noto Sans CJK JP","Noto Sans JP","Source Han Sans JP","Hiragino Sans","Hiragino Kaku Gothic ProN","Yu Gothic UI","Yu Gothic","Meiryo",sans-serif';
const fontList = name => (name ? `"${name.replace(/["\\]/g, "")}",${FONTS}` : FONTS);

const applyConfig = next => {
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
  below.style.textContent = css;
  above.style.textContent = `${css}\n${config.styles}\n${config["custom-css"]}`;
  outside.textContent = `
    ${config.player["hide-pause-screen"] ? ".pause-metadata-overlay{display:none!important}" : ""}
    .nuvio-memento-snip #nuvio-memento-subtitles{opacity:0!important}
    :is(.nuvio-memento-bare,.nuvio-memento-snip) .player :is(.top-gradient,.bottom-gradient,.metadata,.header-actions,.center-controls,.progress){opacity:0!important;pointer-events:none!important}
    .nuvio-memento-quiet .player :is(.bottom-gradient,.metadata,.center-controls,.progress){opacity:0!important;pointer-events:none!important}
    .nuvio-memento-docked .player{width:calc(100% - var(--nuvio-memento-dock))!important;margin-left:var(--nuvio-memento-left)!important}`;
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
  placeButton();
  if (list.open) sizeList();
  layout();
};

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
  if (popup.origin?.slot === slot) closePopup();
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
  for (const [text, reading] of (wanted && s.ruby) || [[s.text, ""]]) {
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
  const track = tracks.tracks.find(t => t.id === (s.slot === "primary" ? tracks.primary : tracks.secondary));
  s.node.lang = track?.language || (s.slot === "primary" ? "ja" : "");
  mark(s, s.hits);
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
  if (!c.enabled || !visible || !s.text || hidden[s.slot === "primary" ? 0 : 1]) return false;
  if (s.slot === "secondary" && !c.secondary.enabled) return false;
  if (holds(s)) return true;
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
        let distance = Math.max(c.offset * height(), edge);
        s.node.style[side === "top" ? "bottom" : "top"] = "auto";
        if (side === "bottom") {
          s.node.style.bottom = `${distance}px`;
          const limit = height() - controlsTop(s.node.getBoundingClientRect()) + 14;
          if (limit > distance && controlsShown()) distance = limit;
        }
        s.node.style[side] = `${distance}px`;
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
  document.documentElement.classList.toggle("nuvio-memento-quiet", covered);
  keepDrawing();
};
new MutationObserver(() => { layout(); placeButton(); }).observe(nuvio, { attributes: true, attributeFilter: ["class"] });
window.addEventListener("resize", () => { closePopup(); if (list.open) sizeList(); layout(); });

// Nuvio on Linux stops drawing the page during playback when its controls are hidden.
// A keyboard message keeps it drawn for almost two seconds and changes nothing else.
let lastKept = 0;
const showsSomething = () => Object.values(subs).some(s => s.node.classList.contains("shown")) || list.open || popup.open || toasts.childElementCount > 0 || menu.open;
const keepDrawing = () => {
  if (platform !== "linux" || !showsSomething()) return;
  const now = performance.now();
  if (now - lastKept < 700) return;
  lastKept = now;
  tellNuvio("keyboardMemento");
};
window.setInterval(keepDrawing, 1200);

// ---- Looking words up ----

/** The character of a subtitle under the pointer. */
const characterAt = (s, x, y) => {
  if (!s.node.classList.contains("shown") || !within(s.node.getBoundingClientRect(), x, y)) return -1;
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
const textFrom = ({ node, at }) => {
  const block = node.parentElement.closest("li, td, th, .gloss, .expression, .reading, .kanji-info") || node.parentElement;
  const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT);
  walker.currentNode = node;
  let text = node.data.slice(at);
  while (text.length < config.search["max-length"] && walker.nextNode()) {
    if (!walker.currentNode.parentElement.closest("rt, rp")) text += walker.currentNode.data;
  }
  return text.trim();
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
    return found && { key: `popup:${popup.views.length}:${textFrom(found)}`, query: textFrom(found) };
  }
  if (covered) return null;
  for (const s of Object.values(subs)) {
    if (s.slot === "secondary" && !config.search.secondary) continue;
    const index = characterAt(s, x, y);
    if (index >= 0) return { key: `${s.slot}:${index}:${s.text}`, slot: s.slot, index };
  }
  return null;
};

const allowed = spot => {
  const c = config.search;
  if (spot.query !== undefined) return c.nested === "hover" || (c.nested === "modifier" && modifierHeld());
  if (spot.source) return c.method === "hover" || modifierHeld();
  if (!paused && !c["while-playing"]) return false;
  return c.method === "hover" || modifierHeld();
};

const rest = { key: null, timer: 0, spot: null };
/** Starts a lookup once the pointer has rested on the same character. */
const consider = (spot, now = false) => {
  const key = spot && allowed(spot) ? spot.key : null;
  rest.spot = spot;
  if (key === rest.key) return;
  rest.key = key;
  window.clearTimeout(rest.timer);
  if (key) rest.timer = window.setTimeout(() => lookUp(spot), now ? 0 : config.search.delay);
};

let latest = 0;
const lookUp = async spot => {
  const ticket = ++latest;
  const request = spot.query !== undefined ? { query: spot.query }
    : spot.source ? { text: popup.source.text, index: spot.index, slot: "primary" }
    : { text: subs[spot.slot].text, index: spot.index, slot: spot.slot };
  let data;
  try {
    data = await ask("search", request);
  } catch (error) {
    toast(error.message, "error");
    return;
  }
  if (ticket !== latest || (spot.slot && request.text !== subs[spot.slot].text)) return;
  if (!data.terms.length && !data.kanji) {
    if (!config.dictionaries && !spot.query) openHelp(spot);
    return;
  }
  if (spot.query !== undefined) return pushView(data, spot.kanji);
  if (spot.source) {
    popup.source.mark(spot.index, data.terms[0]?.length || 1);
    return replaceView(data);
  }
  if (!paused) {
    pausedByUs = true;
    tell("pause", { value: true });
  }
  openPopup(data, spot);
};

/** The characters from `index` on that a word covers. Line breaks inside it do not count. */
const covered = (chars, index, length) => {
  const out = [];
  for (let i = index; i < chars.length && length > 0; i++) if (chars[i]) { out.push(i); length--; }
  return out;
};

// ---- Popup ----

const popup = {
  open: false, origin: null, source: null, views: [],
  bar: el("div", { className: "bar" }),
  body: el("div", { className: "body" }),
};
popup.node = el("section", { className: "popup" }, popup.bar, popup.body);
above.layer.append(popup.node);

const openPopup = (data, spot) => {
  const s = subs[spot.slot];
  start();
  mark(s, covered(s.chars, spot.index, data.terms[0]?.length || 1));
  popup.origin = { slot: spot.slot, x: pointer.x, anchor: s.node.getBoundingClientRect() };
  replaceView(data);
};
const start = () => {
  closeMenu();
  for (const s of Object.values(subs)) mark(s, []);
  popup.origin = null;
  popup.source = null;
  popup.open = true;
  popup.input = null;
  popup.views = [];
  popup.node.classList.add("open");
};

const closePopup = () => {
  window.clearTimeout(rest.timer);
  if (!popup.open) return;
  latest++;
  rest.key = null;
  popup.open = false;
  popup.origin = null;
  popup.source = null;
  popup.input = null;
  popup.views = [];
  popup.node.classList.remove("open");
  popup.body.replaceChildren();
  for (const s of Object.values(subs)) mark(s, []);
  nuvio.focus({ preventScroll: true });
  if (pausedByUs && paused && !Object.values(subs).some(isOver)) resume();
  layout();
};
const resume = () => {
  pausedByUs = false;
  tell("pause", { value: false });
};

const replaceView = data => {
  popup.views = [makeView(data)];
  showView();
};
const pushView = (data, kanjiFirst) => {
  const now = popup.views.at(-1);
  if (now) now.scroll = popup.body.scrollTop;
  popup.views.push(makeView(data, kanjiFirst));
  if (popup.views.length > 50) popup.views.shift();
  showView();
};
const goBack = () => {
  if (popup.views.length < 2) return closePopup();
  popup.views.pop();
  rest.key = null;
  showView();
};

const showView = () => {
  const view = popup.views.at(-1);
  popup.body.replaceChildren(...(view ? [view.node] : []));
  popup.body.scrollTop = view?.scroll || 0;
  drawBar();
  placePopup();
  layout();
};

const drawBar = () => {
  const deep = popup.views.length > 1;
  const parts = [];
  if (deep) parts.push(tool("back", "back", "Back"));
  if (popup.input) parts.push(popup.input);
  else if (popup.source) parts.push(popup.source.node);
  else if (deep) parts.push(el("span", { className: "crumb", lang: "ja", textContent: popup.views.map(v => v.name).join(" › ") }));
  popup.bar.classList.toggle("open", parts.length > 0);
  if (parts.length) {
    parts.push(tool("close", "close", "Close"));
    popup.bar.replaceChildren(...parts);
  }
};

const placePopup = () => {
  const { style } = popup.node;
  const gap = 8;
  const w = Math.min(config.popup.width, width() - gap * 2);
  style.width = `${w}px`;
  if (!popup.origin) {
    // Typed words and text from the picture: in the middle, near the top.
    const top = Math.round(height() * 0.08);
    Object.assign(style, { left: `${originX() + (width() - w) / 2}px`, top: `${top}px`, bottom: "auto", maxHeight: `${height() - top - gap}px` });
    popup.body.style.maxHeight = `${Math.min(config.popup.height, height() - top - 60)}px`;
    return;
  }
  const { x, anchor } = popup.origin;
  const room = { over: anchor.top - gap * 2, under: height() - anchor.bottom - gap * 2 };
  const over = room.over >= config.popup.height || room.over >= room.under;
  const h = Math.min(config.popup.height, over ? room.over : room.under);
  Object.assign(style, {
    left: `${clamp(x - w / 2, originX() + gap, originX() + width() - w - gap)}px`,
    top: over ? "auto" : `${anchor.bottom + gap}px`,
    bottom: over ? `${height() - anchor.top + gap}px` : "auto",
    maxHeight: `${h}px`,
  });
  popup.body.style.maxHeight = "";
};

const openHelp = spot => {
  const node = el("div", { className: "view help" },
    el("p", { textContent: "There are no dictionaries yet." }),
    el("p", { textContent: "Get JMdict (words) and KANJIDIC (kanji) now, or put your own Yomitan .zip files in the dictionaries folder." }),
    el("div", { className: "buttons" },
      el("button", { type: "button", className: "button", textContent: "Get JMdict and KANJIDIC", data: { do: "starter" } }),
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

const makeView = (data, kanjiFirst) => {
  const view = {
    data, scroll: 0, current: 0, can: null, kana: new Set(),
    name: data.terms[0]?.expression || data.kanji?.character || "",
    entries: [],
  };
  const { terms, kanji } = data;
  view.entries = terms.map((term, i) => makeEntry(view, term, i));
  if (kanji) view.entries.push(makeKanji(view, kanji));
  view.notice = el("p", { className: "notice" });
  const kanjiAt = kanji ? view.entries.length - 1 : -1;
  view.node = el("div", { className: "view" }, view.notice, kanjiFirst && kanji ? [view.entries[kanjiAt], view.entries.slice(0, -1)] : view.entries);
  select(view, kanjiFirst && kanji ? kanjiAt : 0, false);
  if (config.anki.enabled) checkCards(view);
  if (config.popup["auto-play-audio"] && terms.length) play(view, 0, true);
  return view;
};

const makeEntry = (view, term, i) => {
  const p = config.popup;
  const same = !term.reading || term.reading === term.expression;
  const chips = [];
  if (p["show-tags"]) for (const t of term.tags) chips.push(chip("tag", t.notes, t.name));
  if (p["show-frequencies"]) {
    const by = new Map();
    for (const f of term.frequencies) by.set(f.title, [...(by.get(f.title) || []), f.text]);
    for (const [title, values] of by) chips.push(chip("frequency", null, el("b", { textContent: title }), ` ${values.join(", ")}`));
  }
  if (p["show-pitch"]) {
    for (const pitch of term.pitches) {
      chips.push(chip("pitch", null, el("b", { textContent: pitch.title }), pitch.accents.map(a => [" ", accent(pitch.mora, a)])));
    }
  }
  return el("article", { className: "entry", data: { entry: i } },
    el("header", {},
      el("div", { className: "word", lang: "ja" },
        !same && el("div", { className: "reading", textContent: term.reading }),
        el("div", { className: "expression" }, linked(term.expression))),
      el("div", { className: "tools" },
        !same && el("button", { type: "button", className: "tool kana", title: "Make the card with the word in kana", textContent: "あ", hidden: true, data: { do: "kana" } }),
        tool("add", "add", "Add to Anki. Right click to choose the audio", { hidden: true }),
        tool("audio", "audio", "Play. Right click for all recordings"))),
    p["show-conjugation"] && term.conjugation.length > 0 && el("div", { className: "conjugation", textContent: term.conjugation.map(c => `‹ ${c}`).join(" ") }),
    chips.length > 0 && el("div", { className: "chips" }, chips),
    term.definitions.map((d, n) => makeDefinition(term, d, n)));
};

/** Kana with a line over the high part, and the position the pitch falls at. */
const accent = (mora, { position, nasal, devoice }) => el("span", { className: "accent", lang: "ja" },
  mora.map((m, i) => {
    const high = position === 0 ? i > 0 : position === 1 ? i === 0 : i > 0 && i < position;
    const classes = [high && "high", position > 0 && i === position - 1 && "drop", nasal.includes(i + 1) && "nasal", devoice.includes(i + 1) && "devoice"];
    return el("span", { className: classes.filter(Boolean).join(" "), textContent: m });
  }),
  el("sup", { textContent: position }));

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

const makeKanji = (view, kanji) => el("article", { className: "entry kanji", data: { entry: "kanji" } },
  el("header", {},
    el("div", { className: "character", lang: "ja", textContent: kanji.character }),
    el("div", { className: "tools" }, tool("add", "add", "Add to Anki", { hidden: true }))),
  kanji.frequencies.length > 0 && el("div", { className: "chips" }, kanji.frequencies.map(f => chip("frequency", null, el("b", { textContent: f.title }), ` ${f.text}`))),
  kanji.entries.map(e => el("div", { className: "kanji-info" },
    el("div", { className: "head" }, e.tags.map(t => chip("tag", t.notes, t.name)), chip("dictionary", null, e.title)),
    e.onyomi.length > 0 && el("div", { className: "readings", lang: "ja" }, el("b", { textContent: "On " }), e.onyomi.join("、")),
    e.kunyomi.length > 0 && el("div", { className: "readings", lang: "ja" }, el("b", { textContent: "Kun " }), e.kunyomi.join("、")),
    e.meanings.length > 0 && el("ol", { className: "meanings" }, e.meanings.map(m => el("li", { textContent: m }))),
    e.stats.length > 0 && el("div", { className: "stats" }, e.stats.filter(s => s.value).map(s => chip("tag", s.notes, el("b", { textContent: `${s.notes || s.name} ` }), s.value))))));

const select = (view, index, scroll = true) => {
  if (!view.entries.length) return;
  view.current = clamp(index, 0, view.entries.length - 1);
  view.entries.forEach((e, i) => e.classList.toggle("current", i === view.current));
  if (scroll) view.entries[view.current].scrollIntoView({ block: "start" });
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
    toast(answer.problems.length ? `Added ${name}, but ${answer.problems.join(". ")}` : `Added ${name}`, answer.problems.length ? "warning" : "info");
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
  let found = [];
  try {
    found = await ask("recordings", { term: term.expression, reading: term.reading });
  } catch (error) {
    toast(error.message, "error");
  }
  if (!menu.open) return;
  openMenu(x, y, found.length
    ? [{ heading: forCard ? "Add with this recording" : "Recordings" }, ...found.map(r => ({
      label: r.name,
      run: () => (forCard ? addCard(view, i, r) : tell("play", { recording: r })),
      stay: !forCard,
    }))]
    : [{ heading: "No recordings of this word" }]);
};

// ---- Searching for typed text, and text read from the picture ----

const openSearch = () => {
  start();
  popup.input = el("input", { type: "text", className: "field", placeholder: "Word, kana or romaji", spellcheck: false, autocomplete: "off" });
  let timer = 0;
  let last = "";
  popup.input.addEventListener("input", () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(async () => {
      const query = popup.input?.value.trim();
      if (query === undefined || query === last) return;
      last = query;
      if (!query) { popup.views = []; popup.body.replaceChildren(); return; }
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
  const node = el("div", { className: "source", lang: "ja" });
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
const showOnlyVideo = on => document.documentElement.classList.toggle("nuvio-memento-snip", on);
const openSnip = () => {
  if (!config.ocr) return toast("Set the command that reads text from pictures under [ocr] in the settings file", "error");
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
  const wanted = config.subtitle.secondary.languages;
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
    toggle("Pause after every line", "subtitle.pause-at-end", "toggle-pause-at-end"),
    toggle("Readings above kanji", "subtitle.primary.furigana", "furigana"),
    { line: true },
    { label: "Settings file", note: keyOf("open-config"), run: () => tell("open-config") },
    ...(config.repair ? [{ line: true }, { heading: `The study tools need a repair for Nuvio ${config.repair}` }, { label: "Copy the prompt for an AI agent", run: copyPrompt }] : []),
  ]);
};

const button = el("button", { type: "button", className: "action", ariaLabel: "Second subtitle and word tools", title: "Second subtitle and word tools", html: `${icon("menu")}<span>Words</span>` });
const placeButton = () => {
  const next = nuvio.querySelector('.action-pill [data-command="subtitles"]');
  if (!config?.player.button || !next) return button.remove();
  if (next.nextElementSibling !== button) next.after(button);
};

// ---- Subtitle list ----

const list = { open: false, width: 0, slot: "primary", lines: [], rows: [], picked: new Set(), anchor: null, now: -1, matches: [], match: -1, stamp: 0 };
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

const sizeList = () => {
  const c = config["subtitle-list"];
  list.width = Math.round(clamp(window.innerWidth * c.width, 240, window.innerWidth * 0.6));
  list.node.style.width = `${list.width}px`;
  list.node.dataset.side = c.side;
  const root = document.documentElement;
  root.classList.add("nuvio-memento-docked");
  root.style.setProperty("--nuvio-memento-dock", `${list.width}px`);
  root.style.setProperty("--nuvio-memento-left", c.side === "left" ? `${list.width}px` : "0px");
  tell("dock", { side: c.side, size: list.width / window.innerWidth });
};
const openList = () => {
  if (list.open) return;
  list.open = true;
  list.node.classList.add("open");
  sizeList();
  loadList();
  layout();
};
const closeList = () => {
  if (!list.open) return;
  list.open = false;
  list.node.classList.remove("open");
  document.documentElement.classList.remove("nuvio-memento-docked");
  tell("dock", { side: "right", size: 0 });
  nuvio.focus({ preventScroll: true });
  layout();
};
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
  openList();
  list.input.focus();
  list.input.select();
};
list.input.addEventListener("input", () => findAll());

// ---- What buttons and keys do ----

const view = () => (popup.open ? popup.views.at(-1) : undefined);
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
    const text = selectedText() || subs.primary.text;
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
  "furigana": () => flip("subtitle.primary.furigana", config.subtitle.primary.furigana),
  "hide-controls": () => { document.documentElement.classList.toggle("nuvio-memento-bare"); layout(); },
  "ocr": openSnip,
  "next-anki-profile": () => ask("profile").then(name => { toast(`Anki profile: ${name}`); if (view()) checkCards(view()); }, error => toast(error.message, "error")),
  "open-config": () => tell("open-config"),
};

/** The entry of the popup that an element belongs to. */
const entryOf = node => view().entries.indexOf(node.closest(".entry"));
const press = {
  "back": goBack,
  "close": closePopup,
  "add": node => addCard(view(), entryOf(node)),
  "audio": node => play(view(), entryOf(node)),
  "kana": node => {
    const i = entryOf(node);
    if (!view().kana.delete(i)) view().kana.add(i);
    drawButtons(view(), i);
  },
  "fold": node => node.closest(".definition").classList.toggle("folded"),
  "starter": () => { closePopup(); tell("starter"); },
  "repair": node => { node.closest(".toast").remove(); copyPrompt(); },
  "folder": () => tell("folder"),
  "list-close": closeList,
  "tab": node => { list.slot = node.dataset.slot; list.picked.clear(); list.anchor = null; loadList(); },
  "copy-picked": copyPicked,
  "clear-picked": () => { list.picked.clear(); drawPicked(); },
  "find-next": () => findNext(1),
  "find-previous": () => findNext(-1),
};

// ---- Pointer ----

const inWindows = event => event.composedPath().includes(above.host);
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
    tellNuvio("mementoCursor");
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
  const mine = inWindows(event);
  if (mine) {
    event.stopImmediatePropagation();
    keepCursor();
    if (snip.open) return dragSnip(event);
  }
  if (!was || was[0] !== pointer.x || was[1] !== pointer.y) {
    layout();
    hoverPause();
    consider(event.buttons ? null : spotAt(event.clientX, event.clientY, mine, !mine && onControls(event)));
  }
}, true);

const leave = () => {
  if (!pointer.inside) return;
  pointer.inside = false;
  consider(null);
  hoverPause();
  layout();
};
document.documentElement.addEventListener("pointerleave", leave);
window.addEventListener("pointerout", event => { if (!event.relatedTarget) leave(); }, true);

let wasOver = false;
const hoverPause = () => {
  const over = Object.values(subs).some(isOver);
  if (over === wasOver) return;
  wasOver = over;
  if (!config.search["pause-on-hover"]) return;
  if (over && !paused) {
    pausedByUs = config.search["resume-after-hover"];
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

let clicked = 0;
window.addEventListener("pointerdown", event => {
  follows(event);
  if (inWindows(event)) {
    event.stopImmediatePropagation();
    if (snip.open) { event.preventDefault(); dragSnip(event); }
    if (menu.open && !event.composedPath().includes(menu.node)) closeMenu();
    // Buttons do not take the text selection away.
    if (event.composedPath()[0].closest?.("button")) event.preventDefault();
    return;
  }
  if (event.composedPath().includes(button)) return;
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

window.addEventListener("pointerup", event => {
  if (inWindows(event)) {
    event.stopImmediatePropagation();
    if (snip.open) dragSnip(event, true);
  } else if (swallowed) {
    event.stopImmediatePropagation();
  }
}, true);

window.addEventListener("click", event => {
  if (event.composedPath().includes(button)) {
    event.stopImmediatePropagation();
    if (menu.open) return closeMenu();
    const r = button.getBoundingClientRect();
    return openSubtitleMenu(r.left, r.top);
  }
  if (inWindows(event)) {
    event.stopImmediatePropagation();
    const target = event.composedPath()[0];
    const item = target.closest?.("[data-item]");
    if (item) {
      const chosen = menu.items[Number(item.dataset.item)];
      if (!chosen.stay) closeMenu();
      return chosen.run();
    }
    const link = target.closest?.("a");
    if (link) {
      event.preventDefault();
      if (link.dataset.query) lookUp({ query: link.dataset.query, kanji: link.dataset.kanji });
      else if (link.href) tell("link", { url: link.href });
      return;
    }
    const action = target.closest?.("[data-do]");
    if (action) return press[action.dataset.do](action);
    const line = target.closest?.("[data-line]");
    if (line) return pick(Number(line.dataset.line), event);
    if (config.search.nested === "click" && !selectedText()) {
      const spot = spotAt(event.clientX, event.clientY, true, false);
      if (spot?.query) lookUp(spot);
    }
    const entry = target.closest?.(".entry");
    if (entry && view()) select(view(), view().entries.indexOf(entry), false);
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
  if (spot) lookUp(spot);
}, true);

window.addEventListener("contextmenu", event => {
  if (event.composedPath().includes(button)) event.preventDefault();
  if (!inWindows(event)) return;
  event.stopImmediatePropagation();
  event.preventDefault();
  const target = event.composedPath()[0].closest?.("[data-do=add], [data-do=audio]");
  if (target && view()) recordings(view(), entryOf(target), event.clientX, event.clientY, target.dataset.do === "add");
}, true);

window.addEventListener("wheel", event => { if (inWindows(event)) event.stopImmediatePropagation(); }, { capture: true, passive: true });

// ---- Keys ----

const KEY_NAMES = {
  comma: ",", period: ".", dot: ".", space: " ", plus: "+", minus: "-", equal: "=", slash: "/", backslash: "\\", semicolon: ";", quote: "'", backquote: "`",
  del: "delete", ins: "insert", esc: "escape", return: "enter", left: "arrowleft", right: "arrowright", up: "arrowup", down: "arrowdown", pgup: "pageup", pgdn: "pagedown", pgdown: "pagedown",
};
const CODES = { Comma: ",", Period: ".", Slash: "/", Backslash: "\\", Semicolon: ";", Quote: "'", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Space: " " };
const combination = (ctrl, alt, shift, meta, key) => `${ctrl ? "c" : ""}${alt ? "a" : ""}${shift ? "s" : ""}${meta ? "m" : ""}:${key}`;

const readKeys = settings => {
  const map = new Map();
  const add = (names, action) => {
    for (const name of [names].flat()) {
      const parts = name.split("+").map(p => p.trim().toLowerCase()).filter(Boolean);
      if (!parts.length) continue;
      const key = parts.pop();
      const has = (...options) => parts.some(p => options.includes(p));
      map.set(combination(has("ctrl", "control"), has("alt", "option"), has("shift"), has("super", "meta", "cmd", "command", "win"), KEY_NAMES[key] || key), action);
    }
  };
  for (const [name, value] of Object.entries(settings)) {
    if (name === "mpv") for (const key of Object.keys(value)) add(key, () => tell("key", { key }));
    else if (run[name]) add(value, run[name]);
  }
  return map;
};
const actionOf = event => {
  const typed = event.key.toLowerCase();
  const { code } = event;
  const placed = /^Key[A-Z]$/.test(code) ? code[3].toLowerCase() : /^Digit\d$/.test(code) ? code[5] : CODES[code];
  const names = [typed];
  // The place of the key, for layouts and input methods that give no plain letter.
  if (placed && !/^[a-z]$/.test(typed)) names.push(placed);
  for (const name of names) {
    const action = keys.get(combination(event.ctrlKey, event.altKey, event.shiftKey, event.metaKey, name));
    if (action) return action;
  }
  return null;
};
const typing = event => event.composedPath()[0] instanceof HTMLInputElement && inWindows(event) && event.composedPath()[0].type === "text";

const MODIFIERS = { Shift: "shift", Control: "ctrl", Alt: "alt", Meta: "super" };
const modifier = event => {
  const name = MODIFIERS[event.key];
  if (!name || !config) return;
  pointer[name] = event.type === "keydown";
  if (name === config.search.modifier && pointer.inside && !event.repeat) {
    consider(rest.spot, true);
  }
};

window.addEventListener("keydown", event => {
  if (!config) return;
  modifier(event);
  const done = () => { event.preventDefault(); event.stopImmediatePropagation(); };
  if (event.key === "Escape") {
    const open = menu.open ? closeMenu : snip.open ? closeSnip : popup.open ? goBack : list.open && typing(event) ? () => nuvio.focus({ preventScroll: true }) : list.open ? closeList : null;
    if (open) { done(); open(); }
    return;
  }
  const inField = typing(event);
  if (!inField && event.target.closest?.("input, textarea, [contenteditable='true']") && !event.ctrlKey && !event.altKey) return;
  const action = actionOf(event);
  // Inside our text fields the usual editing keys keep working.
  const editing = inField && event.ctrlKey && /^[acvxz]$/i.test(event.key);
  if (action && !editing && (!inField || event.ctrlKey || event.altKey || event.metaKey || /^F\d+$/.test(event.key))) {
    done();
    action();
    return;
  }
  if (inField) {
    event.stopImmediatePropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      if (event.composedPath()[0] === list.input) findNext(event.shiftKey ? -1 : 1);
    }
  }
}, true);
window.addEventListener("keyup", event => {
  if (!config) return;
  modifier(event);
  if (typing(event)) event.stopImmediatePropagation();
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
