// Cards for AnkiMobile, the Anki of iPhones and iPads. It has no door for other apps as AnkiDroid has, only links that
// open it: https://docs.ankiweb.net/ankimobile/url-schemes. So this answers what anki.js asks, as StudyAnki.kt does on
// Android. The app opens the links (StudyPage.ios.kt), and tells which ones have come back.
//
// AnkiMobile says once which decks and note types there are, after asking the user, and that is kept here. It never says
// which tags or words it has. When it has a word already it stays open with a message, and nothing comes back.
(() => {
  "use strict";
  if (!globalThis.NuvigoKind.ios) return;
  const STORE = "nuvigo.ankimobile"; // { decks: [name], notes: [{ name, fields: [name] }] }
  const BACK = "nuvigo://anki?"; // and "info=" or "added=" with a number of ours
  const app = globalThis.NuvigoApp;
  const { anki: open } = app;
  const NOTHING = "AnkiMobile has not said which decks and note types there are";
  // The questions behind the links that are open, by the number in them: [id, what to say when nothing comes back, how
  // many milliseconds after its end]. An iPhone asks the user before an app reads what another has left for it.
  const waiting = new Map();
  const asked = new Set(); // all of these numbers. The settings over a video are a second page, which hears of the links, too
  const answer = (id, said) => globalThis.Nuvigo.answer(id, said);

  const link = (what, about) => `anki://x-callback-url/${what}?${about.map(([key, value]) => `${encodeURIComponent(key)}=${encodeURIComponent(value)}`).join("&")}`;
  const has = () => {
    try {
      return JSON.parse(localStorage.getItem(STORE));
    } catch (_) {
      return null;
    }
  };

  const actions = {
    state: (id) => answer(id, { installed: true, allowed: Boolean(has()), tags: [], ...has() }),
    allow(id) {
      const own = `${Date.now()}${id}`;
      waiting.set(own, [id, NOTHING, 9000]);
      asked.add(own);
      open(id, link("infoForAdding", [["x-success", `${BACK}info=${own}`]]));
    },
    add(id, { deck, note, tag, fields, sound }) {
      const own = `${Date.now()}${id}`;
      waiting.set(own, [id, "AnkiMobile has not said that it is added", 2500]);
      // It loads the recording itself, when its address ends like the name of one.
      const all = sound ? { ...fields, [sound.field]: `${sound.address}${/\.(mp3|wav)$/.test(sound.address) ? "" : "&name=.mp3"}` } : fields;
      const texts = Object.entries(all).filter(([, text]) => text);
      open(id, link("addnote", [["type", note], ["deck", deck], ...texts.map(([field, text]) => [`fld${field}`, text]), ...(tag ? [["tags", tag]] : []), ["x-success", `${BACK}added=${own}`]]));
    },
    show(id, { search }) {
      open(id, link("search", [["query", search]]));
      answer(id, {});
    },
  };
  app.anki = (id, json) => {
    const { action, ...about } = JSON.parse(json);
    // Not at once, as from Android.
    setTimeout(() => (actions[action] ? actions[action](id, about) : answer(id, { error: "unknown" })));
  };

  globalThis.Nuvigo.ankiMobile = {
    /** A link of ours, and the text that AnkiMobile has left on the clipboard for "info". */
    back(link, text) {
      const [what, own] = link.slice(link.indexOf("?") + 1).split("=");
      const [id] = waiting.get(own) ?? [];
      waiting.delete(own);
      if (what === "info") {
        try {
          const { decks, notetypes } = JSON.parse(text);
          localStorage.setItem(STORE, JSON.stringify({ decks: decks.map((deck) => deck.name), notes: notetypes.map(({ name, fields }) => ({ name, fields: fields.map((field) => field.name) })) }));
        } catch (_) {
          return void (id && answer(id, { error: NOTHING }));
        }
        if (!asked.has(own)) return;
        // It is only asked when somebody wants cards, also if they took a while to allow it.
        const study = globalThis.NuvigoTV;
        study.set("anki", true);
        void study.lookAtAnki();
      }
      if (id) answer(id, { added: true });
    },
    /** No app has taken the link. */
    missing(id) {
      for (const [own, [other]] of waiting) if (other === id) waiting.delete(own);
      answer(id, { error: "Needs the app AnkiMobile on this device" });
    },
    /** Our app is in front again. Somebody can come back by hand, too, and then no link does. */
    here() {
      for (const [own, [id, error, moment]] of waiting) setTimeout(() => waiting.delete(own) && answer(id, { error }), moment);
    },
  };
})();
