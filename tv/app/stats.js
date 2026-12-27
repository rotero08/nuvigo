// The settings for what advice.js recommends and counts, the connection to Jiten, and what that script needs in a page.
// All of it is off until somebody switches it on, also when their accounts are connected.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const NT = "NihongoTracker";
  const { onOff } = study;
  const own = (key) => study.settings[key];
  const chosen = (all) => Object.entries(all).filter(([key]) => own(key)).map(([, name]) => name);
  const ROWS = { adviceBoth: "both", adviceLikely: "level", adviceSeen: "seen", adviceBeginner: "beginner", adviceEasy: "easy", adviceAverage: "average", adviceHard: "hard", adviceExpert: "expert" };

  /** The settings in the words of advice.js. */
  study.adviceOwn = () => {
    const japanese = study.learned() === "ja";
    return {
      places: study.places,
      keys: { jiten: own("jitenKey"), nihongotracker: own("trackKey") },
      rows: { on: japanese && own("adviceOn"), show: chosen(ROWS), level: own("adviceLevel"), harder: own("adviceHarder"), from: own("adviceFrom"), kinds: chosen({ adviceAnime: "anime", adviceDramas: "drama", adviceFilms: "film" }) },
      numbers: { on: japanese && own("homeStats"), show: chosen({ statsLevel: "level", statsStreak: "streak", statsWeek: "week", statsTotal: "total", statsWords: "words" }) },
      title: { on: japanese && own("titleStats"), show: chosen({ titleDifficulty: "difficulty", titleKnown: "known", titleWords: "words", titleSpeed: "speed", titleTime: "time" }), posters: own("titlePosters") },
    };
  };

  // ---- Asking ----

  // Nuvio needs the few MB that localStorage has on a TV.
  let base = null;
  const texts = async (mode, work) => {
    base ??= new Promise((done, fail) => {
      const request = indexedDB.open("nuvigo-advice", 1);
      request.onupgradeneeded = () => request.result.createObjectStore("texts");
      request.onsuccess = () => done(request.result);
      request.onerror = () => fail(request.error);
    });
    const store = (await base).transaction("texts", mode).objectStore("texts");
    return new Promise((done, fail) => {
      const request = work(store);
      request.onsuccess = () => done(request.result);
      request.onerror = () => fail(request.error);
    });
  };
  const advice = (study.advice = globalThis.NuvigoAdvice({
    ask: (questions) =>
      Promise.all(
        questions.map(async ({ url, method, headers, body }) => {
          const stop = new AbortController();
          const timer = setTimeout(() => stop.abort(), 20000);
          try {
            const answer = await fetch(url, { method, headers, body: body || undefined, signal: stop.signal });
            return { status: answer.status, text: await answer.text() };
          } catch (_) {
            return { status: 0, text: "" };
          } finally {
            clearTimeout(timer);
          }
        }),
      ),
    // Without a place to keep it, everything is asked for again.
    kept: (name) => texts("readonly", (store) => store.get(name)).catch(() => null),
    keep: (name, text) => texts("readwrite", (store) => store.put(text, name)).then(() => study.adviceKept?.(name), () => {}),
  }));

  const running = new Map();
  /** The answer that is kept, and `later` gets a new one if that is old. The same question is asked once at a time. */
  study.askAdvice = async (request, later) => {
    const whole = { ...request, own: study.adviceOwn() };
    const said = await advice.answer(whole);
    if (!said.old) return said;
    const name = JSON.stringify([request.do, request.title, whole.own]);
    if (!running.has(name)) running.set(name, advice.answer({ ...whole, fresh: true }).finally(() => running.delete(name)));
    running.get(name).then(later, (error) => study.report("advice", error));
    return said;
  };

  // ---- The settings ----

  let level = "";
  let levelOf = "";
  /** What somebody's level is, as far as a service knows. */
  function levelNow() {
    const now = JSON.stringify([study.adviceOwn().keys, own("adviceLevel")]);
    if (now !== levelOf) {
      levelOf = now;
      level = "";
      const say = ({ text }) => {
        if (levelOf !== now || !text || text === level) return;
        level = text;
        study.redraw?.();
      };
      study.askAdvice({ do: "level" }, say).then(say);
    }
    return level;
  }

  let jiten = ["", ""]; // a key, and whose it is
  function account() {
    const key = own("jitenKey");
    if (jiten[0] !== key) {
      jiten = [key, "One moment…"];
      study.accountAtJiten(key).then((name) => `Connected${name === "?" ? "" : ` as ${name}`}`, (error) => error.message).then((text) => {
        if (jiten[0] === key) jiten[1] = text;
        study.redraw?.();
      });
    }
    return jiten[1];
  }
  /** Whose key it is, or an error with a text for people. */
  study.accountAtJiten = async (key) => {
    const { name, problem } = await advice.answer({ do: "account", service: "jiten", key, own: study.adviceOwn() });
    if (problem) throw new Error(problem === "key" ? "Jiten does not accept this key" : problem);
    return name;
  };

  const using = () => ({ tracker: Boolean(own("trackKey")), words: Boolean(own("jitenKey")) });
  /** The switches of the small pages, as far as there is an account for them: the setting, its name, and what it says there. */
  const LISTS = {
    homeRows: () => [
      ["adviceBoth", "Recommended for you", "What is like the titles you have watched, and suits your level"],
      ["adviceLikely", "For your level"],
      ["adviceSeen", "Like what you have watched"],
      ["adviceBeginner", "Beginner Japanese", "Well-known titles of each difficulty, from the easiest to the hardest"],
      ["adviceEasy", "Easy Japanese"],
      ["adviceAverage", "Average Japanese"],
      ["adviceHard", "Hard Japanese"],
      ["adviceExpert", "Expert Japanese"],
    ],
    adviceKinds: () => [["adviceAnime", "Anime"], ["adviceDramas", "Dramas"], ["adviceFilms", "Films"]],
    homeNumbers: ({ words }) => [["statsLevel", "Level"], ["statsStreak", "Days in a row"], ["statsWeek", "Hours this week"], ["statsTotal", "Hours in total"], ...(words ? [["statsWords", "Known words"]] : [])],
    titleNumbers: ({ tracker, words }) => [["titleDifficulty", "Difficulty"], ...(words ? [["titleKnown", "How much of it you know"]] : []), ["titlePosters", "Also below posters"], ["titleWords", "Different words", "This and the next one are only on the page of a title, in a line of their own"], ["titleSpeed", "Speed of speech"], ...(tracker ? [["titleTime", "Hours you have watched"]] : [])],
  };
  /** A row that opens one of them, and says what is on there. */
  const small = (page, title) => {
    const on = LISTS[page](using()).filter(([key]) => own(key) && key !== "titlePosters").map(([, name]) => name);
    // The names of rows are long, and begin with a large letter wherever they stand.
    const about = page === "homeRows" && on.length > 2 ? `${on[0]}, and ${on.length - 1} more` : on.map((name, i) => (i && page !== "homeRows" ? name.toLowerCase() : name)).join(", ");
    return { id: page, title, about: about || "None", value: "", to: page };
  };
  study.adviceList = (page) => LISTS[page](using()).map(([key, title, about = ""]) => ({ key, title, about, values: onOff }));

  study.adviceRow = () => ({ id: "advice", title: "Recommendations and stats", about: "What to watch next, and how far you are", value: study.learned() === "ja" && (own("adviceOn") || own("homeStats") || own("titleStats")) ? "On" : "Off", to: "advice" });

  study.adviceRows = () => {
    if (study.learned() !== "ja") return [{ info: "Only for Japanese", about: `Jiten and ${NT} do not know ${study.language().name}` }];
    const { tracker, words } = using();
    const byJiten = own("adviceFrom") === "jiten" || !tracker;
    const byLevel = (own("adviceBoth") || own("adviceLikely")) && byJiten;
    const rows = [{ group: "Recommendations" }, { key: "adviceOn", title: "Recommend what to watch", about: "In rows on the home. Nuvio's settings for the home can move and hide them", values: onOff }];
    if (own("adviceOn")) {
      rows.push(small("homeRows", "Rows on the home"));
      if (byLevel) rows.push({ key: "adviceLevel", title: "Your level", about: own("adviceLevel") === "auto" ? levelNow() : "", values: [["auto", "Automatic"], [0, "Beginner"], [1, "Easy"], [2, "Average"], [3, "Hard"], [4, "Expert"]] });
      if (byLevel && own("adviceLevel") === "auto") rows.push({ key: "adviceHarder", title: "Difficulty", values: [[-1, "A little easier"], [0, "Your level"], [1, "A little harder"]] });
      rows.push(small("adviceKinds", "Kinds"));
      if (tracker) rows.push({ key: "adviceFrom", title: "Recommended by", about: byJiten ? `${NT} still says what you have watched` : "At most 30 titles, and no settings for the level", values: [["jiten", "Jiten"], ["nihongotracker", NT]] });
    }
    const beside = "Next to the title of the first row";
    rows.push({ group: "Stats" }, { key: "homeStats", title: "On the home", about: tracker ? beside : words ? `How many words you know. ${beside}` : `${beside}. It needs ${NT} or Jiten, below`, values: onOff });
    // Jiten alone has only that number.
    if (own("homeStats") && tracker) rows.push(small("homeNumbers", "Numbers on the home"));
    rows.push({ key: "titleStats", title: "For each title", about: "What its Japanese is like, next to the rating of IMDb. For everything that Jiten knows", values: onOff });
    if (own("titleStats")) rows.push(small("titleNumbers", "What it says of a title"));
    rows.push({ group: "Accounts" });
    if (words) rows.push({ info: `Jiten: ${account()}`, about: "It counts how much of a title you know" }, { id: "off:Jiten", title: "Disconnect Jiten", about: `The key is taken off the ${study.here}`, act: () => study.set("jitenKey", "") });
    else rows.push({ id: "connect:Jiten", title: "Connect Jiten", about: "Not needed. With your words there, it knows how much of a title you understand", act: () => void study.showAccounts("Jiten") });
    rows.push({ id: "tracking", title: NT, about: "Knows your level, your hours and what you have watched", value: tracker ? "Connected" : "Not connected", to: "tracking" });
    return rows;
  };
})();
