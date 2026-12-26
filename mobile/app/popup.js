// The popup of a word on phones: the one of the computer version, for a screen in the hand.
//
// words.js draws one for a TV, with what can be read from three metres away and reached with a few keys. Here a finger
// scrolls, so every word that was found is an entry of its own, in full, and each has its button for a card. words.js
// still opens, chooses and closes. This file draws the entries, places them and follows the finger in them.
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

  // Those of the computer version (assets/web/study.js).
  const ICONS = {
    add: '<path d="M12 5v14M5 12h14"/>',
    busy: '<path d="M12 4a8 8 0 1 1-8 8"/>',
    known: '<path d="m5.5 12.5 4.5 4.5 9-9.5"/>',
    fold: '<path d="m7 10 5 5 5-5"/>',
  };
  const icon = (name) => `<svg viewBox="0 0 24 24">${ICONS[name]}</svg>`;
  const chip = (html, kind = "") => `<span class="chip ${kind}">${html}</span>`;
  const tongue = () => `lang="${study.language().tag}"`;

  /** Kana with a line over the high part, a step where the voice falls, and the number of that place. */
  function accent(reading, position) {
    const mora = reading.match(/[^ゃゅょぁぃぅぇぉゎャュョァィゥェォヮ][ゃゅょぁぃぅぇぉゎャュョァィゥェォヮ]*/g) ?? [reading];
    const high = (i) => (position === 0 ? i > 0 || mora.length === 1 : position === 1 ? i === 0 : i > 0 && i < position);
    return `${mora.map((m, i) => `<i class="${high(i) ? "high" : ""}${i === position - 1 ? " drop" : ""}">${escape(m)}</i>`).join("")}<sup>${position}</sup>`;
  }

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

  function entry(view, at) {
    const tools = study.settings.anki ? `<div class="tools"><button class="tool" data-do="card" data-entry="${at}" aria-label="Add to Anki">${icon("add")}</button></div>` : "";
    const head = (above, word) => `<header><div class="word" ${tongue()}>${above ? `<div class="reading">${escape(above)}</div>` : ""}<div class="expression">${escape(word)}</div></div>${tools}</header>`;
    if (view.names) {
      const list = view.names.map((name) => `<li><span ${tongue()}>${escape(name.reading)}</span> <em>${escape(name.kind)}</em></li>`).join("");
      return `<article class="entry">${head("", view.word)}<div class="definition"><div class="head">${chip(escape(view.from), "dictionary")}</div><ol class="gloss one">${list}</ol></div></article>`;
    }
    const { reading, word } = view;
    const often = view.frequencies.map((f) => chip(`<b>${escape(f.list)}</b> ${f.number.toLocaleString("en-US")}`, "frequency"));
    const said = view.pitch.map((position) => chip(accent(reading || word, position), "pitch"));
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
      `${often.length || said.length ? `<div class="chips" ${tongue()}>${often.join("")}${said.join("")}</div>` : ""}${definitions.join("")}</article>`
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

  // ---- Cards ----

  const views = () => state.line?.tokens?.[state.at]?.entries ?? [];
  let said = null; // what became of the last card: { view, text, wrong }

  /** The buttons as they are now, and what there is to say beside them. */
  function dress() {
    for (const button of state.popup?.querySelectorAll("[data-do=card]") ?? []) {
      const view = views()[button.dataset.entry];
      const now = study.cardState(view) || "add";
      if (button.dataset.now !== now) button.innerHTML = icon(now);
      button.dataset.now = now;
      const tools = button.parentElement;
      const node = tools.querySelector("output");
      if (said?.view !== view) node?.remove();
      else if (node?.textContent !== said.text) {
        node?.remove();
        tools.insertAdjacentHTML("afterbegin", `<output${said.wrong ? ' class="wrong"' : ""}>${escape(said.text)}</output>`);
      }
    }
  }

  async function makeCard(view) {
    if (study.cardState(view) === "busy") return;
    const made = study.makeCard(view);
    said = null;
    dress();
    const own = (said = { view, ...(await made) });
    dress();
    setTimeout(() => {
      if (said !== own) return;
      said = null;
      dress();
    }, own.wrong ? 7000 : 4000);
  }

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
    if (changes.some((change) => change.type === "childList" && change.target === state.popup)) {
      dress();
      askAnki();
    }
    bar();
  });
  let watched = null;
  study.popupEnd = () => {
    stop();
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
    study.choose(state.at);
  });

  // ---- The finger in it ----

  const finger = { way: "", x: 0, y: 0, away: 0, steps: [], button: null };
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
    has(x, y) {
      const r = state.popup?.getBoundingClientRect();
      return Boolean(r) && !state.popup.classList.contains("empty") && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    },
    down(x, y) {
      // A finger that stops it from rolling presses nothing.
      const still = !rolling;
      stop();
      Object.assign(finger, { way: "", x, y, away: 0, steps: [[performance.now(), y]] });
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
      const { way, away, button, steps } = finger;
      press(null);
      if (way === "across") {
        // To the side is away with it, as with a card.
        if (!lost && Math.abs(away) > state.popup.clientWidth * 0.22) study.close();
        else aside(0);
      } else if (way === "along") {
        const [[from, start], [to, end]] = [steps[0], steps[steps.length - 1]];
        const rest = performance.now() - to;
        if (!lost && to > from && rest < 60 && Math.abs(end - start) > 6) roll((start - end) / (to - from));
      } else if (!lost && button?.dataset.do === "fold") {
        button.parentElement.classList.toggle("folded");
        study.place();
        scroll(0);
      } else if (!lost && button?.dataset.do === "card") void makeCard(views()[button.dataset.entry]);
    },
  };
})();
