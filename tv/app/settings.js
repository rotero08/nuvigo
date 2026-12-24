// The settings of the study tools: a section in Nuvio's settings, and the same list next to the video.
// They are kept on the TV and not in the Nuvio account.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const STORE = "nuvigo.study";
  const SECTION = "nuvigo";
  const yes = [[true, "On"], [false, "Off"]];

  const OPTIONS = [
    { group: "Choosing words" },
    { key: "button", title: "Button on the remote", about: "Marks the first word of the subtitle", values: [["up", "Up"], ["down", "Down"], ["off", "None"]] },
    { key: "start", title: "Start with", about: "The word that is marked first", values: [["first", "The first word"], ["rare", "The rarest word"]] },
    { key: "skip", title: "Skip particles", about: "Left and right pass over は, を, に and the like", values: yes },
    { key: "pause", title: "Pause the video", about: "Otherwise it goes on while you look up words, and your line moves up for the next one", values: yes },
    { key: "again", title: "Play the line again", about: "After looking up a word, the video goes back to the start of the line", values: yes, when: () => study.settings.pause },
    { key: "pointer", title: "Pointer", about: "Also chooses words. The remote keeps working.", values: [["off", "None"], ["mouse", "Mouse"], ["phone", "Phone"]] },
    { action: "phone", title: "Connect a phone", about: "Shows a code to scan", when: () => study.settings.pointer === "phone" },
    { group: "Popup" },
    { key: "size", title: "Size", values: [["small", "Small"], ["medium", "Medium"], ["large", "Large"]] },
    { key: "meanings", title: "Meanings", about: "At most, from each dictionary", values: [[1, "1"], [2, "2"], [3, "3"], [5, "5"], [8, "All"]] },
  ];
  const added = []; // the dictionaries, as soon as they are known
  const DEFAULTS = { button: "up", start: "first", skip: true, pause: true, again: false, pointer: "off", size: "medium", meanings: 3, first: "en" };

  let saved = {};
  try {
    saved = JSON.parse(localStorage.getItem(STORE)) ?? {};
  } catch (_) {}
  study.settings = { ...DEFAULTS, ...saved };
  study.set = (key, value) => {
    study.settings[key] = value;
    saved[key] = value;
    localStorage.setItem(STORE, JSON.stringify(saved));
    // What the popup shows is kept with each word.
    for (const line of study.lines ?? []) for (const token of line.tokens ?? []) token.html = undefined;
    if (key === "pointer") study.pointerChanged?.();
    if (key.startsWith("use.") || key === "accent") return choices();
  };

  const uses = (id) => study.settings[`use.${id}`] === true;
  const choices = async () => {
    await study.dictionary.use(uses, study.settings.accent);
    study.again();
  };

  /** Every dictionary is a switch, and the ones for the accent are a choice. */
  study.dictionaryLoaded = () => {
    const { main, names, more, lists, pitch } = study.dictionary.about;
    const count = (d) => `${d.words.toLocaleString("en-US")} words`;
    const row = (d, about) => ({ key: `use.${d.id}`, title: d.id, about, values: yes });
    const english = [main, ...more.filter((d) => d.language === "en")];
    const japanese = more.filter((d) => d.language === "ja");
    const both = () => english.some((d) => uses(d.id)) && japanese.some((d) => uses(d.id));
    added.length = 0;
    added.push({ group: "Japanese to English" }, ...english.map((d) => row(d, count(d))));
    if (names) added.push(row(names, "Names of people and places"));
    if (japanese.length) added.push({ group: "Japanese to Japanese" }, ...japanese.map((d) => row(d, count(d))));
    if (japanese.length) added.push({ key: "first", title: "Shown first", values: [["en", "English"], ["ja", "Japanese"]], when: both });
    if (lists.length) added.push({ group: "Frequency" }, ...lists.map((d) => row(d, "Common words have small numbers")));
    if (pitch.length) added.push({ group: "Pitch accent" }, { key: "accent", title: "Dictionary", values: [...pitch.map((id) => [id, id]), ["off", "Off"]] });
    for (const d of [main, names, ...more].filter(Boolean)) study.settings[`use.${d.id}`] ??= d.on;
    // Until 1.8.1 there was one switch for all of them.
    for (const d of lists) study.settings[`use.${d.id}`] ??= d.on && saved.frequency !== false;
    study.settings.accent ??= saved.pitch === false ? "off" : pitch[0];
    return choices();
  };

  const listed = () => [...OPTIONS, ...added].filter((o) => !o.when || o.when());
  const named = (option) => option.values.find(([value]) => value === study.settings[option.key])?.[1] ?? "";
  const next = (option, step = 1) => {
    const at = option.values.findIndex(([value]) => value === study.settings[option.key]);
    const count = option.values.length;
    study.set(option.key, option.values[(at + step + count) % count][0]);
    if (option.key === "pointer" && study.settings.pointer === "phone") study.showPhone?.();
  };

  // ---- In Nuvio's settings ----

  function page(screen) {
    const redraw = () => screen.render({ refreshModel: false });
    let rows = "";
    const groups = [];
    for (const option of listed()) {
      if (option.group) {
        if (rows) groups.push(rows);
        rows = screen.renderSectionLabel(option.group);
        continue;
      }
      const focusKey = `${SECTION}:${option.key ?? option.action}`;
      const row = { focusKey, title: option.title, subtitle: option.about ?? "" };
      if (option.action) {
        screen.actionMap.set(focusKey, () => study.showPhone?.());
        rows += screen.renderActionRow(row);
      } else if (option.values === yes) {
        screen.actionMap.set(focusKey, () => (next(option), redraw()));
        rows += screen.renderToggleRow({ ...row, checked: study.settings[option.key] });
      } else {
        screen.actionMap.set(focusKey, () => {
          screen.openOptionDialog({
            title: option.title,
            options: option.values.map(([value, label]) => ({ id: String(value), label })),
            selectedId: String(study.settings[option.key]),
            returnFocusKey: focusKey,
            onSelect: async (chosen) => {
              const id = String(chosen?.id ?? chosen);
              study.set(option.key, option.values.find(([value]) => String(value) === id)?.[0] ?? study.settings[option.key]);
              if (option.key === "pointer" && id === "phone") study.showPhone?.();
            },
          });
          return redraw();
        });
        rows += screen.renderActionRow({ ...row, value: named(option) });
      }
    }
    groups.push(rows);
    const missing = added.length ? "" : screen.renderSectionLabel("Dictionaries") + screen.renderInformationRow({ title: "No dictionaries", subtitle: study.problems?.[0] ?? "They are still loading" });
    return (
      screen.renderSectionHeader({ id: SECTION, label: "Study tools", subtitle: "Look up the words of Japanese subtitles" }) +
      `<div class="settings-group-card settings-group-card-fill"><div class="settings-stack">${groups.join("")}${missing}</div></div>`
    );
  }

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
    const { renderSection, renderNav } = screen;
    screen.renderSection = function (section) {
      if (section?.id !== SECTION) return renderSection.apply(this, arguments);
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
    const rows = listed();
    panel.rows = rows.filter((o) => !o.group);
    panel.at = Math.min(panel.at, panel.rows.length - 1);
    panel.node.innerHTML =
      "<h2>Study tools</h2>" +
      rows
        .map((option) => {
          if (option.group) return `<h3>${option.group}</h3>`;
          const on = panel.rows[panel.at] === option;
          const value = option.action ? "›" : option.values === yes ? `<span class="nuvigo-switch${study.settings[option.key] ? " on" : ""}"></span>` : `<span class="nuvigo-value">${study.escape(named(option))}</span>`;
          return `<div class="nuvigo-row${on ? " on" : ""}"><div><b>${study.escape(option.title)}</b>${option.about ? `<small>${option.about}</small>` : ""}</div>${value}</div>`;
        })
        .join("");
    panel.node.querySelector(".nuvigo-row.on")?.scrollIntoView({ block: "nearest" });
  }

  study.panel = {
    open() {
      if (panel.node) return;
      const player = study.player();
      player.setControlsVisible(false);
      panel.at = 0;
      panel.node = study.make("div", "nuvigo-panel", document.getElementById("playerHtmlSubtitles")?.parentElement ?? document.body);
      draw();
    },
    close() {
      panel.node?.remove();
      panel.node = null;
    },
    key(event) {
      if (!panel.node) return false;
      if (!study.inPlayer()) return void study.panel.close();
      const code = event.keyCode;
      const option = panel.rows[panel.at];
      if (code === 38 || code === 40) panel.at = (panel.at + (code === 40 ? 1 : -1) + panel.rows.length) % panel.rows.length;
      else if (code === 13 && option.action && !event.repeat) return study.panel.close(), study.showPhone?.(), true;
      else if ([13, 37, 39].includes(code) && option.values && !event.repeat) next(option, code === 37 ? -1 : 1);
      else if ([10009, 461, 27, 8].includes(code)) return study.panel.close(), true;
      draw();
      return true;
    },
  };

  function addButtons(player) {
    const { getControlDefinitions, performControlAction } = player;
    player.getControlDefinitions = function () {
      const list = getControlDefinitions.apply(this, arguments);
      if (!Array.isArray(list)) return list;
      const at = list.findIndex((c) => c.action === "subtitleDialog") + 1;
      if (at && study.current()) list.splice(at, 0, { action: "nuvigoWords", icon: `${study.folder}/words.svg`, useMask: true, title: "Look up words" });
      const more = list.findIndex((c) => c.action === "more");
      if (more >= 0) list.splice(more, 0, { action: "nuvigoSettings", icon: "assets/icons/sidebar_settings.svg", useMask: true, title: "Study tools" });
      return list;
    };
    player.performControlAction = function (action) {
      if (action === "nuvigoWords") return void study.open();
      if (action === "nuvigoSettings") return void study.panel.open();
      return performControlAction.apply(this, arguments);
    };
  }

  study.startSettings = () => {
    study.whenLoaded("settings", ({ SettingsScreen }) => addSection(SettingsScreen));
    study.whenLoaded("player", ({ PlayerScreen }) => addButtons(PlayerScreen));
  };
})();
