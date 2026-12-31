// The settings of the study tools: a section in Nuvio's settings, and the same pages next to the video. The first
// page has a second one behind it, with the dictionaries, and each dictionary has a page of its own.
// They are kept on the TV and not in the Nuvio account.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const STORE = "nuvigo.study";
  const SECTION = "nuvigo";
  const phone = Boolean(study.phone); // the app for phones: it is touched, and has no remote
  const here = (study.here = phone ? "phone" : "TV");
  const yes = (study.onOff = [[true, "On"], [false, "Off"]]); // drawn as a switch

  // What left and right pass over, to show what is meant.
  const SMALL = { ja: "は, を, に", zh: "的, 了, 吗", en: "the, of, to", fr: "le, de, à", de: "der, zu, mit", es: "el, de, a" };
  const LEARN = { key: "language", title: "Language you learn", get about() { return study.learns() ? "The words of its subtitles are looked up" : "With one, the words of its subtitles can be looked up"; }, values: [["none", "None"], ...Object.entries(study.languages).map(([code, { name }]) => [code, name])] };
  const TRANSLATIONS = [["en", "English"], ["es", "Spanish"], ["pt", "Portuguese"], ["fr", "French"], ["de", "German"], ["it", "Italian"], ["nl", "Dutch"], ["pl", "Polish"], ["ru", "Russian"], ["tr", "Turkish"], ["ar", "Arabic"], ["id", "Indonesian"], ["vi", "Vietnamese"], ["th", "Thai"], ["ko", "Korean"], ["zh", "Chinese"], ["ja", "Japanese"]];
  const EXPLAINED = { key: "explainedIn", title: "Explained in", about: "The language of the dictionaries below", get values() { return study.explainedIn(); } };
  const SWALLOWS = !study.android && Boolean(globalThis.webapis?.avplay); // Samsung's player, when it goes on after a pause
  const OPTIONS = [
    { group: "Choosing words" },
    { key: "button", title: "Button on the remote", about: "Marks the first word of the subtitle", values: [["up", "Up"], ["down", "Down"], ["off", "None"]], when: () => !phone },
    { key: "start", title: "Start with", about: "The word that is marked first", values: [["first", "The first word"], ["rare", "The rarest word"]], when: () => !phone },
    { key: "skip", title: () => (study.learned() === "ja" ? "Skip particles" : "Skip small words"), about: () => `Left and right pass over ${SMALL[study.learned()]} and the like`, values: yes, when: () => !phone },
    { key: "pause", title: "Pause the video", about: "Otherwise it goes on while you look up words, and your line moves up for the next one", values: yes },
    { key: "again", title: "Play the line again", about: () => `After looking up a word, the video goes back to the start of the line${SWALLOWS ? ". Otherwise the TV leaves out a moment of the sound when it goes on" : ""}`, values: yes, when: () => study.settings.pause },
    { key: "pointer", title: "Pointer", about: "Also chooses words. The remote keeps working.", values: [["off", "None"], ["mouse", "Mouse"], ["phone", "Phone"]], when: () => !phone },
    { action: "phone", title: "Connect a phone", about: "Shows a code to scan", when: () => !phone && study.settings.pointer === "phone" },
    { group: "Subtitles" },
    { key: "choose", title: "Choose the subtitle", about: () => ({ original: `The first one in ${study.language().name}, when the video was made in it`, always: `The first one in ${study.language().name}, whatever the video was made in`, never: "None is chosen. You turn one on yourself" })[study.settings.choose], values: [["original", "Original audio"], ["always", "Always"], ["never", "Never"]] },
    { key: "showMain", title: "Show the main subtitle", about: `When it is hidden, ${phone ? "a tap where it belongs" : "the button for words"} brings it up, with the popup`, values: study.whenShown },
    { key: "second", title: "Second subtitle", about: "The same line in another language, at the other end of the picture", values: yes },
    { key: "secondLanguage", title: "Translation", about: () => `Next to a main one in ${study.language().name}. Otherwise the second one is in ${study.language().name}`, get values() { return TRANSLATIONS.filter(([code]) => code !== study.learned()); }, when: () => study.settings.second },
    { key: "showSecond", title: "Show it", about: "When it is hidden, it comes up together with the words", values: study.whenShown, when: () => study.settings.second },
    { key: "original", title: "Place of the main one", about: "The second one takes the other place", values: [["bottom", "At the bottom"], ["top", "At the top"]], when: () => study.settings.second },
    { id: "track", title: "Another version", about: () => study.second.title || "There is none in this language for this video", act: () => study.nextSecond(), when: () => study.settings.second && study.inPlayer() && (study.second.hasVideo?.() ?? true) },
    { group: "Popup" },
    { key: "size", title: "Size", values: [["small", "Small"], ["medium", "Medium"], ["large", "Large"]] },
    { key: "meanings", title: "Meanings", about: "At most, from each dictionary", values: [[1, "1"], [2, "2"], [3, "3"], [5, "5"], [8, "All"]] },
  ];
  const DEFAULTS = { language: "none", explainedIn: "en", button: "up", start: "first", skip: true, pause: true, again: false, pointer: "off", size: "medium", meanings: 3, choose: "original", showMain: "always", second: false, secondLanguage: "en", showSecond: "always", original: "bottom", trackAt: "outro", trackPercent: 90, trackButton: false, trackLog: true, trackKey: "", trackTime: "watched", trackSound: true, trackPrivate: false, trackToken: "",
    adviceOn: false, adviceBoth: true, adviceLikely: true, adviceSeen: false, adviceBeginner: false, adviceEasy: false, adviceAverage: false, adviceHard: false, adviceExpert: false, adviceLevel: "auto", adviceHarder: 0, adviceFrom: "jiten", adviceAnime: true, adviceDramas: true, adviceFilms: true, homeStats: false, statsLevel: true, statsStreak: true, statsWeek: true, statsTotal: false, statsWords: false,
    titleStats: false, titleDifficulty: true, titleKnown: true, titleWords: false, titleSpeed: false, titleTime: false, titlePosters: true, jitenKey: "" };

  let saved = {};
  try {
    saved = JSON.parse(localStorage.getItem(STORE)) ?? {};
  } catch (_) {}
  // Whoever has used the study tools before there was a choice learns Japanese.
  study.unasked = !saved.language;
  if (study.unasked) {
    saved.language = Object.keys(saved).length ? "ja" : "none";
    localStorage.setItem(STORE, JSON.stringify(saved));
  }
  study.settings = { ...DEFAULTS, ...saved };
  study.set = (key, value) => {
    const before = study.settings[key];
    study.settings[key] = value;
    saved[key] = value;
    localStorage.setItem(STORE, JSON.stringify(saved));
    // What the popup shows is kept with each word.
    for (const line of study.lines ?? []) for (const token of line.tokens ?? []) token.html = undefined;
    if (key === "pointer") study.pointerChanged?.();
    if (/^(advice|stats|homeStats|title|track|jiten|language)/.test(key)) study.adviceChanged?.();
    if (["second", "secondLanguage", "original"].includes(key)) study.secondChanged?.(key);
    if (key === "language" || key === "choose") study.tellChoice?.();
    if (key === "language" && value !== before) {
      study.secondChanged?.("secondLanguage");
      study.pointerChanged?.();
      careful(study.languageChanged?.());
      careful(study.preferSubtitles?.(before, value));
    }
  };

  /** Nuvio chooses subtitles in this language by itself, unless somebody has told it to take another one. Without one it takes its own. */
  study.preferSubtitles = (before, now) => {
    const nuvios = (code) => (code === "none" ? "en" : code);
    const store = study.shared("data/local/playerSettingsStore")?.PlayerSettingsStore;
    const style = store?.get?.()?.subtitleStyle;
    if (style?.preferredLanguage === nuvios(before)) store.set({ subtitleLanguage: nuvios(now), subtitleStyle: { ...style, preferredLanguage: nuvios(now) } });
  };

  // ---- The pages ----

  // A page is a list of rows: a heading {group}, a text {info}, a choice {key, values}, a switch {flip, on}, or
  // something to press {act}, where left and right can do more {step}. `to` is the page that opens, and `up` the one that Back goes to. `study.more` has rows of
  // the Android version.
  const view = { page: "main", dictionary: null, sure: false };
  const KINDS = { words: "Meanings", names: "Names", frequency: "Frequency", pitch: "Pitch accent" };
  const nameOf = (code) => {
    try {
      return study.languages[code]?.name ?? new Intl.DisplayNames(["en"], { type: "language" }).of(code);
    } catch (_) {
      return code;
    }
  };
  const list = () => study.dictionaries ?? [];
  const own = () => list().filter(study.fits);
  const alike = (d) => list().filter((other) => other.kind === d.kind && (other.of ?? "ja") === (d.of ?? "ja"));
  const count = (d) => `${d.words.toLocaleString("en-US")} ${d.kind === "names" ? "names" : "words"}`;
  const describe = (d) => (d.kind === "words" ? `${d.of === "" ? "To" : `${nameOf(d.of ?? "ja")} to`} ${nameOf(d.language || "en")}, ${count(d)}` : count(d));
  /** Titles and texts of an option can depend on the language. */
  const told = (o) => (typeof o.about === "function" || typeof o.title === "function" ? { ...o, title: typeof o.title === "function" ? o.title() : o.title, about: typeof o.about === "function" ? o.about() : o.about } : o);


  const pages = {
    main() {
      if (!study.learns()) return [{ group: "Language" }, LEARN, { group: "What you watch" }, study.trackingRow()];
      const on = own().filter((d) => d.on).length;
      const about = own().length ? "Choose, sort, add and delete them" : "There are none yet. Add them here";
      return [{ group: "Language" }, LEARN, { group: "Dictionaries" }, { id: "dictionaries", title: "Dictionaries", about, value: own().length ? `${on} on` : "None", to: "dictionaries" }, ...OPTIONS.flatMap((o) => (o.id === "track" ? [o, ...(study.second.rows?.() ?? [])] : [o])).filter((o) => !o.when || o.when()).map(told), { group: "What you watch" }, study.trackingRow(), study.adviceRow(), ...(study.more?.() ?? [])];
    },

    dictionaries() {
      const rows = [{ id: "add", title: "Add dictionaries", about: phone ? "Yomitan files (.zip) on this phone" : "Yomitan files, from a phone or a computer", act: () => void study.showAdd() }];
      const offers = study.freeDictionaries();
      if (!own().length) rows.unshift({ info: `There are no dictionaries for ${study.language().name} yet`, about: `Words can be looked up as soon as there is one. ${offers[0].id} below is free and a good start.` }, LEARN);
      const row = (d) => ({ id: `one:${d.key}`, title: d.id, about: describe(d), value: d.on ? "On" : "Off", to: "one", dictionary: d.key });
      for (const [kind, group] of Object.entries(KINDS)) {
        const some = own().filter((d) => d.kind === kind);
        if (some.length) rows.push({ group }, ...some.map(row));
      }
      for (const item of study.coming ?? []) rows.splice(rows.findIndex((r) => r.id === "add") + 1, 0, { info: item.id, about: item.problem || `${Math.round((item.share ?? 0) * 100)} %` });
      const missing = offers.filter((f) => f.share !== undefined || !list().some((d) => d.id === f.id));
      // Those for other languages wait here until that language is learned again.
      const others = list().filter((d) => !study.fits(d));
      rows.push({ group: "Free, from the internet" }, EXPLAINED);
      if (missing.length) {
        for (const item of missing) {
          const about = item.problem || (item.share !== undefined ? "You can go on watching while it comes." : item.about);
          rows.push({ id: `free:${item.id}`, title: item.id, about, value: item.share === undefined ? "Download" : `${Math.round(item.share * 100)} %`, act: () => void study.download(item) });
        }
      }
      const large = study.largeDictionary();
      if (large && !own().some((d) => d.id === large.id)) rows.push({ info: large.id, about: `${large.about}. ${phone ? "It is too large for most phones" : `It is too large for the TV to download. "Add dictionaries" shows a page for your computer, which has it`}` });
      if (others.length) rows.push({ group: "For other languages" }, ...others.map(row));
      return rows;
    },

    one() {
      const d = list().find((other) => other.key === view.dictionary);
      if (!d) return pages.dictionaries();
      const same = alike(d);
      const at = same.indexOf(d);
      const move = (step) => () => {
        const other = same[at + step];
        if (!other) return;
        return study.changeDictionaries((all) => all.map((x) => (x.key === d.key ? all.find((y) => y.key === other.key) : x.key === other.key ? all.find((y) => y.key === d.key) : x)));
      };
      const first = { words: "The first one is at the top of the popup", names: "Only the first one is used", frequency: "The first one is shown first", pitch: study.phone ? "The first one is shown first" : "The first one that has the word is used" }[d.kind];
      const rows = [{ info: d.title, about: `${describe(d)}, ${(d.bytes / 1e6).toFixed(1)} MB` }, { id: "on", title: "Use it", flip: () => study.changeDictionaries((all) => all.map((x) => (x.key === d.key ? { ...x, on: !x.on } : x))), on: d.on }];
      if (same.length > 1) {
        rows.push({ id: "up", title: "Move up", about: first, value: `${at + 1} of ${same.length}`, act: move(-1) }, { id: "down", title: "Move down", value: `${at + 1} of ${same.length}`, act: move(1) });
      }
      rows.push({
        id: "delete",
        title: view.sure ? (phone ? "Tap again to delete it" : "Press OK again to delete it") : "Delete",
        about: `It is taken off the ${here}`,
        act: () => {
          if (!view.sure) return void (view.sure = true);
          go("dictionaries");
          return study.changeDictionaries((all) => all.filter((x) => x.key !== d.key));
        },
      });
      return rows;
    },
  };
  // Those of tracking.js.
  pages.tracking = () => study.trackingRows();
  pages.anilist = () => study.anilistRows();
  pages.log = () => study.logRows();
  // Those of stats.js.
  pages.advice = () => study.adviceRows();
  const LISTS = { homeRows: "Rows on the home", adviceKinds: "Kinds of titles", homeNumbers: "Numbers on the home", titleNumbers: "What it says of a title" };
  for (const list of Object.keys(LISTS)) pages[list] = () => study.adviceList(list);
  const above = { dictionaries: "main", one: "dictionaries", tracking: "main", advice: "main", ...Object.fromEntries(Object.keys(LISTS).map((list) => [list, "advice"])) };
  const titles = { main: "Study tools", dictionaries: "Dictionaries", one: "Dictionary", tracking: "Tracking", anilist: "AniList", log: "Log this video", advice: "Recommendations and stats", ...LISTS };
  const texts = { tracking: "What you have watched, in NihongoTracker", advice: "From Jiten and NihongoTracker. Everything here is off until you switch it on", homeRows: "Nuvio's settings for the home can move and hide them, too", adviceKinds: "What is recommended", homeNumbers: "Next to the title of the first row", titleNumbers: "For everything that Jiten knows" };

  /** Opens a page. Returns the row to go to, which is the one that was opened when it goes back. */
  function go(page, dictionary = view.dictionary) {
    const from = view.page;
    const back = above[from] === page;
    const to = !back ? null : from === "one" ? `one:${view.dictionary}` : from;
    // Two pages lead to the one for tracking.
    if (page === "tracking" && !back) above.tracking = from === "advice" ? from : "main";
    Object.assign(view, { page, dictionary, sure: false });
    const ids = rows().filter((o) => !o.group && !o.info).map(idOf);
    return ids.includes(to) ? to : ids[0];
  }
  const idOf = (option) => option.key ?? option.id ?? option.action;
  const rows = () => {
    if (!study.learns() && !["main", "tracking", "anilist", "log"].includes(view.page)) view.page = "main";
    return pages[view.page]();
  };

  /** What is chosen of its values. */
  study.chosen = (option) => (option.key === "secondLanguage" ? study.translation() : study.settings[option.key]);
  const named = (option) => option.values.find(([value]) => value === study.chosen(option))?.[1] ?? (option.key === "secondLanguage" ? nameOf(study.chosen(option)) : option.key === "explainedIn" ? "English" : "");
  const next = (option, step = 1) => {
    const at = option.values.findIndex(([value]) => value === study.chosen(option));
    const count = option.values.length;
    study.set(option.key, option.values[(at + step + count) % count][0]);
    if (option.key === "pointer" && study.settings.pointer === "phone") study.showPhone?.();
  };
  const careful = (work) => Promise.resolve(work).catch((error) => study.report("dictionaries", error));

  // ---- In Nuvio's settings ----

  /** The rows that `list` gives, in the look of Nuvio's. `own` makes the name of a row, and `open` goes to its page. */
  function drawRows(screen, list, own, open) {
    const redraw = () => screen.render({ refreshModel: false });
    let html = "";
    // An account came from a phone, and the row that asked for it is gone.
    const before = own("connect:");
    const there = (id) => list().some((o) => own(idOf(o)) === id);
    if (screen.contentFocusKey?.startsWith(before) && !there(screen.contentFocusKey) && there(screen.contentFocusKey.replace(before, own("off:")))) {
      screen.contentFocusKey = own(idOf(list().find((o) => !o.group && !o.info)));
    }
    for (const option of list()) {
      if (option.group) html += screen.renderSectionLabel(option.group);
      else if (option.info) html += screen.renderInformationRow({ title: option.info, subtitle: option.about ?? "" });
      if (option.group || option.info) continue;
      const focusKey = own(idOf(option));
      const row = { focusKey, title: option.title, subtitle: option.about ?? "" };
      if (option.to) {
        screen.actionMap.set(focusKey, () => open(option));
        html += screen.renderActionRow({ ...row, value: option.value });
      } else if (option.flip) {
        screen.actionMap.set(focusKey, () => careful(option.flip()));
        html += screen.renderToggleRow({ ...row, checked: option.on });
      } else if (option.act || option.action) {
        screen.actionMap.set(focusKey, async () => {
          if (option.action) return study.showPhone?.();
          const { page } = view;
          const work = option.act();
          if (view.page !== page) screen.contentFocusKey = own(view.page === "main" ? "dictionaries" : "add");
          else if (!list().some((o) => idOf(o) === idOf(option))) {
            const first = list().find((o) => !o.group && !o.info);
            if (first) screen.contentFocusKey = own(idOf(first));
          }
          await careful(work);
          return redraw();
        });
        html += screen.renderActionRow({ ...row, value: option.value ?? "" });
      } else if (option.values === yes) {
        screen.actionMap.set(focusKey, () => (next(option), redraw()));
        html += screen.renderToggleRow({ ...row, checked: study.settings[option.key] });
      } else {
        screen.actionMap.set(focusKey, () => {
          screen.openOptionDialog({
            title: option.title,
            options: option.values.map(([value, label]) => ({ id: String(value), label })),
            selectedId: String(study.chosen(option)),
            returnFocusKey: focusKey,
            onSelect: async (chosen) => {
              const id = String(chosen?.id ?? chosen);
              study.set(option.key, option.values.find(([value]) => String(value) === id)?.[0] ?? study.settings[option.key]);
              if (option.key === "pointer" && id === "phone") study.showPhone?.();
            },
          });
          return redraw();
        });
        html += screen.renderActionRow({ ...row, value: named(option) });
      }
    }
    return html;
  }

  function page(screen) {
    const redraw = () => screen.render({ refreshModel: false });
    const own = (id) => `${SECTION}:${id}`;
    const move = (id) => {
      screen.contentFocusKey = own(id);
      return redraw();
    };
    screen.nuvigoBack = () => move(go(above[view.page]));
    let html = "";
    if (view.page !== "main") {
      screen.actionMap.set(own("back"), screen.nuvigoBack);
      html += screen.renderActionRow({ focusKey: own("back"), title: "Back", subtitle: titles[above[view.page]], icon: "" });
    }
    html += drawRows(screen, rows, own, (option) => move(go(option.to, option.dictionary)));
    const problem = study.problems?.length && !study.dictionary ? screen.renderInformationRow({ title: "The dictionaries cannot be read", subtitle: study.problems[0] }) : "";
    return (
      screen.renderSectionHeader({ id: SECTION, label: titles[view.page], subtitle: !study.learns() ? "For the subtitles of a language that you learn" : texts[view.page] ?? `${view.page === "main" ? "Look up" : "For"} the words of ${study.language().name} subtitles` }) +
      `<div class="settings-group-card settings-group-card-fill"><div class="settings-stack">${problem}${html}</div></div>`
    );
  }

  // Nuvio's own page "Tracking" asks for these two. A mistake in them leaves it as it is without us.
  const TRACKING = "tracking:nuvigo";
  const apart = (draw) =>
    function () {
      try {
        return draw(this);
      } catch (error) {
        study.report("tracking page", error);
        return "";
      }
    };

  /** AniList in the list of its services. One press shows the code, as for MDBList, or asks whether to disconnect. */
  const service = apart((screen) => {
    const { on, text } = study.anilistState();
    screen.actionMap.set(`${TRACKING}:anilist`, () => {
      if (!on) return void study.showAccounts("AniList");
      screen.openOptionDialog({
        title: "AniList",
        message: `${text}. ${study.anilistAbout}.`,
        options: [
          { id: "disconnect", label: "Disconnect" },
          { id: "cancel", label: "Cancel" },
        ],
        selectedId: "cancel",
        returnFocusKey: `${TRACKING}:anilist`,
        onSelect: ({ id }) => {
          if (id === "disconnect") study.set("trackToken", "");
          return true;
        },
      });
    });
    return screen.renderActionRow({ focusKey: `${TRACKING}:anilist`, leadingIconSrc: `${study.folder}/anilist.svg`, title: "AniList", subtitle: text, value: on ? "Connected" : "Not connected", classes: on ? "is-tracking-connected" : "" });
  });
  const card = (title, about, html) =>
    `<div class="settings-trakt-card"><h3 class="settings-trakt-card-title">${study.escape(title)}</h3>${about ? `<p class="settings-tracking-card-subtitle">${study.escape(about)}</p>` : ""}<div class="settings-trakt-options-stack">${html}</div></div>`;
  const trackers = apart((screen) => {
    const draw = (list) => drawRows(screen, list, (id) => `${TRACKING}:${id}`);
    /** The rows of each heading, which has a card of its own here. */
    const parts = () => {
      const found = [];
      for (const row of study.trackingRows()) row.group ? found.push({ title: row.group, rows: [] }) : found.at(-1).rows.push(row);
      return found;
    };
    return parts()
      .map(({ title }, at) => card(at || !study.learns() ? title : "Study tool trackers", at || !study.learns() ? "" : "What you have watched to learn the language", draw(() => parts()[at]?.rows ?? [])))
      .join("");
  });

  const redraws = new Set();
  study.redraw = () => {
    for (const draw of redraws) careful(draw());
  };

  function addSection(screen) {
    const own = { id: SECTION, label: "Study tools", subtitle: "" };
    let sections = screen.visibleSections;
    Object.defineProperty(screen, "visibleSections", {
      configurable: true,
      enumerable: true,
      get: () => sections,
      set(list) {
        sections = list;
        if (!Array.isArray(list) || !list.length || list.some((s) => s.id === SECTION)) return;
        const about = list.findIndex((s) => s.id === "about");
        sections = list.slice();
        sections.splice(about < 0 ? list.length : about, 0, own);
      },
    });
    const { renderSection, renderNav, consumeBackRequest, onKeyDown } = screen;
    const inside = (own) => own.activeSection === SECTION && view.page !== "main" && own.focusZone === "content" && !own.optionDialog && !own.textDialog;
    screen.consumeBackRequest = function () {
      if (!inside(this)) return consumeBackRequest.apply(this, arguments);
      this.nuvigoBack();
      return true;
    };
    screen.onKeyDown = function (event) {
      if (![10009, 461, 27, 8].includes(event?.keyCode) || !inside(this)) return onKeyDown.apply(this, arguments);
      event.preventDefault?.();
      return this.nuvigoBack();
    };
    Object.assign(screen, { renderNuvigoService: service, renderNuvigoTrackers: trackers });
    redraws.add(() => {
      if (study.shared("ui/navigation/routerState")?.Router?.getCurrent?.() === "settings" && [SECTION, "trakt"].includes(screen.activeSection) && !screen.optionDialog) return screen.render({ refreshModel: false });
    });
    screen.renderSection = function (section) {
      if (section?.id !== SECTION) {
        Object.assign(view, { page: "main", sure: false });
        return renderSection.apply(this, arguments);
      }
      try {
        return page(this);
      } catch (error) {
        study.report("page", error);
        return "<p>These settings do not work with this version of Nuvio. They are still next to the video.</p>";
      }
    };
    screen.renderNav = function () {
      const html = renderNav.apply(this, arguments);
      // The other sections have an icon from this font too.
      return html.replace(new RegExp(`(data-section="${SECTION}"[^]*?material-icons"[^>]*>)settings<`), "$1translate<");
    };
  }

  // ---- Next to the video ----

  const panel = { node: null, at: 0 };

  function draw() {
    if (!panel.node) return;
    const all = rows();
    panel.rows = all.filter((o) => !o.group && !o.info);
    panel.at = Math.min(panel.at, panel.rows.length - 1);
    const pill = (on) => `<span class="nuvigo-switch${on ? " on" : ""}"></span>`;
    const text = (value) => `<span class="nuvigo-value">${study.escape(value)}</span>`;
    panel.node.innerHTML =
      `<h2>${titles[view.page]}</h2>` +
      all
        .map((option) => {
          if (option.group) return `<h3>${option.group}</h3>`;
          const about = option.about ? `<small>${study.escape(option.about)}</small>` : "";
          if (option.info) return `<div class="nuvigo-row nuvigo-info"><div><b>${study.escape(option.info)}</b>${about}</div></div>`;
          const on = panel.rows[panel.at] === option;
          const value = option.flip ? pill(option.on) : option.values === yes ? pill(study.settings[option.key]) : text(option.values ? named(option) : `${option.value ?? ""}${option.to || option.action || option.id === "add" ? " ›" : ""}`);
          return `<div class="nuvigo-row${on ? " on" : ""}"><div><b>${study.escape(option.title)}</b>${about}</div>${value}</div>`;
        })
        .join("");
    if (phone) return study.panelDrawn(panel.node, panel.rows, view.page);
    show();
  }

  /** Scrolls to the row that is marked. */
  function show() {
    const row = panel.at && panel.node.querySelector(".nuvigo-row.on");
    if (!row) return void (panel.node.scrollTop = 0);
    // On TVs from 2020, scrollIntoView moves the whole player to the side as well.
    const [{ top, bottom }, edge] = [row, panel.node].map((n) => n.getBoundingClientRect());
    panel.node.scrollTop += Math.min(top - edge.top, 0) || Math.max(bottom - edge.bottom, 0);
  }
  redraws.add(draw);

  /** Up and down change nothing but the mark, and drawing everything takes a while on a TV that plays a video. */
  function mark() {
    const drawn = panel.node.querySelectorAll(".nuvigo-row:not(.nuvigo-info)");
    if (phone || drawn.length !== panel.rows.length) return draw();
    panel.node.querySelector(".nuvigo-row.on")?.classList.remove("on");
    drawn[panel.at].classList.add("on");
    show();
  }

  const goTo = (id) => (panel.at = Math.max(0, rows().filter((o) => !o.group && !o.info).findIndex((o) => idOf(o) === id)));

  study.panel = {
    isOpen: () => Boolean(panel.node),
    /** `after` runs when it is closed. `alone`: Back closes this page and does not lead to the one above it. */
    open(page = "main", after = null, alone = false) {
      if (panel.node) return;
      const player = study.player();
      player.setControlsVisible(false);
      Object.assign(view, { page, sure: false });
      Object.assign(panel, { at: 0, after, alone: alone && page });
      panel.node = study.make("div", "nuvigo-panel", document.getElementById("playerHtmlSubtitles")?.parentElement ?? document.body);
      draw();
    },
    close() {
      const { after } = panel;
      panel.node?.remove();
      Object.assign(panel, { node: null, after: null });
      view.page = "main";
      after?.();
    },
    key(event) {
      if (!panel.node) return false;
      if (!study.inPlayer()) return void study.panel.close();
      const code = event.keyCode;
      const option = panel.rows[panel.at];
      const press = code === 13 && !event.repeat;
      if (code === 38 || code === 40) {
        panel.at = (panel.at + (code === 40 ? 1 : -1) + panel.rows.length) % panel.rows.length;
        if (!view.sure) return mark(), true;
        view.sure = false;
      } else if ((code === 37 || code === 39) && option.step) option.step(code === 37 ? -1 : 1);
      else if (press && option.action) return study.panel.close(), study.showPhone?.(), true;
      else if (press && option.to) goTo(go(option.to, option.dictionary));
      else if (press && option.act) {
        const { page } = view;
        careful(option.act());
        if (view.page !== page) panel.at = 0;
      } else if ([13, 37, 39].includes(code) && option.flip && !event.repeat) careful(option.flip());
      else if ([13, 37, 39].includes(code) && option.values && !event.repeat) next(option, code === 37 ? -1 : 1);
      else if ([10009, 461, 27, 8].includes(code) && !event.repeat) {
        if (!above[view.page] || view.page === panel.alone) return study.panel.close(), true;
        goTo(go(above[view.page]));
      }
      draw();
      return true;
    },
    /** A finger on a row, on its − or + (`step`), or on a value in its list (`value`). */
    tap(at, { step = 0, value } = {}) {
      if (!panel.rows?.[at]) return;
      if (at !== panel.at) view.sure = false;
      panel.at = at;
      if (value !== undefined) study.set(panel.rows[at].key, value);
      if (value !== undefined) draw();
      else study.panel.key({ keyCode: step < 0 ? 37 : step > 0 ? 39 : 13 });
    },
  };

  function addButtons(player) {
    const { getControlDefinitions, performControlAction } = player;
    player.getControlDefinitions = function () {
      const list = getControlDefinitions.apply(this, arguments);
      if (!Array.isArray(list)) return list;
      const at = list.findIndex((c) => c.action === "subtitleDialog") + 1;
      if (at && (study.current() || study.empty())) list.splice(at, 0, { action: "nuvigoWords", icon: `${study.folder}/words.svg`, useMask: true, title: "Look up words" });
      const more = list.findIndex((c) => c.action === "more");
      if (more >= 0 && study.learns()) list.splice(more, 0, { action: "nuvigoSettings", icon: "assets/icons/sidebar_settings.svg", useMask: true, title: "Study tools" });
      const settings = study.learns() ? list.findIndex((c) => c.action === "nuvigoSettings") : more;
      if (settings >= 0 && study.settings.trackButton) list.splice(settings, 0, { action: "nuvigoLog", icon: `${study.folder}/log.svg`, useMask: true, title: "Log this video" });
      return list;
    };
    player.performControlAction = function (action) {
      if (action === "nuvigoLog") return void study.panel.open("log");
      if (action === "nuvigoWords") return void (study.empty() ? study.panel.open("dictionaries") : study.open());
      if (action === "nuvigoSettings") return void study.panel.open();
      return performControlAction.apply(this, arguments);
    };
  }

  study.startSettings = () => {
    study.whenLoaded("settings", ({ SettingsScreen }) => addSection(SettingsScreen));
    study.whenLoaded("player", ({ PlayerScreen }) => addButtons(PlayerScreen));
  };
})();
