// A second subtitle at the other end of the picture, for Android. It has the names of tv/app/second.js, which the other
// study tools know. The player of Android reads all tracks of an MKV file along with the video, so Kotlin has the
// lines of each one (StudyLines.kt) and asks nobody for them. Only the subtitle of an addon is a file of its own.
//
// Kotlin says which tracks there are (`Nuvigo.tracks`) and what is said now (`Nuvigo.second`). It hears from "second"
// which track we want, and from "state" when we draw the first subtitle too, because that one has to be at the top.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const { classList } = document.documentElement;
  const LATER = /sign|song|commentary|sdh|\bcc\b|closed/i;
  const KEPT = "nuvigo.second";
  const STEP = 100; // milliseconds for a press of left or right
  const MOST = 180000;

  const node = document.createElement("div");
  node.id = "nuvigoSecondSubtitles";
  node.className = "player-html-subtitles nuvigo-second hidden";
  document.getElementById("playerHtmlSubtitles").after(node);

  // `choice` is a track that somebody has chosen, and `delay` are milliseconds, later when above zero.
  const now = { video: "", id: "", language: "", title: "", node, choice: null, delay: 0, failed: new Set() };
  study.second = now;
  let all = [];

  const main = () => all.find((t) => t.selected);

  function kept() {
    try {
      const list = JSON.parse(localStorage.getItem(KEPT));
      return Array.isArray(list) ? list : [];
    } catch (_) {
      return [];
    }
  }
  /** The track and its delay are kept for each video. */
  function keep() {
    if (!now.video) return;
    const others = kept().filter((k) => k.video !== now.video);
    const own = now.choice || now.delay ? [{ video: now.video, id: now.choice ?? now.id, chosen: Boolean(now.choice), delay: now.delay }] : [];
    localStorage.setItem(KEPT, JSON.stringify([...own, ...others].slice(0, 200)));
  }

  /** The most likely ones come first: those in the file fit the video. */
  const order = (t) => (t.source === "addon" ? 2 : 0) + (LATER.test(t.title) ? 1 : 0);
  function fitting() {
    const ready = all.filter((t) => !t.selected && !t.forced && !now.failed.has(t.id));
    const code = study.secondLanguages(now.main()).find((code) => ready.some((t) => study.isIn(t.language, code)));
    return ready
      .filter((t) => code && study.isIn(t.language, code))
      .map((t, i) => [t, i])
      .sort(([a, i], [b, k]) => order(a) - order(b) || i - k)
      .map(([t]) => t);
  }

  let told = "";
  function look() {
    const list = study.settings.second && study.learns() ? fitting() : [];
    // It stays the same one while the list grows, unless a better kind is found.
    const track = list.find((t) => t.id === now.choice) ?? list.find((t) => t.id === now.id && t.source === list[0].source) ?? list[0];
    if ((track?.id ?? "") !== now.id) {
      const before = track && kept().find((k) => k.video === now.video && k.id === track.id);
      Object.assign(now, { id: track?.id ?? "", language: track?.language ?? "", title: track?.title ?? "", delay: Number(before?.delay) || 0 });
      draw("");
    }
    classList.toggle("nuvigo-original-top", Boolean(now.id) && study.settings.original === "top");
    const wish = JSON.stringify({ id: now.id, delay: now.delay });
    if (wish !== told) globalThis.NuvigoApp?.tell("second", (told = wish));
    globalThis.Nuvigo.state();
    study.redraw?.();
  }

  function draw(text) {
    if (node.textContent === text) return;
    node.replaceChildren();
    node.classList.toggle("hidden", !text);
    if (!text) return;
    const cue = study.make("div", "player-html-subtitle-cue", node);
    study.make("span", "player-html-subtitle-glyphs", cue).textContent = text;
  }

  // ---- What Kotlin says ----

  Object.assign(globalThis.Nuvigo, {
    /** `list` has { id, source, language, title, forced, selected } for each track that we can read, and the first one. */
    tracks(video, list) {
      if (video !== now.video) {
        const before = kept().find((k) => k.video === video);
        Object.assign(now, { video, id: "", choice: before?.chosen ? before.id : null, delay: 0 });
        now.failed.clear();
        draw("");
      }
      all = list;
      look();
    },
    second: (text) => draw(text ?? ""),
    /** An addon's file could not be read, so another one is taken. */
    secondFailed(id) {
      now.failed.add(id);
      look();
    },
    /** Something of Nuvio's is over the video, and ours would lie on top of it. The controls of a TV are `low`: they leave the top free. */
    covered(on, low = false) {
      classList.toggle("nuvigo-covered", on && !low);
      classList.toggle("nuvigo-covered-low", on && low);
    },
  });

  // ---- What the study tools ask ----

  /** Whether the first subtitle is drawn by us, at the top. */
  now.drawsFirst = () => classList.contains("nuvigo-original-top");
  /** Words are looked up in the main subtitle. In this one when only it is known to be in the language that is learned. */
  now.hasWords = () => Boolean(now.id && study.inLearned(now.language)) && study.inLearned(now.main()) !== true;
  /** The language of the first subtitle, "off" when it is switched off, or nothing before there are any. */
  now.main = () => (main() ? main().language : all.length ? "off" : undefined);
  study.preferSubtitles = (before, now) => globalThis.NuvigoApp?.tell("language", JSON.stringify({ before, now }));
  /** Nuvio chooses the subtitle by this, also before the page is there the next time. */
  study.tellChoice = () => globalThis.NuvigoApp?.tell("choice", JSON.stringify({ language: study.settings.language, choose: study.settings.choose }));
  study.tellChoice();
  now.hasVideo = () => all.length > 0;
  now.setDelay = (ms) => {
    now.delay = Math.min(MOST, Math.max(-MOST, Math.round(ms) || 0));
    keep();
    look();
  };
  study.nextSecond = () => {
    const list = fitting();
    if (list.length < 2) return;
    now.choice = list[(list.findIndex((t) => t.id === now.id) + 1) % list.length].id;
    now.id = "";
    look();
    keep();
  };
  study.secondChanged = (key) => {
    if (key === "secondLanguage") {
      now.choice = null;
      keep();
    }
    if (key !== "original") now.failed.clear();
    look();
  };
  now.rows = () =>
    now.id
      ? [{ id: "secondDelay", title: "Its delay", about: "Left and right. Above zero it comes later", value: `${now.delay > 0 ? "+" : ""}${(now.delay / 1000).toFixed(1)} s`, act: () => now.setDelay(0), step: (way) => now.setDelay(now.delay + way * STEP) }]
      : [];
})();
