// Cards for AnkiDroid, and for AnkiMobile on an iPhone (mobile/app/ankimobile.js). Off until somebody switches them on
// in the settings.
//
// On a TV the popup of a word has a button for them. Up leads to it and OK presses it, and holding OK on a word does the
// same at once. On phones every entry has one (mobile/app/popup.js).
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const iphone = Boolean(globalThis.NuvigoKind?.ios);
  const APP = iphone ? "AnkiMobile" : "AnkiDroid";
  const OWN = "Nuvigo"; // the deck and the note type that AnkiDroid makes when they are chosen and not there
  const HOLD = 450; // milliseconds
  const PATIENCE = 20000; // milliseconds. AnkiDroid may have to start first
  const waiting = new Map();
  let last = 0;
  let known = null; // what it has: { installed, allowed, decks, notes, tags }

  const ask = (action, more = {}) =>
    new Promise((done, fail) => {
      last += 1;
      waiting.set(last, (answer) => (answer.error ? fail(new Error(answer.error)) : done(answer)));
      const own = last;
      // AnkiMobile covers the screen until it is done, however long that takes.
      if (!iphone) setTimeout(() => globalThis.Nuvigo.answer(own, { error: `${APP} does not answer` }), PATIENCE);
      NuvigoApp.anki(own, JSON.stringify({ action, ...more }));
    });
  globalThis.Nuvigo.answer = (id, answer) => {
    waiting.get(id)?.(answer);
    waiting.delete(id);
  };

  study.settings.ankiDeck ??= OWN;
  study.settings.ankiNote ??= OWN;
  study.settings.ankiTag ??= "nuvigo";
  study.settings.ankiNames ??= []; // the user's own names for shows in that tag: [[name in Nuvio, name in the tag]]
  study.settings.ankiShow ??= ""; // what was played last. On a phone the settings are a page of their own, without the video

  async function look() {
    known = await ask("state").catch((error) => ({ problem: error.message }));
    if (iphone && known.notes?.length) settle();
    study.redraw?.();
    return known;
  }
  study.lookAtAnki = look;

  /** AnkiMobile makes no deck and no note type for others, so the first deck is taken and the note type that fits best. */
  function settle() {
    const { ankiDeck, ankiNote } = study.settings;
    if (known.decks.length && !known.decks.includes(ankiDeck)) study.set("ankiDeck", known.decks[0]);
    if (known.notes.some((note) => note.name === ankiNote)) return;
    const fits = ({ fields }) => Object.values(FIELDS).filter((names) => fields.some((field) => names.test(field))).length;
    study.set("ankiNote", known.notes.reduce((best, note) => (fits(note) > fits(best) ? note : best)).name);
  }

  // ---- The tag ----

  // {show} at its end becomes what plays, by the rules of src/tags.rs in the version for computers: a change belongs into both.
  const SHOW = "{show}";
  const CUTS = [": ", " - ", " – ", " ~", " (", "："]; // before the second half of a name
  const forShows = () => study.settings.ankiTag.endsWith(SHOW);
  const above = () => study.settings.ankiTag.slice(0, -SHOW.length);
  /** Without what people write differently: case, spaces and signs. */
  const plain = (name) => name.replace(/[^\p{Alphabetic}\p{N}]/gu, "").toLowerCase();
  /** Anki ends a tag at a space, and "::" begins the next level. */
  const part = (name) => name.replace(/::/g, ":").replace(/"/g, "").split(/[\s\u2800]+/).filter(Boolean).join("_");
  const half = (name) => name.slice(0, Math.min(name.length, ...CUTS.map((cut) => name.indexOf(cut)).filter((at) => at > 0)));
  /** The names that Anki has at this place: "Frieren" for "anime::Frieren". */
  const there = () => (known?.tags ?? []).filter((tag) => tag.startsWith(above())).map((tag) => tag.slice(above().length)).filter((name) => name && !name.includes("::"));

  /** A show that has cards already keeps its name there, however it is written. */
  function usual(show) {
    const all = there();
    const called = (name) => plain(name) && all.find((other) => plain(other) === plain(name));
    return called(show) || called(half(show)) || part(show);
  }
  const nameOf = (show) => new Map(study.settings.ankiNames).get(show) ?? usual(show);
  /** Empty when the tag asks for the show and nothing plays that has a name. */
  const tagFor = (show) => (!forShows() ? study.settings.ankiTag : show.trim() && above() + nameOf(show));

  const { video } = globalThis.Nuvigo;
  globalThis.Nuvigo.video = (about) => {
    video(about);
    if (about?.title && about.title !== study.settings.ankiShow) study.set("ankiShow", about.title);
  };

  // ---- The settings ----

  /** One tag for all cards, or one for each show, at the places where Anki has the most of them. */
  function tags() {
    const places = new Map();
    for (const tag of known.tags ?? []) {
      const place = tag.slice(0, tag.lastIndexOf("::") + 2);
      if (tag.includes("::")) places.set(place, (places.get(place) ?? 0) + 1);
    }
    const largest = [...places].sort((a, b) => b[1] - a[1]).slice(0, 12).map(([place]) => place + SHOW);
    return [...new Set(["nuvigo", ...largest, `nuvigo::${SHOW}`, SHOW, study.settings.ankiTag])].map((tag) => [tag, tag || "None"]);
  }
  const typed = (text) => text.trim().split(/\s+/).join("_");
  /** A phone has a keyboard, so there it can be any other one. */
  const writeTag = () => study.write({ title: "Tag", about: `${SHOW} at its end becomes the name of what plays, as in “anime::${SHOW}”.`, value: study.settings.ankiTag, take: (text) => study.set("ankiTag", typed(text)) });

  let listed = false; // whether the names below are shown
  /** Another name for the show, without typing: the first half of it, or one that Anki has. */
  function names() {
    const show = study.settings.ankiShow;
    if (!forShows() || !show) return [];
    const title = "Name of this show";
    const now = nameOf(show);
    const all = [...new Set([now, part(show), part(half(show)), ...there().sort()])];
    const about = `“${show}” gets ${above()}${now}`;
    if (all.length < 2 && !study.phone) return [{ info: title, about }];
    const take = (name) => {
      const own = new Map(study.settings.ankiNames);
      if (name === usual(show)) own.delete(show);
      else own.set(show, name);
      study.set("ankiNames", [...own]);
      listed = false;
    };
    const list = () => {
      listed = !listed;
      if (!listed) return;
      // It begins below this row, which can be at the end of the screen.
      study.redraw();
      if (study.phone) document.querySelector(".nuvigo-panel").scrollBy({ top: innerHeight / 3, behavior: "smooth" });
      else study.panel.key({ keyCode: 40 });
    };
    const rows = all.map((name) => ({ id: `name:${name}`, title: name, value: name === now ? "✓" : "", act: () => take(name) }));
    if (study.phone) rows.push({ id: "name", title: "Write another name", act: () => study.write({ title, about: `For “${show}”, after “${above()}”.`, value: now, take: (text) => text.trim() && take(part(text)) }) });
    return [{ id: "ankiShow", title, about: `${about}. ${study.phone ? "Tap" : "Press OK"} for another name`, act: list }, ...(listed ? rows : [])];
  }
  const { open } = study.panel;
  study.panel.open = (...about) => {
    listed = false;
    open(...about);
  };

  async function change() {
    if (study.settings.anki) return study.set("anki", false);
    const { installed, allowed } = await look();
    if (!installed) return;
    study.set("anki", true);
    if (allowed) return;
    try {
      await ask("allow");
    } catch (error) {
      study.set("anki", false);
      known = { problem: error.message };
      return;
    }
    for (let i = 0; i < 60 && !known.allowed; i++) {
      await new Promise((done) => setTimeout(done, 1000));
      await look();
    }
  }

  /** Rows for the settings page. */
  study.more = () => {
    if (!known) void look();
    const on = Boolean(study.settings.anki);
    const how = iphone ? "The + beside a word makes a card in AnkiMobile, which opens for it and comes back" : study.phone ? "The + beside a word makes a card in AnkiDroid" : "The + in the popup makes a card in AnkiDroid. Up leads to it, or hold OK on a word";
    const about = !known ? "One moment…" : known.problem || (!known.installed ? `Needs the app ${APP} on this device` : on && !known.allowed ? `${APP} does not let Nuvigo in yet. Switch this off and on to be asked again` : how);
    const list = [{ group: "Anki" }, { id: "anki", title: "Make cards", about, on, flip: change }];
    if (!on || !known?.allowed) return list;
    const choices = (all) => [...new Set([...(iphone ? [] : [OWN]), ...all])].map((name) => [name, name]);
    return [
      ...list,
      { key: "ankiDeck", title: "Deck", values: choices(known.decks) },
      { key: "ankiNote", title: "Note type", about: matched(), values: choices(known.notes.map((n) => n.name)) },
      { key: "ankiTag", title: "Tag", about: "{show} becomes the name of what plays", values: tags(), write: study.phone && writeTag },
      ...names(),
      ...(iphone ? [{ id: "ankiAgain", title: "Read the decks again", about: "After a change of the decks or note types in AnkiMobile", act: () => ask("allow").catch(() => {}) }] : []),
    ];
  };

  // ---- The card ----

  const FIELDS = {
    word: /^(word|expression|vocab\w*|kanji|term|front|単語|表現|言葉)/i,
    reading: /(reading|furigana|kana|読み)/i,
    meaning: /(meaning|definition|glossary|gloss|english|translation|back|意味)/i,
    sentence: /(sentence|context|example|例文|文)/i,
    pitch: /(pitch|accent|アクセント)/i,
    frequency: /(freq|rank|頻度)/i,
  };

  /** Which of our texts goes into which field. Each is used once, and a note type with other names gets word and meaning. */
  function fit(fields) {
    const out = {};
    const left = new Set(Object.keys(FIELDS));
    for (const field of fields) {
      const kind = [...left].find((k) => FIELDS[k].test(field) && (k !== "word" || !/(audio|sound)/i.test(field)) && !/(audio|sound|picture|image)/i.test(field));
      if (!kind) continue;
      out[field] = kind;
      left.delete(kind);
    }
    if (left.has("word")) {
      if (out[fields[0]]) left.add(out[fields[0]]);
      out[fields[0]] = "word";
    }
    if (left.has("meaning") && fields[1] && !out[fields[1]]) out[fields[1]] = "meaning";
    return out;
  }
  const fieldsOf = (name) => known?.notes?.find((n) => n.name === name)?.fields ?? ["Word", "Reading", "Meaning", "Sentence", "Pitch", "Frequency"];
  const matched = () =>
    Object.entries(fit(fieldsOf(study.settings.ankiNote)))
      .map(([field, kind]) => (field.toLowerCase() === kind ? field : `${field}: ${kind}`))
      .join(", ");

  /** What a card of one of the entries of the marked word can have. */
  function texts(view) {
    const { line, at } = study.state;
    const token = line.tokens[at];
    const html = study.escape;
    const { start } = token;
    // The other entries can be of a shorter word, and then only that is marked in the sentence: 年齢 of 年齢確認.
    const piece = view === token.entries[0] ? "" : [view.word, view.reading].find((text) => text && token.text.startsWith(text));
    const end = piece ? start + piece.length : token.end;
    const sentence = `${html(line.text.slice(0, start))}<b>${html(line.text.slice(start, end))}</b>${html(line.text.slice(end))}`.replace(/\n/g, "<br>");
    if (view.names) return { word: view.word, reading: view.names[0].reading, meaning: view.names.map((n) => html(n.kind)).join(", "), sentence, pitch: "", frequency: "" };
    const most = study.settings.meanings;
    const kind = study.language().spaced && view.kind ? `<i>${html(view.kind)}</i>` : "";
    const meaning = kind + view.parts
      .map((part) => `<ul>${part.senses.slice(0, most).map((sense) => `<li>${html(sense.meaning.join("; "))}</li>`).join("")}</ul>`)
      .join("");
    return {
      word: view.word,
      // Where words have no reading, the kind is worth knowing: "noun, feminine".
      reading: view.reading || (study.language().spaced ? "" : view.word),
      meaning,
      sentence,
      pitch: view.pitch.map((p) => `[${p}]`).join(" "),
      frequency: view.frequencies.map((f) => `${html(f.list)} ${f.number}`).join(", "),
    };
  }

  /** These texts in the fields of the note type that is chosen. */
  const filled = (texts) => Object.fromEntries(Object.entries(fit(fieldsOf(study.settings.ankiNote))).map(([field, kind]) => [field, texts[kind]]));

  // What became of words: "busy" while a card is made, and "known" when Anki has one.
  const cards = new Map();
  const keyOf = (view) => `${view.word}\t${view.reading || view.names?.[0].reading || ""}`;
  study.cardState = (view) => cards.get(keyOf(view)) ?? "";

  /** Finds out which of these words Anki has already. AnkiMobile does not tell. */
  study.findCards = async (views) => {
    const left = views.filter((view) => !study.cardState(view));
    if (iphone || !left.length || !study.state.open) return;
    const all = left.map(texts); // now, as somebody can go on to another word while Anki is asked
    if (!known?.notes) await look();
    if (!known.notes) return;
    const first = fieldsOf(study.settings.ankiNote)[0];
    const { have } = await ask("have", { note: study.settings.ankiNote, texts: all.map((one) => filled(one)[first] ?? "") });
    left.forEach((view, i) => have[i] && !study.cardState(view) && cards.set(keyOf(view), "known"));
  };

  /** Makes a card of an entry of the marked word. Returns what to say about it: { text, wrong }. */
  study.makeCard = async (view) => {
    const before = study.cardState(view);
    const all = texts(view);
    const show = study.watching()?.title ?? "";
    cards.set(keyOf(view), "busy");
    try {
      if (!known?.notes) await look();
      const tag = tagFor(show);
      const answer = await ask("add", { deck: study.settings.ankiDeck, note: study.settings.ankiNote, tag, fields: filled(all) });
      if (!answer.known && tag) known.tags = [...new Set([...(known.tags ?? []), tag])];
      cards.set(keyOf(view), "known");
      return { text: answer.known ? `${view.word} is in Anki already` : `${view.word} is in Anki now${forShows() && tag ? ` · ${tag}` : ""}` };
    } catch (error) {
      cards.set(keyOf(view), before);
      return { text: `No card: ${error.message}`, wrong: true };
    }
  };
  if (study.phone) return;

  // ---- The button on a TV, and holding OK ----

  const [OK, UP, DOWN] = [13, 38, 40];
  const ICONS = { "": '<path d="M12 5v14M5 12h14"/>', busy: '<path d="M12 4a8 8 0 1 1-8 8"/>', known: '<path d="m5.5 12.5 4.5 4.5 9-9.5"/>' };
  const first = () => study.state.line?.tokens?.[study.state.at]?.entries[0];
  let marked = false; // the button

  function draw() {
    const node = study.state.popup?.querySelector(".nuvigo-add");
    if (!node || !first()) return;
    const now = study.cardState(first());
    node.className = `nuvigo-add ${now}${marked ? " on" : ""}`;
    node.innerHTML = `<i>▲</i><svg viewBox="0 0 24 24">${ICONS[now]}</svg>Anki`;
  }
  study.popupEnd = () => {
    const { popup, layer } = study.state;
    marked = false;
    popup.classList.toggle("cards", study.settings.anki);
    popup.classList.remove("scrolled");
    if (!study.settings.anki) return "";
    const view = first();
    queueMicrotask(() => {
      draw();
      // The keys that words.js shows the first few times.
      const hint = layer.querySelector(".nuvigo-hint:not(.nuvigo-said, .cards)");
      hint?.classList.add("cards");
      hint?.insertAdjacentHTML("beforeend", " <b>▲</b> Anki");
    });
    // Not for every word that the marker only passes.
    setTimeout(() => first() === view && study.findCards([view]).then(draw, () => {}), 300);
    return '<div class="nuvigo-add"></div>';
  };

  function say({ text, wrong }) {
    const { layer } = study.state;
    if (!layer) return;
    layer.querySelector(".nuvigo-said")?.remove();
    const node = study.make("div", `nuvigo-hint nuvigo-said${wrong ? " wrong" : ""}`, layer);
    node.textContent = text;
    setTimeout(() => node.remove(), 2600);
  }

  async function add() {
    const view = first();
    if (!view || study.cardState(view) === "busy") return;
    const made = study.makeCard(view);
    draw();
    say(await made);
    // The next OK goes on with the video again.
    if (first() === view) marked = false;
    draw();
  }

  const { key } = globalThis.Nuvigo;
  let hold = 0;
  let done = false; // this press of OK has made a card
  globalThis.Nuvigo.key = (code, down, repeat) => {
    const { state } = study;
    if (!study.settings.anki || !(state.open || hold)) return key(code, down, repeat);
    if (code === OK && down) {
      if (repeat || hold) return;
      done = marked;
      if (marked) return void add();
      hold = setTimeout(() => {
        done = true;
        void add();
      }, HOLD);
      return;
    }
    if (code === OK) {
      clearTimeout(hold);
      hold = 0;
      if (done) return;
      key(code, true, false);
      return key(code, false, false);
    }
    if (down && !repeat && (marked ? code === DOWN : code === UP && !state.scroll && first())) {
      marked = !marked;
      return draw();
    }
    if (marked && (code === UP || code === DOWN)) return;
    key(code, down, repeat);
    // The button is at the top, where Up leads first.
    state.popup?.classList.toggle("scrolled", state.scroll > 0);
  };
})();
