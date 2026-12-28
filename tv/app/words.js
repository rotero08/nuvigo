// Choosing words of a subtitle with the remote, and the popup with their meanings.
//
// Up marks the first word, left and right go through the line, OK or Back goes on. The video waits, unless the
// user wants it to go on: then the marked line makes room for the next ones.
// The line that is marked is a copy of the one that Nuvio has drawn, so it looks the same and stays there
// for as long as it is needed. Lines are split and looked up when they appear, not when a key is pressed.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const KEY = { left: 37, up: 38, right: 39, down: 40, ok: 13, play: 415, pause: 19, toggle: 10252 };
  const BACK = new Set([10009, 461, 27, 8]);
  const RECENT = 20; // for so many seconds of the video a line that is gone can still be opened
  const KEPT = 40;
  const BUSY = [
    "controlsVisible", "subtitleDialogVisible", "audioDialogVisible", "speedDialogVisible", "sourcesPanelVisible", "episodePanelVisible",
    "chaptersPanelVisible", "partyPanelVisible", "streamInfoVisible", "subtitleSyncPanelVisible", "subtitleDelayOverlayVisible", "subtitleTimingDialogVisible",
    "episodeOptionsDialogVisible", "moreActionsVisible",
  ];
  const BUSY_NOW = ["isStartupLoadingVisible", "isPostPlayVisible", "isStartupErrorVisible", "isNextEpisodeCardVisible", "isExternalFrameMode"];

  const shared = (path) => globalThis.__NUVIO_SHARED_MODULES__?.[`js/${path}.js`];
  const escape = (text) => String(text ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const make = (name, className, parent) => {
    const node = document.createElement(name);
    node.className = className;
    parent?.append(node);
    return node;
  };

  // TVs from before 2024 do not know `translate`. There it goes in front of the transform that a line has already.
  const TRANSLATES = CSS.supports("translate", "0 1px");
  const before = new WeakMap();
  /** Moves a line by so many pixels, down when above zero, without a change for whoever has placed it. */
  const shift = (node, y) => {
    const { style } = node;
    if (TRANSLATES) return void (style.translate = y ? `0 ${y}px` : "");
    if (before.has(node)) style.transform = before.get(node);
    before.delete(node);
    if (!y) return;
    before.set(node, style.transform);
    const own = getComputedStyle(node).transform;
    style.transform = `translateY(${y}px)${own === "none" ? "" : ` ${own}`}`;
  };

  // ---- What is said ----

  let player = null;
  let dictionary = null;
  const lines = []; // the last lines, the newest at the end
  const watched = new Map();

  const GROUPS = ".ASS-dialogue, .player-html-subtitle-glyphs"; // what is drawn as one text
  const second = () => (study.second?.hasWords?.() ? study.second.node : null); // when only that one is in the language that is learned
  const boxes = () => [...["playerHtmlSubtitles", "playerAssSubtitles"].map((id) => document.getElementById(id)), second()].filter(Boolean);
  const shown = (box) => !box.classList.contains("hidden");

  /** The groups from top to bottom, where two of them are lines of one subtitle: files list either one first. */
  function groups(box) {
    const all = [...box.querySelectorAll(GROUPS)];
    if (all.length < 2 || all.length > 8) return all;
    const at = new Map(all.map((g) => [g, g.getBoundingClientRect()]));
    for (let i = 1; i < all.length; i++) {
      for (let k = i; k > 0; k--) {
        const [upper, lower] = [at.get(all[k]), at.get(all[k - 1])];
        const gap = lower.top - upper.bottom;
        if (upper.top >= lower.top || Math.abs(gap) > Math.min(upper.height, lower.height) * 0.6 || upper.left > lower.right || upper.right < lower.left) break;
        [all[k - 1], all[k]] = [all[k], all[k - 1]];
      }
    }
    return all;
  }

  /** The text of a drawn subtitle, and where each piece of it is. */
  function read(box) {
    const pieces = [];
    let text = "";
    for (const group of groups(box)) {
      if (text) text += "\n";
      const walker = document.createTreeWalker(group, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        if (node.nodeType === 1) {
          if ((node.tagName === "BR" || node.dataset.is === "br") && !text.endsWith("\n")) text += "\n";
          continue;
        }
        pieces.push({ node, at: text.length });
        text += node.data;
      }
    }
    return { text, pieces };
  }

  function split(line) {
    line.work ??= dictionary
      .split(line.text)
      .then(async (tokens) => {
        const words = tokens.filter((t) => t.words.length);
        await Promise.all(words.map(async (t) => (t.entries = await dictionary.entries(t))));
        line.tokens = words.filter((t) => t.entries.length);
      })
      .catch((error) => {
        study.problem = String(error);
        line.tokens = [];
      });
    return line.work;
  }

  function copyOf(box) {
    const copy = box.cloneNode(true);
    copy.removeAttribute("id");
    copy.classList.add("nuvigo-line");
    return copy;
  }

  const seconds = () => Number(player?.getPlaybackCurrentSeconds?.()) || 0;

  /** Lines belong to the subtitle that is chosen. With another one they are forgotten, except for one that is still there. */
  let track = "";
  function forget() {
    const now = second() ? `second ${study.second.id}` : String(player?.getActiveSubtitleSelectionKey?.() ?? "");
    if (now === track) return;
    track = now;
    const last = lines[lines.length - 1];
    const stays = last && last.gone === undefined && last.box.isConnected && boxes().includes(last.box) && Boolean(second()) === (last.box === second()) && shown(last.box) && read(last.box).text === last.text;
    lines.splice(0, lines.length - (stays ? 1 : 0));
  }

  /** Keeps a line that has just been drawn, and looks its words up. */
  function remember(box) {
    if (!shown(box) || !dictionary || !study.learns() || back?.open) return;
    forget();
    if (second() && box !== second()) return;
    const { text } = read(box);
    const last = lines[lines.length - 1];
    const now = seconds();
    if (last?.box === box && last.text === text) {
      if (last.gone !== undefined) Object.assign(last, { gone: undefined, start: now }); // said again
      return;
    }
    if (last) last.gone ??= now;
    if (!study.canRead(text, second() ? study.second.language : study.second?.main?.())) return;
    const line = { text, copy: copyOf(box), box, start: now };
    lines.push(line);
    if (lines.length > KEPT) lines.shift();
    // Songs and moving signs change many times a second. Only what stays is looked up ahead.
    setTimeout(() => lines[lines.length - 1] === line && split(line), 150);
  }

  function watch() {
    if (!study.learns()) return;
    for (const box of boxes()) {
      if (watched.get(box.id)?.box === box) {
        // A subtitle that is switched on is written before it is shown, and then nothing is said to have changed.
        if (!lines.length) remember(box);
        continue;
      }
      watched.get(box.id)?.observer.disconnect();
      let waiting = false;
      const observer = new MutationObserver(() => {
        if (waiting) return;
        waiting = true;
        queueMicrotask(() => {
          waiting = false;
          const last = lines[lines.length - 1];
          if (last?.box === box && !shown(box)) last.gone ??= seconds();
          const moved = study.beforeRead?.(box);
          remember(box);
          // The place of a styled text is only final when it is drawn.
          if (moved)
            requestAnimationFrame(() => {
              study.beforeRead(box);
              const line = lines[lines.length - 1];
              if (line?.box === box && line.gone === undefined && shown(box) && read(box).text === line.text) line.copy = copyOf(box);
            });
          arrange();
          study.hide();
        });
      });
      observer.observe(box, { childList: true, subtree: true });
      watched.set(box.id, { box, observer });
      lines.length = 0; // another video
      remember(box);
    }
  }

  /**
   * Nuvio leaves a track to the TV when it could not look into the file, as it may be made of pictures.
   * When the TV says that it is text, we ask for the text, as there are no words in what the TV draws.
   */
  function askForText() {
    const controller = shared("core/player/playerController")?.PlayerController;
    const { setAvPlaySubtitleTrack } = controller ?? {};
    if (typeof setAvPlaySubtitleTrack !== "function") return;
    controller.setAvPlaySubtitleTrack = function (index, options = {}) {
      const track = this.avplaySubtitleTracks?.find((t) => Number(t.avplayTrackIndex) === Number(index));
      const unknown = track && study.learns() && options.renderMode !== "html" && !player.getEmbeddedSubtitleTrackForAvPlayTrack?.(track, index);
      const text = unknown && /^text\//i.test(track.codec ?? "");
      return setAvPlaySubtitleTrack.call(this, index, text ? { ...options, renderMode: "html" } : options);
    };
  }

  // ---- Choosing ----

  const state = { open: false, line: null, at: 0, layer: null, popup: null, scroll: 0, paused: false, returning: false, lift: 0 };
  study.state = state;
  study.lines = lines;

  const screen = () => shared("ui/navigation/routerState")?.Router?.getCurrentScreen?.();
  const inPlayer = () => Boolean(player) && screen() === player;

  function free() {
    if (!inPlayer() || document.body.classList.contains("nuvio-modal-open")) return false;
    return !BUSY.some((name) => player[name]) && !BUSY_NOW.some((name) => player[name]?.() === true);
  }

  /** The line on the screen, or the one that was there just now. */
  function current() {
    forget();
    const last = lines[lines.length - 1];
    if (!last || (last.tokens && !last.tokens.length)) return null;
    return recent(last) ? last : null;
  }
  const recent = (line) => Boolean(line) && (line.gone === undefined || Math.abs(seconds() - line.gone) < RECENT);

  /** There is a line, but no dictionary to look it up in. */
  function empty() {
    forget();
    return Boolean(dictionary) && study.learns() && !dictionary.using.main && recent(lines[lines.length - 1]);
  }

  /** The first times that somebody wants to look up a word without a dictionary, they see how to get one. */
  function explain() {
    study.set("explained", Number(study.settings.explained ?? 0) + 1);
    const playing = !paused();
    if (playing) player.togglePause({ focusControls: false });
    settle();
    study.panel.open("dictionaries", () => {
      if (inPlayer() && playing) goOn();
    });
  }

  /**
   * Subtitles inside of the file come from the TV's player, with the time that they stay. Nuvio counts that on a
   * clock, which goes on while the video waits. Here they stay until the video is past them.
   */
  function keepWhilePaused() {
    const { renderAvPlaySubtitleChange } = player;
    if (typeof renderAvPlaySubtitleChange !== "function") return;
    player.renderAvPlaySubtitleChange = function (detail) {
      // The text ends with a zero, which would be drawn as a line of its own.
      const subtitles = String(detail?.subtitles ?? "").replace(/[\s\0]+$/, "");
      const out = renderAvPlaySubtitleChange.call(this, { ...detail, subtitles });
      if (!this.avPlaySubtitleOverlayTimer) return out;
      const start = seconds();
      const end = start + (Number(detail.duration) > 0 ? Math.min(Math.max(detail.duration, 250), 12000) : 2500) / 1000;
      const look = () => {
        const left = end - seconds();
        const away = left > end - start + 1; // the video has jumped back
        if (left > 0.02 && !away) return void (this.avPlaySubtitleOverlayTimer = setTimeout(look, Math.min(left * 1000, 250)));
        this.avPlaySubtitleOverlayTimer = null;
        this.renderHtmlSubtitleOverlayCue([]);
      };
      clearTimeout(this.avPlaySubtitleOverlayTimer);
      look();
      return out;
    };
  }

  function open(line = current(), { at = study.settings.start === "rare" ? "rare" : 0 } = {}) {
    if (!line || state.open) return false;
    state.open = true;
    study.hide();
    state.paused = paused() && !state.returning;
    // It is drawn higher while the controls are there, so the copy is taken anew when it still can be.
    if (line.gone === undefined && shown(line.box) && read(line.box).text === line.text) line.copy = copyOf(line.box);
    const parent = line.box.parentElement ?? document.body;
    state.layer = make("div", "nuvigo-words", parent);
    state.popup = make("div", "nuvigo-popup", state.layer);
    state.popup.dataset.size = study.settings.size;
    document.documentElement.classList.add("nuvigo-choosing");
    document.documentElement.classList.toggle("nuvigo-in-second", line.box === second());
    // The subtitle is higher while the controls are there.
    if (player.controlsVisible) settle();
    show(line, at);
    hint();
    // The word is on the screen first. The TV's player can take a moment to pause.
    const { layer } = state;
    requestAnimationFrame(() =>
      setTimeout(() => {
        if (state.layer !== layer || !inPlayer()) return;
        if (study.settings.pause && !state.paused) {
          if (!paused()) player.togglePause({ focusControls: false });
          if (study.settings.again) goBack(line);
        }
        settle();
      }),
    );
    return true;
  }

  const paused = () => Boolean(player.getPlaybackControlPaused?.() ?? player.paused);

  /** Nuvio shows its controls when it pauses or goes on. They would cover the words. */
  function settle() {
    player.clearPauseOverlayTimer?.();
    player.dismissPauseOverlay?.();
    player.setControlsVisible(false);
  }

  async function show(line, at) {
    state.line = line;
    state.popup.classList.add("empty");
    state.copy?.remove();
    state.copy = line.copy.cloneNode(true);
    state.words = null;
    state.at = 0;
    state.lift = 0;
    state.layer.prepend(state.copy);
    if (!line.tokens) await split(line);
    if (!state.open || state.line !== line) return;
    if (!line.tokens.length) return void close();
    mark(line);
    const stops = steps(line);
    // A pointer can mean any word, also one that the arrows pass over.
    const index = typeof at === "function" ? at() : at === "rare" ? rarest(line, stops) : at === "last" ? stops[stops.length - 1] : stops[at];
    choose(line.tokens[index] ? index : stops[0]);
    arrange();
  }

  /** The words that left and right stop at. */
  function steps(line) {
    const all = line.tokens.map((_, i) => i);
    const main = study.settings.skip ? all.filter((i) => !line.tokens[i].small) : all;
    return main.length ? main : all;
  }

  function rarest(line, stops) {
    const rank = (i) => line.tokens[i].words[0].rank ?? 0;
    return stops.reduce((best, i) => (rank(i) > rank(best) ? i : best), stops[0]);
  }

  /** Puts every word of the copy into an element of its own. */
  function mark(line) {
    state.words = line.tokens.map(() => []);
    const { pieces } = read(state.copy);
    for (const { node, at } of pieces) {
      const parts = [];
      let done = 0;
      line.tokens.forEach((token, i) => {
        const from = Math.max(token.start - at, done);
        const to = Math.min(token.end - at, node.data.length);
        if (to <= from) return;
        if (from > done) parts.push(node.data.slice(done, from));
        const word = make("span", "nuvigo-word");
        word.textContent = node.data.slice(from, to);
        word.dataset.at = i;
        state.words[i].push(word);
        parts.push(word);
        done = to;
      });
      if (!parts.length) continue;
      if (done < node.data.length) parts.push(node.data.slice(done));
      node.replaceWith(...parts);
    }
  }

  function choose(at) {
    if (at === undefined || !state.words) return;
    for (const word of state.words?.[state.at] ?? []) word.classList.remove("on");
    state.at = at;
    for (const word of state.words[at]) word.classList.add("on");
    state.popup.innerHTML = `<div class="nuvigo-body">${card(state.line.tokens[at])}</div>${study.popupEnd?.() ?? ""}`;
    state.popup.classList.remove("empty");
    state.scroll = 0;
    place();
  }

  function move(step, held) {
    const { line } = state;
    if (!line.tokens) return;
    const stops = steps(line);
    const here = stops.indexOf(state.at);
    const next = here < 0 ? stops.find((i) => (step > 0 ? i > state.at : i < state.at)) ?? stops[0] : stops[here + step];
    if (next !== undefined) return choose(next);
    // Left of the first word is the line before. After the last word the line starts again.
    if (held) return;
    const index = lines.indexOf(line) + step;
    const other = step < 0 ? lines.slice(0, index + 1).reverse().find(hasWords) : lines.slice(index).find(hasWords);
    if (other) show(other, step < 0 ? "last" : 0);
    else if (step > 0) choose(stops[0]);
  }
  const hasWords = (line) => !line.tokens || line.tokens.length > 0;

  function close({ resume = !state.paused } = {}) {
    if (!state.open) return;
    const { line, layer } = state;
    const before = state.paused;
    Object.assign(state, { open: false, line: null, layer: null, popup: null, copy: null, words: null, at: 0 });
    layer?.remove();
    document.documentElement.classList.remove("nuvigo-choosing", "nuvigo-live", "nuvigo-in-second");
    study.hide();
    if (!inPlayer()) return;
    if (resume) {
      if (study.settings.pause && study.settings.again && line) again(line);
      else goOn();
    } else if (before) {
      player.setControlsVisible(true, { focus: true });
    }
  }

  function goOn() {
    if (paused()) player.togglePause({ focusControls: false });
    settle();
  }

  const jumping = () => {
    const { avplaySeekInFlight, video } = shared("core/player/playerController")?.PlayerController ?? {};
    return Boolean(avplaySeekInFlight || video?.seeking);
  };
  const wait = (ms) => new Promise((done) => setTimeout(done, ms));

  // The way back to the start of a line: `open` while its words are, and `done` when the video is there.
  let back = null;
  const LEAST = 1; // second before the place where it stood, which is more than the TV leaves out of the sound

  // How many seconds before the line it asks for. The TV takes the next key picture, which can be behind the line, and
  // one more jump takes seconds. So what was enough for this video is where it begins the next time.
  const LEADS = [1, 4, 11];
  let lead = 0;

  /**
   * Goes back to the start of the line while its words are read, so that nobody waits for it afterwards. The TV only
   * starts at a key picture, the next one after the place that it is asked for. When that is too late, it is asked for
   * a place further back.
   */
  function goBack(line) {
    if (back && back.line.start <= line.start) return Object.assign(back, { open: state.open });
    const own = (back = { line, open: state.open });
    const stood = seconds();
    const enough = Math.max(line.start + 0.3, stood - LEAST);
    own.done = (async () => {
      for (; lead < LEADS.length; lead++) {
        const to = Math.max(0, line.start - LEADS[lead]);
        player.suppressControlsForHiddenSeek?.(3000);
        if (player.seekPlaybackSeconds?.(to) === false) break;
        const end = Date.now() + 5000;
        do await wait(40);
        while (jumping() && Date.now() < end);
        if (back !== own || !inPlayer() || seconds() < enough || !to) break;
        // Somebody waits now. Nothing is missing from here on.
        if (!state.open && seconds() <= stood - 0.3) break;
      }
      lead = Math.min(lead, LEADS.length - 1);
      if (back === own && inPlayer()) settle();
    })();
    return own;
  }

  /** Plays the line again. */
  async function again(line) {
    state.returning = true;
    settle();
    const own = goBack(line);
    own.open = false;
    await own.done;
    state.returning = false;
    if (state.open || back !== own) return;
    back = null;
    if (inPlayer()) goOn();
  }

  // ---- The popup ----

  const SMALL_KANA = /[ゃゅょぁぃぅぇぉゎャュョァィゥェォヮ]/;

  /** Kana with a line over the high part, a short hook where the voice falls, and the number of that place, as dictionaries print it. */
  const accent = (study.accent = (reading, position) => {
    const mora = [];
    for (const c of reading) {
      if (SMALL_KANA.test(c) && mora.length) mora[mora.length - 1] += c;
      else mora.push(c);
    }
    const high = (i) => (position === 0 ? i > 0 : position === 1 ? i === 0 : i > 0 && i < position);
    const kana = mora.map((m, i) => `<i${high(i) ? ` class="high${i === position - 1 ? " drop" : ""}"` : ""}>${escape(m)}</i>`);
    return `${kana.join("")} <small>${position}</small>`;
  });

  /** As many translations as fit into a line. */
  function brief(meaning, most) {
    const out = [];
    let size = 0;
    for (const part of meaning) {
      if (out.length && size + part.length > most) break;
      out.push(part);
      size += part.length + 2;
    }
    return out.join("; ");
  }
  const LINE = 54; // letters in a line of the popup, which is the same for all of its sizes
  const ALL = 8;

  const chip = (text, kind = "") => `<span class="chip ${kind}">${text}</span>`;
  const spoken = (view, reading) => (view.pitch.length ? accent(reading, view.pitch[0]) : "");
  const tongue = () => `lang="${study.language().tag}"`;
  const gist = (view) => view.parts[0]?.senses[0]?.meaning ?? [""];

  /** What one dictionary says. */
  function definition(part, view, { alone, top }) {
    const most = study.settings.meanings;
    // Explained in the language that is learned, in whole sentences.
    const own = part.language === study.learned();
    let senses = part.senses.slice(0, most);
    if (own && most < ALL) {
      // Two short meanings are better than a long one and a half.
      let room = (alone ? 170 : 84) * (study.language().spaced ? 2 : 1);
      senses = senses.filter(({ meaning: [text] }, i) => (room -= text.length) >= 0 || !i);
    }
    const kinds = top ? [view.kind, view.note].filter(Boolean).map((text) => chip(escape(text))) : [];
    const trace = top && view.trace.length ? `<span class="trace">${escape(view.trace.join(" « "))}</span>` : "";
    const list = senses.map((sense, i) => {
      if (own) return `<li>${escape(sense.meaning[0])}</li>`;
      const note = i && sense.note && sense.note !== view.note ? `<em>${escape(sense.note)}</em> ` : "";
      return `<li>${note}${escape(brief(sense.meaning, (senses.length > 1 ? LINE : LINE * 2) - (note ? sense.note.length : 0)))}</li>`;
    });
    return (
      `<div class="definition"><p>${kinds.join("")}${chip(escape(part.id), "dictionary")}${trace}</p>` +
      `<ol${own ? ` ${tongue()}` : ""}${senses.length > 1 ? "" : ' class="one"'}>${list.join("")}</ol></div>`
    );
  }

  /** The word itself. */
  function entry(view) {
    if (view.names) {
      const names = view.names.map((n) => `<li><span ${tongue()}>${escape(n.reading)}</span> <em>${escape(n.kind)}</em></li>`).join("");
      return `<section><header><div><b ${tongue()}>${escape(view.word)}</b></div></header><div class="definition"><p>${chip(escape(view.from), "dictionary")}</p><ol class="one">${names}</ol></div></section>`;
    }
    const kana = view.kana && view.reading;
    const reading = view.reading || view.word;
    const said = spoken(view, reading);
    // A word in kana is its own reading, so it carries the accent itself.
    const above = kana ? escape(view.word) : view.reading ? said || escape(reading) : "";
    const head = kana || !view.reading ? said || escape(reading) : escape(view.word);
    const often = view.frequencies.map((f) => chip(`${escape(f.list)} <b>${f.number.toLocaleString("en-US")}</b>`, "frequency")).join("");
    const listed = view.parts;
    const alone = listed.length === 1 && !view.shorter;
    return (
      `<section><header><div>${above ? `<span class="reading" ${tongue()}>${above}</span>` : ""}<b ${tongue()}${kana || !view.reading ? ' class="reading"' : ""}>${head}</b></div>` +
      `${often ? `<span class="chips">${often}</span>` : ""}</header>` +
      `${listed.map((part, i) => definition(part, view, { alone, top: !i })).join("")}</section>`
    );
  }

  /** What it can be instead, each in a line. */
  function other(view, main) {
    if (view.names) {
      const [first] = view.names;
      return `<div class="other"><b ${tongue()}>${escape(first.reading)}</b> ${escape(first.kind)}</div>`;
    }
    if (study.language().spaced) return `<div class="other"><b ${tongue()}>${escape(view.word)}</b> ${view.kind ? `<em>${escape(view.kind)}</em> ` : ""}${escape(brief(gist(view), 40))}</div>`;
    const reading = view.reading || view.word;
    const word = view.word !== main.word && view.word !== reading && !view.kana ? `<b ${tongue()}>${escape(view.word)}</b> ` : "";
    return `<div class="other">${word}<span class="reading" ${tongue()}>${spoken(view, reading) || escape(reading)}</span>${escape(brief(gist(view), 46))}</div>`;
  }

  function card(token) {
    if (token.html) return token.html;
    const [main, ...all] = token.entries;
    const shorter = all.filter((view) => view.shorter);
    const rest = all.filter((view) => !view.shorter);
    const said = new Set(main.names ? [] : [gist(main)[0]]);
    const others = rest.filter((view) => view.names || (!said.has(gist(view)[0]) && said.add(gist(view)[0])));
    const inner = shorter.map((view) => (view.shorter === "entry" ? entry(view) : other(view, main))).join("");
    return (token.html = entry(main) + inner + others.slice(0, shorter.length ? 2 : 3).map((view) => other(view, main)).join(""));
  }

  /** Where the text of a group is. The element around it can be larger. */
  function textOf(group) {
    const range = document.createRange();
    range.selectNodeContents(group);
    const { left, right, top, bottom } = range.getBoundingClientRect();
    return { left, right, top, bottom, size: parseFloat(getComputedStyle(group).fontSize) || 40 };
  }

  /**
   * The text around the word. Two lines of a subtitle can be drawn as two texts, one above the other, and they
   * belong together. A sign somewhere else in the picture does not.
   */
  function around(word) {
    const own = word.closest(GROUPS);
    const area = textOf(own);
    let rest = [...state.copy.querySelectorAll(GROUPS)].filter((g) => g !== own && g.textContent.trim()).map(textOf);
    for (let found = true; found; ) {
      found = false;
      rest = rest.filter((r) => {
        if (r.top - area.bottom > area.size * 0.8 || area.top - r.bottom > area.size * 0.8) return true;
        area.top = Math.min(area.top, r.top);
        area.bottom = Math.max(area.bottom, r.bottom);
        found = true;
        return false;
      });
    }
    return area;
  }

  /**
   * While the video goes on, the next line comes. It is drawn where it always is, and the line with the marked
   * word makes room: up from the bottom, or down when subtitles are at the top. It stays there, so that nothing
   * jumps while somebody reads. `lift` is how far up it is, and negative when it is down.
   */
  function arrange() {
    const { line, copy } = state;
    if (!state.open || !copy || !state.words) return;
    const next = study.settings.pause
      ? []
      : boxes().filter((box) => {
          if (!shown(box) || (box === line.box && line.gone === undefined)) return false;
          const { text } = read(box);
          return text.trim() && !line.text.includes(text) && !text.includes(line.text);
        });
    document.documentElement.classList.toggle("nuvigo-live", next.length > 0);
    const middle = innerHeight / 2;
    const held = around(state.words[state.at]?.[0] ?? state.words[0][0]);
    const low = (held.top + held.bottom) / 2 + state.lift > middle;
    const there = next.flatMap((box) => [...box.querySelectorAll(GROUPS)].filter((g) => g.textContent.trim()).map(textOf)).filter((r) => (r.top + r.bottom) / 2 > middle === low);
    if (!there.length) return;
    const gap = held.size * 0.4;
    const need = low ? held.bottom + state.lift - Math.min(...there.map((r) => r.top)) + gap : held.top + state.lift - Math.max(...there.map((r) => r.bottom)) - gap;
    if (low ? need <= state.lift : need >= state.lift) return;
    state.lift = need;
    shift(copy, -need);
    if (!state.popup.classList.contains("empty")) place();
  }

  function place() {
    const { popup, words, at } = state;
    const body = popup.firstElementChild;
    const area = popup.parentElement.getBoundingClientRect();
    const word = words[at][0].getBoundingClientRect();
    const { top, bottom } = around(words[at][0]);
    const above = top - area.top > area.bottom - bottom;
    const room = (above ? top - area.top : area.bottom - bottom) - area.height * 0.05;
    const most = Math.min(room, area.height * 0.54);
    popup.style.maxHeight = `${most}px`;
    const width = popup.offsetWidth;
    const edge = area.width * 0.03;
    const left = Math.min(Math.max(word.left + word.width / 2 - width / 2 - area.left, edge), area.width - edge - width);
    popup.style.left = `${left}px`;
    popup.style.top = above ? "auto" : `${bottom - area.top + area.height * 0.014}px`;
    popup.style.bottom = above ? `${area.bottom - top + area.height * 0.014}px` : "auto";
    state.most = Math.max(0, body.scrollHeight - popup.clientHeight);
    popup.classList.toggle("more", state.most > 4);
  }

  function scroll(step, page = state.popup.clientHeight * 0.75) {
    state.scroll = Math.min(Math.max(state.scroll + step * page, 0), state.most);
    state.popup.firstElementChild.style.transform = `translateY(${-state.scroll}px)`;
    state.popup.classList.toggle("more", state.scroll < state.most - 4);
  }

  /** The keys, shown the first few times. */
  function hint() {
    const times = Number(study.settings.hints ?? 0);
    if (times >= 3) return;
    study.set("hints", times + 1);
    const node = make("div", "nuvigo-hint", state.layer);
    node.innerHTML = "<b>◀ ▶</b> words <b>▼</b> more <b>OK</b> " + (study.settings.pause ? "continue" : "close");
  }

  // ---- The remote ----

  const held = new Set();

  function keydown(event) {
    const code = event.keyCode;
    const take = () => {
      held.add(code);
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    if (study.addOpen?.()) return; // it has its own keys
    if (study.panel?.key(event)) return take();
    if (!state.open) {
      if (code !== KEY[study.settings.button] || event.repeat) return;
      const none = empty() && Number(study.settings.explained ?? 0) < 3;
      if (!none && !current()) return;
      const above = code === KEY.up && inPlayer() && player.controlsVisible && player.controlFocusZone === "progress" && player.seekPreviewSeconds == null;
      if (!above && !free()) return;
      take();
      if (none) explain();
      else open();
      return;
    }
    if (!inPlayer()) return close();
    take();
    if (code === KEY.left || code === KEY.right) move(code === KEY.right ? 1 : -1, event.repeat);
    else if (code === KEY.up || code === KEY.down) scroll(code === KEY.down ? 1 : -1);
    else if (event.repeat) return;
    else if (BACK.has(code)) close();
    else if (!study.settings.pause && code !== KEY.ok && [KEY.play, KEY.pause, KEY.toggle].includes(code)) {
      state.paused = false;
      player.togglePause({ focusControls: false });
      settle();
    }
    else if ([KEY.ok, KEY.play, KEY.pause, KEY.toggle].includes(code)) close({ resume: true });
  }

  function keyup(event) {
    if (!held.delete(event.keyCode)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }

  // ---- Start ----

  /** Runs `then` with a screen of Nuvio as soon as its script is there. The screen works without it. */
  study.whenLoaded = (route, then) => {
    const chunks = globalThis.NuvioRouteChunks;
    const careful = (exports) => {
      try {
        then(exports);
      } catch (error) {
        study.report(route, error);
      }
    };
    const known = chunks.getRegistered?.(route);
    if (known) return careful(known);
    const { register } = chunks;
    chunks.register = function (name, exports) {
      const out = register.apply(this, arguments);
      if (name === route) careful(exports);
      return out;
    };
  };

  /** Other dictionaries were chosen: the lines are looked up anew. */
  study.again = () => {
    for (const line of lines) Object.assign(line, { tokens: undefined, work: undefined });
    const { open, line, at } = state;
    if (open) show(line, () => at);
    else if (lines.length) split(lines[lines.length - 1]);
  };

  /** The rules for the forms of words. Chinese has none. */
  const rules = () =>
    new Promise((done, fail) => {
      const language = study.learned();
      if (language === "zh") return done({ conditions: [], transforms: [] });
      // A page from a file has no fetch for files.
      const ask = new XMLHttpRequest();
      ask.open("GET", `${study.folder}/forms-${language}.json`);
      ask.responseType = "json";
      ask.onload = () => (ask.response ? done(ask.response) : fail(new Error("the rules for conjugated words are missing")));
      ask.onerror = () => fail(new Error("the rules for conjugated words cannot be read"));
      ask.send();
    });

  /** The first language since the start. */
  async function begin() {
    const language = study.learned();
    const own = new study.Dictionary(await rules(), study.store.read);
    const list = await study.store.list();
    if (dictionary || !study.learns()) return;
    if (language !== study.learned()) return begin();
    study.dictionary = dictionary = own;
    study.dictionaries = list;
    await own.use(list);
    study.redraw();
    for (const { box } of watched.values()) remember(box);
    setTimeout(() => own.warm().catch(() => {}), 4000);
    setTimeout(() => study.store.tidy().catch((error) => study.report("tidy", error)), 20000);
  }

  /** Another language is learned now. */
  study.languageChanged = async () => {
    close({ resume: false });
    lines.length = 0;
    if (!study.learns()) {
      await dictionary?.use([]);
      return study.redraw();
    }
    if (!dictionary) return begin();
    const language = study.learned();
    const next = await rules();
    if (language !== study.learned()) return;
    dictionary.speak(next);
    await dictionary.use(study.dictionaries);
    for (const { box } of watched.values()) remember(box);
    study.redraw();
  };

  Object.assign(study, { shared, escape, make, shift, open, close, move, choose, scroll, current, empty, free, inPlayer, paused, player: () => player, steps, place });

  study.startWords = async () => {
    addEventListener("keydown", keydown, true);
    addEventListener("keyup", keyup, true);
    study.whenLoaded("player", ({ PlayerScreen }) => {
      player = PlayerScreen;
      keepWhilePaused();
      askForText();
      const { cleanup } = player;
      player.cleanup = function () {
        close({ resume: false });
        back = null;
        lead = 0;
        return cleanup.apply(this, arguments);
      };
      setInterval(() => {
        if (!inPlayer()) return;
        watch();
        // The end of the video can come while its words are still open.
        if (state.open && !study.settings.pause && BUSY_NOW.some((name) => player[name]?.() === true)) close({ resume: false });
      }, 700);
    });
    if (study.unasked) {
      // Dictionaries from before there was a choice are Japanese, too.
      if (!study.learns() && (await study.store.list()).length) study.set("language", "ja");
      else if (study.android) study.preferSubtitles("none", study.learned());
    }
    if (study.learns()) await begin();
    study.ready = true;
    study.redraw();
  };
})();
