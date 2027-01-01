// The popup of a word on phones: the one of the computer version, for a screen in the hand.
//
// words.js draws one for a TV, with what can be read from three metres away and reached with a few keys. Here a finger
// scrolls, so every word that was found is an entry of its own, in full, and each has its own buttons. words.js still
// opens, chooses and closes. This file draws the entries, places them and follows the finger in them.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const { state, escape } = study;
  const ALL = 8; // meanings of a dictionary, which is as many as it keeps
  const EDGE = 20; // pixels between the popup and the edge of the picture
  const GAP = 16; // and between it and a subtitle

  const saved = JSON.parse(localStorage.getItem("nuvigo.study") ?? "{}");
  if (!("meanings" in saved)) study.settings.meanings = ALL;

  // ---- What it says ----

  // Those of the computer version (assets/web/study.js), and more of the same kind.
  const ICONS = {
    card: '<path d="M12 5v14M5 12h14"/>',
    known: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    hear: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11"/>',
    busy: '<path d="M12 4a8 8 0 1 1-8 8"/>',
    done: '<path d="m5.5 12.5 4.5 4.5 9-9.5"/>',
    off: '<path d="M7 7l10 10M17 7 7 17"/>',
    fold: '<path d="m7 10 5 5 5-5"/>',
    back: '<path d="M14.5 5.5 8 12l6.5 6.5"/>',
    edit: '<path d="M4.8 19.2 5.9 15l9.7-9.7a2 2 0 0 1 2.8 0l.3.3a2 2 0 0 1 0 2.8L9 18.1zM13.6 7.3l3.1 3.1"/>',
    copy: '<rect x="8.7" y="8.7" width="11" height="11" rx="2.2"/><path d="M15.3 8.7V6.5a2.2 2.2 0 0 0-2.2-2.2H6.5a2.2 2.2 0 0 0-2.2 2.2v6.6a2.2 2.2 0 0 0 2.2 2.2h2.2"/>',
    // Each system has its own sign for this.
    share: globalThis.NuvigoKind.ios
      ? '<path d="M12 14.8V3.8M8.2 7.4 12 3.8l3.8 3.6M8.3 10.6H6.6a1.6 1.6 0 0 0-1.6 1.6v6.4a1.6 1.6 0 0 0 1.6 1.6h10.8a1.6 1.6 0 0 0 1.6-1.6v-6.4a1.6 1.6 0 0 0-1.6-1.6h-1.7"/>'
      : '<circle cx="6.3" cy="12" r="2.4"/><circle cx="17.2" cy="5.9" r="2.4"/><circle cx="17.2" cy="18.1" r="2.4"/><path d="m8.4 10.8 6.7-3.7M8.4 13.2l6.7 3.7"/>',
  };
  const icon = (study.icon = (name) => `<svg viewBox="0 0 24 24">${ICONS[name]}</svg>`);
  const chip = (html, kind = "") => `<span class="chip ${kind}">${html}</span>`;
  const tongue = () => `lang="${study.language().tag}"`;

  /** What one dictionary says. `before` is the kind of word that stands above it already. */
  function definition(part, view, before) {
    const senses = part.senses.slice(0, study.settings.meanings);
    const [first] = senses;
    const kind = first.kind || (before ? "" : view.kind);
    const chips = [kind !== before && kind, first.note].filter(Boolean).map((text) => chip(escape(text)));
    const list = senses.map((sense, i) => {
      const last = senses[i - 1];
      const other = last ? [sense.kind !== last.kind && sense.kind, sense.note !== last.note && sense.note].filter(Boolean).join(", ") : "";
      return `<li>${other ? `<em>${escape(other)}</em> ` : ""}${escape(sense.meaning.join("; "))}</li>`;
    });
    return (
      `<div class="definition"><div class="head" data-do="fold">${chips.join("")}${chip(escape(part.id), "dictionary")}<span class="fold">${icon("fold")}</span></div>` +
      `<ol class="gloss${senses.length > 1 ? "" : " one"}"${part.language === study.learned() ? ` ${tongue()}` : ""}>${list.join("")}</ol></div>`
    );
  }

  // The buttons beside a word, from left to right: those of the computer version in the middle, and around them what
  // jidoujisho has, too. Each can be switched off in the settings, but for the one that makes a card, which is there
  // whenever cards are on.
  const BUTTONS = {
    edit: { title: "Change the card first", about: "The pencil opens a card before it is made", card: true },
    kana: { title: "Word in kana", about: "あ makes the card with the word in kana", card: true, when: (view) => view.reading && study.learned() === "ja" },
    card: { title: "Add to Anki", card: true },
    hear: { title: "Recording", about: "The speaker says the word" },
    copy: { title: "Copy", about: "Copies the word" },
    share: { title: "Share", about: "Sends the word, its meanings and the line to another app" },
  };
  const keyOf = (name) => `button${name[0].toUpperCase()}${name.slice(1)}`;
  for (const name in BUTTONS) if (BUTTONS[name].about) study.settings[keyOf(name)] ??= true;
  const { more } = study;
  study.more = () => {
    if (!study.learns()) return [];
    const rows = Object.entries(BUTTONS).filter(([, { about, card }]) => about && (!card || study.settings.anki));
    return [{ group: "Buttons beside a word" }, ...rows.map(([name, { title, about }]) => ({ key: keyOf(name), title, about, values: study.onOff })), ...more()];
  };

  function tools(view, at) {
    const there = ([name, { card, when }]) => (!card || study.settings.anki) && study.settings[keyOf(name)] !== false && (!when || when(view));
    const list = Object.entries(BUTTONS).filter(there);
    return `<div class="tools">${list.map(([name, { title }]) => `<button class="tool" data-do="${name}" data-entry="${at}" aria-label="${title}">${name === "kana" ? '<span lang="ja">あ</span>' : icon(name)}</button>`).join("")}</div>`;
  }

  function entry(view, at) {
    const head = (above, word) => `<header><div class="word" ${tongue()}>${above ? `<div class="reading">${escape(above)}</div>` : ""}<div class="expression">${escape(word)}</div></div>${tools(view, at)}</header>`;
    if (view.names) {
      const list = view.names.map((name) => `<li><span ${tongue()}>${escape(name.reading)}</span> <em>${escape(name.kind)}</em></li>`).join("");
      return `<article class="entry">${head("", view.word)}<div class="definition"><div class="head">${chip(escape(view.from), "dictionary")}</div><ol class="gloss one">${list}</ol></div></article>`;
    }
    const { reading, word } = view;
    const often = view.frequencies.map((f) => chip(`${escape(f.list)} <b>${f.number.toLocaleString("en-US")}</b>`, "frequency"));
    const said = view.accents.map(({ list, positions }) => chip([escape(list), ...positions.map((position) => `<span class="accent">${study.accent(reading || word, position)}</span>`)].join(" "), "pitch"));
    let before = "";
    const definitions = view.parts.map((part) => {
      const html = definition(part, view, before);
      before = part.senses[0].kind || before || view.kind;
      return html;
    });
    return (
      // A word that is usually written in kana has them as its name, and the other way to write it above.
      `<article class="entry">${view.kana && reading ? head(word, reading) : head(reading, word)}` +
      `${view.trace.length ? `<div class="conjugation">${view.trace.map((name) => `‹ ${escape(name)}`).join(" ")}</div>` : ""}` +
      `${[often, said].map((kind) => (kind.length ? `<div class="chips" ${tongue()}>${kind.join("")}</div>` : "")).join("")}${definitions.join("")}</article>`
    );
  }

  /**
   * words.js asks for this when it has looked a word up, and leaves most of the shorter words away that it begins with.
   * Here they follow in full, as on a computer: 年齢確認, 年齢. Its popup shows `html` of the word, which is drawn when
   * it is needed, and anew when words.js has forgotten it after a change in the settings.
   */
  study.Dictionary.prototype.complete = async function (token, _, views) {
    let html;
    Object.defineProperty(token, "html", { configurable: true, get: () => (html ??= token.entries.map(entry).join("")), set: (value) => (html = value) });
    if (views[0]?.names || study.language().spaced) return views;
    const shorter = await Promise.all((token.inner ?? []).map((word) => this.view(word)));
    const there = (view) => views.some((other) => other.word === view.word && other.reading === view.reading);
    return [...views, ...shorter.filter((view) => view.parts.length && !there(view))];
  };

  // ---- Where it is ----

  const textOf = (node) => {
    const range = document.createRange();
    range.selectNodeContents(node);
    return range.getBoundingClientRect();
  };
  const glyphs = (box) => [...(box?.querySelectorAll(".player-html-subtitle-glyphs") ?? [])].filter((node) => node.textContent.trim() && getComputedStyle(node).visibility !== "hidden").map(textOf);

  /**
   * At the other end of the picture than the line. The top edge stays where it is from word to word, and with it the
   * buttons. When the phone is held upright, that end is far away, and it is as close to the line as it can be. The
   * other one of two subtitles stays free, too.
   */
  function place() {
    const { layer, popup, copy, line } = state;
    const [first, ...rest] = glyphs(copy);
    if (!first) return;
    const height = layer.clientHeight;
    const upright = height > layer.clientWidth;
    const [top, bottom] = [Math.min(first.top, ...rest.map((r) => r.top)), Math.max(first.bottom, ...rest.map((r) => r.bottom))];
    const above = top > height - bottom;
    const others = [study.second?.node, document.getElementById("playerHtmlSubtitles")].filter((box) => box && box !== line.box).flatMap(glyphs);
    const from = above ? Math.max(EDGE, ...others.filter((r) => r.bottom < top).map((r) => r.bottom + GAP)) : bottom + GAP;
    const to = above ? top - GAP : Math.min(height - EDGE, ...others.filter((r) => r.top > bottom).map((r) => r.top - GAP));
    const room = upright ? Math.min(to - from, height * 0.56) : to - from;
    const now = above && upright ? ["auto", `${height - to}px`, `${room}px`] : [`${from}px`, "auto", `${room}px`];
    if (now.join() === popup.dataset.place) return;
    popup.dataset.place = now.join();
    ["--top", "--bottom", "--room"].forEach((name, i) => layer.style.setProperty(name, now[i]));
    study.place(); // it measures how much there is to scroll
  }

  function bar() {
    const { popup, scroll, most } = state;
    const node = popup?.querySelector(".nuvigo-bar");
    if (!node) return;
    node.hidden = most < 4;
    const shown = popup.clientHeight / (popup.clientHeight + most);
    const own = node.firstElementChild;
    own.style.height = `${shown * 100}%`;
    own.style.translate = `0 ${(node.clientHeight * (1 - shown) * scroll) / (most || 1)}px`;
  }

  // ---- What the buttons do ----

  const tell = (name, value) => globalThis.NuvigoApp.tell(name, JSON.stringify(value));
  const inside = []; // words that were opened in a definition, each in the one before: { token, from }
  const views = () => (inside[inside.length - 1]?.token ?? state.line?.tokens?.[state.at])?.entries ?? [];
  const seen = (view) => state.open && views().includes(view);
  const written = (view) => (view.asKana && view.reading) || view.word;
  const doing = new Map(); // what a button shows for a while, by its name: [view, "busy" | "on" | "done"]
  let made = 0; // when the last card was made

  /** What a button shows, or nothing. */
  function stateOf(name, view) {
    if (name === "card") return study.cardState(view);
    if (name === "kana") return view.asKana ? "on" : "";
    const [own, now] = doing.get(name) ?? [];
    return own === view ? now : "";
  }
  function dress() {
    for (const button of state.popup?.querySelectorAll(".tool") ?? []) {
      const view = views()[button.dataset.entry];
      const { do: name, now = "" } = button.dataset;
      const next = stateOf(name, view);
      // Anki has it already, so there is nothing to change before.
      if (name === "edit") button.classList.toggle("nothing", study.cardState(view) === "known");
      if (now === next) continue;
      button.dataset.now = next;
      if (name !== "kana") button.innerHTML = icon(next in ICONS ? next : name);
    }
  }
  /** Shows it on a button, for some milliseconds or until something else is. */
  function show(name, view, now, ms) {
    const own = [view, now];
    doing.set(name, own);
    dress();
    if (ms) setTimeout(() => doing.get(name) === own && show(name, null, ""), ms);
  }

  /** A word about what has become of it, at the lower end of the popup. */
  function say({ text, wrong }) {
    if (!state.popup) return;
    state.popup.querySelector(".nuvigo-toast")?.remove();
    const node = study.make("div", `nuvigo-toast${wrong ? " wrong" : ""}`, state.popup);
    node.textContent = text;
    setTimeout(() => node.remove(), wrong ? 6000 : 3000);
  }

  const actions = {
    back: () => void back(),
    fold(_, node) {
      node.parentElement.classList.toggle("folded");
      study.place();
      scroll(0);
    },
    kana(view) {
      view.asKana = !view.asKana;
      dress();
      askAnki();
    },
    async card(view) {
      const now = study.cardState(view);
      if (now === "busy") return;
      if (now === "known") {
        // Somebody who taps twice does not want to leave the video.
        if (performance.now() - made > 1500) study.showCard(view).catch((error) => say({ text: `Anki does not open: ${error.message}`, wrong: true }));
        return;
      }
      const card = study.makeCard(view);
      dress();
      const said = await card;
      made = performance.now();
      dress();
      say(said);
    },
    /** Nobody can type over the video, so card.js has a page of its own for it. */
    async edit(view) {
      if (stateOf("edit", view)) return;
      show("edit", view, "busy");
      const card = await study.draft(view).catch((error) => say({ text: `No card: ${error.message}`, wrong: true }));
      show("edit", null, "");
      if (card && seen(view)) tell("card", card);
    },
    async hear(view) {
      if (stateOf("hear", view) === "busy") return;
      show("hear", view, "busy");
      const found = await study.recording(view);
      if (stateOf("hear", view) !== "busy") return; // another word was asked for since
      if (found && seen(view)) return tell("hear", found.data);
      show("hear", null, "");
      if (found || !seen(view)) return; // it is about a word that is gone
      say({ text: navigator.onLine ? `There is no recording of ${view.word}` : "There is no connection to the internet", wrong: true });
    },
    copy(view) {
      tell("copy", written(view));
      show("copy", view, "done", 1400);
    },
    share(view, node) {
      const { reading, word, names, parts = [] } = view;
      const meanings = names ? names.map((name) => `${name.reading}: ${name.kind}`) : parts.flatMap(({ senses }) => senses.slice(0, study.settings.meanings).map(({ meaning }) => meaning.join("; ")));
      const { left, right, top, bottom } = node.getBoundingClientRect();
      const text = `${word}${reading ? ` (${reading})` : ""}\n${meanings.map((one) => `• ${one}`).join("\n")}\n\n${state.line.text}`;
      tell("share", { text, x: (left + right) / 2 / innerWidth, y: (top + bottom) / 2 / innerHeight }); // an iPad shows its list there
    },
  };
  /** The recording has begun, and takes so many milliseconds. With 0 the phone cannot play it. */
  globalThis.Nuvigo.heard = (ms) => {
    const [view] = doing.get("hear") ?? [];
    show("hear", ms ? view : null, ms ? "on" : "", ms);
    if (!ms) say({ text: "This phone cannot play the recording", wrong: true });
  };
  /** Back from card.js, with what became of the card, or null. */
  globalThis.Nuvigo.made = (said) => {
    if (!said) return;
    if (said.key) study.cardMade(said.key);
    dress();
    say(said);
  };

  let asking = 0;
  /** Marks the words that Anki has already, once the finger rests on one. */
  function askAnki() {
    clearTimeout(asking);
    if (study.settings.anki) asking = setTimeout(() => study.findCards(views()).then(dress, () => {}), 250);
  }

  // ---- After words.js has drawn it ----

  const observer = new MutationObserver((changes) => {
    if (!state.popup || state.popup.classList.contains("empty")) return;
    place();
    if (changes.some(({ addedNodes }) => [...addedNodes].some((node) => node.className === "nuvigo-body"))) {
      dress();
      askAnki();
    }
    bar();
  });
  let watched = null;
  study.popupEnd = () => {
    stop();
    inside.length = 0;
    state.popup.classList.remove("deep");
    if (watched !== state.popup) {
      watched = state.popup;
      observer.disconnect();
      observer.observe(watched, { childList: true, attributes: true, attributeFilter: ["style"] });
    }
    return '<div class="nuvigo-bar"><i></i></div>';
  };
  // A tablet that is turned, or a window that gets another size.
  addEventListener("resize", () => {
    if (!state.open || !state.line?.tokens) return;
    delete state.popup.dataset.place;
    const open = [...inside];
    study.choose(state.at);
    inside.push(...open);
    if (open.length) draw();
  });

  // ---- Words in definitions ----
  //
  // As on a computer before it had room for several popups: the word takes the place of the other, with a way back.

  /** Draws the newest of them, or the word of the line. `from` is how far it was scrolled. */
  function draw(from = 0) {
    stop();
    const first = state.line.tokens[state.at];
    const way = [first, ...inside.map(({ token }) => token)];
    const path = way.map(({ entries }) => escape(entries[0].word)).join(" › ");
    const top = inside.length ? `<div class="nuvigo-way"><button data-do="back" aria-label="Back">${icon("back")}</button><span ${tongue()}>${path}</span></div>` : "";
    state.popup.classList.toggle("deep", inside.length > 0);
    state.popup.innerHTML = `<div class="nuvigo-body">${way[way.length - 1].html}</div>${top}<div class="nuvigo-bar"><i></i></div>`;
    state.scroll = 0;
    study.place();
    scroll(from);
  }

  /** The character of a definition under a finger: its text, and where in it. */
  function letterAt(x, y) {
    const list = document.elementFromPoint(x, y)?.closest(".gloss li");
    // With spaces, a definition in another language has words that look like some of this one.
    if (!list || (study.language().spaced && !list.closest("[lang]"))) return null;
    const walker = document.createTreeWalker(list, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    const hit = () => [...range.getClientRects()].some((r) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
    while (walker.nextNode()) {
      const { currentNode: node } = walker;
      if (node.parentElement.closest("em")) continue;
      range.selectNodeContents(node);
      if (!hit()) continue;
      for (let at = 0; at < node.length; at++) {
        range.setStart(node, at);
        range.setEnd(node, at + 1);
        if (hit()) return { text: node.data, at };
      }
    }
    return null;
  }

  let looking = 0;
  async function openInside(x, y) {
    const letter = letterAt(x, y);
    if (!letter) return;
    const mine = ++looking;
    const before = views();
    // Only its own sentence is taken apart.
    const ends = /[。．！？!?;；「」『』（）()\n]/;
    let { at: from, at: to } = letter;
    if (ends.test(letter.text[from])) return;
    while (from > 0 && !ends.test(letter.text[from - 1])) from -= 1;
    while (to < letter.text.length && !ends.test(letter.text[to])) to += 1;
    const tokens = await study.dictionary.split(letter.text.slice(from, to));
    const token = tokens.find(({ start, end, words }) => words.length && letter.at - from >= start && letter.at - from < end);
    if (!token) return;
    token.entries = await study.dictionary.entries(token);
    // Something else was opened, or all of it closed, meanwhile.
    if (mine !== looking || !token.entries.length || !before.length || !state.open || views() !== before) return;
    inside.push({ token, from: state.scroll });
    draw();
  }

  /** One step back. Without one there is nothing to do here. */
  function back() {
    if (!inside.length) return false;
    draw(inside.pop().from);
    return true;
  }

  // ---- The finger in it ----

  const finger = { way: "", x: 0, y: 0, away: 0, steps: [], button: null, still: true };
  let rolling = 0;
  const stop = () => {
    cancelAnimationFrame(rolling);
    rolling = 0;
  };
  function scroll(by) {
    const before = state.scroll;
    study.scroll(1, by);
    bar();
    return state.scroll !== before;
  }
  /** Goes on for a while in the speed of the finger, in pixels for each millisecond. */
  function roll(speed) {
    let last = performance.now();
    const step = (now) => {
      const time = Math.min(now - last, 50);
      last = now;
      const moved = state.open && scroll(speed * time);
      speed *= 0.9975 ** time;
      rolling = moved && Math.abs(speed) > 0.03 ? requestAnimationFrame(step) : 0;
    };
    rolling = requestAnimationFrame(step);
  }
  const aside = (by) => {
    finger.away = by;
    state.popup.style.setProperty("--away", `${by}px`);
    state.popup.style.opacity = by ? String(Math.max(0.2, 1 - Math.abs(by) / innerWidth)) : "";
  };
  const press = (button) => {
    finger.button?.classList.remove("pressed");
    finger.button = button;
    button?.classList.add("pressed");
  };

  study.popup = {
    back,
    views,
    has(x, y) {
      const r = state.popup?.getBoundingClientRect();
      return Boolean(r) && !state.popup.classList.contains("empty") && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    },
    down(x, y) {
      // A finger that stops it from rolling presses nothing.
      const still = !rolling;
      stop();
      Object.assign(finger, { way: "", x, y, away: 0, still, steps: [[performance.now(), y]] });
      press(still ? document.elementFromPoint(x, y)?.closest("[data-do]") : null);
    },
    move(x, y) {
      const [across, along] = [x - finger.x, y - finger.y];
      if (!finger.way) {
        if (Math.hypot(across, along) < 14) return;
        finger.way = Math.abs(across) > 1.6 * Math.abs(along) ? "across" : "along";
        press(null);
      }
      if (finger.way === "across") return aside(across);
      scroll(-along);
      const now = performance.now();
      Object.assign(finger, { x, y, steps: [...finger.steps.filter(([at]) => now - at < 90), [now, y]] });
    },
    up(lost) {
      const { way, away, button, steps, still, x, y } = finger;
      press(null);
      if (way === "across") {
        // To the side is away with it, as with a card.
        if (!lost && Math.abs(away) > state.popup.clientWidth * 0.22) study.close();
        else aside(0);
      } else if (way === "along") {
        const [[from, start], [to, end]] = [steps[0], steps[steps.length - 1]];
        const rest = performance.now() - to;
        if (!lost && to > from && rest < 60 && Math.abs(end - start) > 6) roll((start - end) / (to - from));
      } else if (!lost && button) void actions[button.dataset.do](views()[button.dataset.entry], button);
      else if (!lost && still) openInside(x, y).catch((error) => (study.problem = String(error)));
    },
  };
})();
