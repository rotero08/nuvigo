// Cards for AnkiDroid: holding OK on a word makes one. Off until somebody switches it on in the settings.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const OWN = "Nuvigo"; // the deck and the note type that are made when they are chosen and not there
  const HOLD = 450; // milliseconds
  const PATIENCE = 20000; // milliseconds. AnkiDroid may have to start first
  const waiting = new Map();
  let last = 0;
  let known = null; // what AnkiDroid has: { installed, allowed, decks, notes, tags }

  const ask = (action, more = {}) =>
    new Promise((done, fail) => {
      last += 1;
      waiting.set(last, (answer) => (answer.error ? fail(new Error(answer.error)) : done(answer)));
      const own = last;
      setTimeout(() => globalThis.Nuvigo.answer(own, { error: "AnkiDroid does not answer" }), PATIENCE);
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
    study.redraw?.();
    return known;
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
    return [...new Set(["nuvigo", ...largest, `nuvigo::${SHOW}`, SHOW, study.settings.ankiTag])].map((tag) => [tag, tag]);
  }

  let listed = false; // whether the names below are shown
  /** Another name for the show, without typing: the first half of it, or one that Anki has. */
  function names() {
    const show = study.settings.ankiShow;
    if (!forShows() || !show) return [];
    const title = "Name of this show";
    const now = nameOf(show);
    const all = [...new Set([now, part(show), part(half(show)), ...there().sort()])];
    const about = `“${show}” gets ${above()}${now}`;
    if (all.length < 2) return [{ info: title, about }];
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
    await ask("allow");
    for (let i = 0; i < 60 && !known.allowed; i++) {
      await new Promise((done) => setTimeout(done, 1000));
      await look();
    }
  }

  /** Rows for the settings page. */
  study.more = () => {
    if (!known) void look();
    const on = Boolean(study.settings.anki);
    const about = !known
      ? "One moment…"
      : known.problem || (!known.installed ? "Needs the app AnkiDroid on this device" : on && !known.allowed ? "AnkiDroid does not let Nuvigo in yet. Switch this off and on to be asked again" : study.phone ? "The button “+ Anki” beside a word makes a card in AnkiDroid" : "Hold OK on a word to make a card in AnkiDroid");
    const list = [{ group: "Anki" }, { id: "anki", title: "Make cards", about, on, flip: change }];
    if (!on || !known?.allowed) return list;
    const choices = (all) => [...new Set([OWN, ...all])].map((name) => [name, name]);
    return [
      ...list,
      { key: "ankiDeck", title: "Deck", values: choices(known.decks) },
      { key: "ankiNote", title: "Note type", about: matched(), values: choices(known.notes.map((n) => n.name)) },
      { key: "ankiTag", title: "Tag", about: "{show} becomes the name of what plays", values: tags() },
      ...names(),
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

  function texts() {
    const { line, at } = study.state;
    const token = line.tokens[at];
    const view = token.entries[0];
    const html = study.escape;
    const start = token.start;
    const sentence = `${html(line.text.slice(0, start))}<b>${html(line.text.slice(start, token.end))}</b>${html(line.text.slice(token.end))}`.replace(/\n/g, "<br>");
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

  function say(text, wrong) {
    const { layer } = study.state;
    if (!layer) return;
    layer.querySelector(".nuvigo-said")?.remove();
    const node = study.make("div", `nuvigo-hint nuvigo-said${wrong ? " wrong" : ""}`, layer);
    node.textContent = text;
    setTimeout(() => node.remove(), 2600);
  }

  let busy = false;
  async function add() {
    if (busy) return;
    busy = true;
    try {
      if (!known?.notes) await look();
      const have = texts();
      const fields = Object.fromEntries(Object.entries(fit(fieldsOf(study.settings.ankiNote))).map(([field, kind]) => [field, have[kind]]));
      const tag = tagFor(study.watching()?.title ?? "");
      const answer = await ask("add", { deck: study.settings.ankiDeck, note: study.settings.ankiNote, tag, fields });
      if (!answer.known && tag) known.tags = [...new Set([...(known.tags ?? []), tag])];
      say(answer.known ? `${have.word} is in Anki already` : `${have.word} is in Anki now${forShows() && tag ? ` · ${tag}` : ""}`);
    } catch (error) {
      say(`No card: ${error.message}`, true);
    }
    busy = false;
  }

  // ---- Holding OK ----

  const { key } = globalThis.Nuvigo;
  let hold = 0;
  let done = false;
  globalThis.Nuvigo.key = (code, down, repeat) => {
    if (code !== 13 || !study.settings.anki || !(study.state.open || hold)) return key(code, down, repeat);
    if (down) {
      if (repeat || hold) return;
      done = false;
      hold = setTimeout(() => {
        done = true;
        void add();
      }, HOLD);
      return;
    }
    clearTimeout(hold);
    hold = 0;
    if (done) return;
    key(code, true, false);
    key(code, false, false);
  };
  study.makeCard = add;
})();
