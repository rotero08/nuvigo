// Nuvio's own menu for subtitles, for two of them: the title gets "Main" and "Second", and its lists then belong to
// the one that is marked. The bar for the delay can move either of them, or both.
//
// The menu asks the player for everything that it shows. While "Second" is marked, and only as long as the menu
// draws or takes a key, the player answers for the second subtitle.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const KEY = { left: 37, up: 38, right: 39, down: 40, ok: 13 };
  const OFF = "subtitle-off";
  const TABS = [["main", "Main"], ["second", "Second"]];
  const BARS = [...TABS, ["both", "Both"]];

  // `onTabs`: the tabs have the focus. `bar` is what the delay moves.
  const view = { tab: "main", onTabs: false, bar: "main" };
  study.menu = view;
  let player = null;
  let own = {}; // Nuvio's functions
  let inside = false;
  let kept = null; // Nuvio's lists, while ours are in their place
  let todo = null;

  /** Runs a piece of the menu, which sees the second subtitle when that one is marked. */
  function within(work) {
    if (inside || view.tab !== "second" || !player.subtitleDialogVisible) return work();
    kept = player.trackDialogCache;
    const lists = (player.trackDialogCache = { ...kept, subtitleOptions: null, subtitleLanguageRail: null, subtitleOptionsByLanguage: new Map() });
    inside = true;
    try {
      return work();
    } finally {
      inside = false;
      if (player.trackDialogCache === lists) player.trackDialogCache = kept;
      const next = todo;
      todo = null;
      if (next) {
        next();
        player.renderSubtitleDialog();
      }
    }
  }

  /** Nuvio's own list, in the middle of ours. */
  function mainOptions() {
    const lists = player.trackDialogCache;
    player.trackDialogCache = kept;
    try {
      return own.collectSubtitleOptionItems.call(player);
    } finally {
      kept = player.trackDialogCache;
      player.trackDialogCache = lists;
    }
  }

  function secondOptions() {
    const { second } = study;
    return mainOptions().map((o) => {
      if (o.id === OFF) return { ...o, selected: !second.id };
      const why = o.selected ? "This is the main one" : second.canShow(o) ? "" : "Only as the main one";
      return { ...o, selected: o.id === second.id, disabled: Boolean(why), meta: why || o.meta, secondary: why || o.secondary };
    });
  }

  const delayText = (ms) => `${ms >= 0 ? "+" : ""}${(ms / 1000).toFixed(3)}s`;
  const mainDelay = () => Number(player.subtitleDelayMs) || 0;

  // What the player answers for the second subtitle.
  const answers = {
    collectSubtitleOptionItems() {
      return (player.trackDialogCache.subtitleOptions ??= secondOptions());
    },
    getStartupPreferredSubtitleLanguageTargets() {
      return [...study.secondLanguages(study.second.main()), ...(own.getStartupPreferredSubtitleLanguageTargets.call(player) ?? [])];
    },
    getSubtitleDialogSupportNotice: () => "",
    getAutomaticSubtitleSyncSettings: () => ({ enabled: false }),
    isSubtitleOptionAutoSynced: () => false,
    rememberSubtitleTrackSelection() {},
    applySubtitleEntry(entry) {
      const option = player.collectSubtitleOptionItems().find((o) => o.entry === entry && o.id !== OFF);
      if (option?.disabled) return;
      todo = () => study.second.choose(option ?? null);
    },
    selectFirstSubtitleOptionForLanguage(language, options) {
      const all = player.getSubtitleOptionsForLanguage(language).filter((o) => !o.disabled);
      const best = all.find((o) => o.selected) ?? all.map((o, i) => [study.second.order(o), i, o]).sort((a, b) => a[0] - b[0] || a[1] - b[1])[0]?.[2];
      return best ? player.selectSubtitleOption(best, options) : false;
    },
    getSubtitleStyleControls() {
      const { delay } = study.second;
      const [first] = own.getSubtitleStyleControls.call(player);
      return [
        { id: "delay", label: first?.id === "delay" ? first.label : "Delay", value: delayText(delay), disabled: !study.second.id },
        { id: "nuvigoPlace", label: "Place", value: study.settings.original === "top" ? "Bottom" : "Top" },
        { id: "nuvigoShown", label: "Show", value: study.whenShown.find(([when]) => when === study.settings.showSecond)[1] },
      ];
    },
    adjustSubtitleStyleControl(id, way) {
      const { original, showSecond } = study.settings;
      const times = study.whenShown.map(([when]) => when);
      if (id === "nuvigoPlace") todo = () => study.set("original", original === "top" ? "bottom" : "top");
      else if (id === "nuvigoShown") todo = () => study.set("showSecond", times[(times.indexOf(showSecond) + way + times.length) % times.length]);
      else return false;
      return true;
    },
  };
  // Parts of the menu that draw or listen.
  const PARTS = [
    "renderSubtitleDialog", "handleSubtitleDialogKey", "syncSubtitleDialogFocusDom", "restoreSubtitleDialogFocus", "measureSubtitleOptionVirtualRows",
    "scheduleSubtitleOptionVirtualMeasurement", "renderSubtitleOptionsRailInPlace", "syncPointerFocus", "onPointerActivate",
  ];
  const BAR = ["openSubtitleDialog", "showSubtitleDelayOverlay", "renderSubtitleDelayOverlay", "setSubtitleDelayValue", "handleSubtitleDelayOverlayKey", "handleSubtitleDelayOverlayPointer", "syncSubtitleDelayOverlayFocusDom", "scheduleHideSubtitleDelayOverlay"];
  const NEEDS = ["getSubtitleOptionsForLanguage", "getSelectedSubtitleLanguageKey", "getSubtitleLanguageRailItems", "syncSubtitleOptionIndexForFocusedLanguage", "selectSubtitleOption", "resetSubtitleOptionVirtualState"];

  // ---- The tabs ----

  function drawTabs() {
    const title = player.uiRefs?.subtitleDialog?.querySelector(".player-dialog-title");
    if (!title) return;
    let tabs = title.querySelector(".nuvigo-tabs");
    if (!study.learns()) {
      title.classList.remove("nuvigo-with-tabs");
      return void tabs?.remove();
    }
    if (!tabs) {
      title.classList.add("nuvigo-with-tabs");
      tabs = study.make("div", "nuvigo-tabs", title);
      tabs.innerHTML = TABS.map(([id, name]) => `<div class="nuvigo-tab focusable" data-nuvigo-tab="${id}">${name}</div>`).join("");
    }
    for (const tab of tabs.children) {
      tab.classList.toggle("on", tab.dataset.nuvigoTab === view.tab);
      tab.classList.toggle("focused", view.onTabs && tab.dataset.nuvigoTab === view.tab);
    }
  }

  function turnTo(tab) {
    if (tab === view.tab) return;
    view.tab = tab;
    player.subtitleOptionFocusMemory = new Map();
    player.resetSubtitleOptionVirtualState();
    within(() => {
      const languages = player.getSubtitleLanguageRailItems();
      const selected = player.getSelectedSubtitleLanguageKey();
      player.subtitleLanguageRailIndex = Math.max(0, languages.findIndex((l) => l.key === selected));
      player.subtitleFocusedLanguageKey = languages[player.subtitleLanguageRailIndex]?.key;
      player.syncSubtitleOptionIndexForFocusedLanguage();
      player.subtitleFocusedRail = player.getSubtitleOptionsForLanguage(selected).length ? "options" : "language";
      player.subtitleStyleRailIndex = 0;
      player.subtitleStyleControlSide = "minus";
      player.subtitleDialogScrollMode = "start";
    });
    player.renderSubtitleDialog();
  }

  const atTheTop = () => !{ language: player.subtitleLanguageRailIndex, options: player.subtitleOptionRailIndex, style: player.subtitleStyleRailIndex }[player.subtitleFocusedRail];

  /** Says whether the key was for the tabs. */
  function tabKey(code) {
    if (!study.learns()) return false;
    if (!view.onTabs) {
      if (code !== KEY.up || !atTheTop()) return false;
      view.onTabs = true;
    } else if (code === KEY.left || code === KEY.right) turnTo(code === KEY.right ? "second" : "main");
    else if (code === KEY.down || code === KEY.ok) view.onTabs = false;
    else return code === KEY.up;
    player.syncSubtitleDialogFocusDom();
    return true;
  }

  // ---- The bar for the delay ----

  const two = () => Boolean(study.second.id);
  const moved = () => (two() ? view.bar : "main");

  function drawBar() {
    const panel = player.uiRefs?.subtitleDelayOverlay?.querySelector(".player-subtitle-delay-panel");
    if (!panel || !two()) return;
    const row = study.make("div", "nuvigo-which focusable");
    row.dataset.subtitleDelayFocus = "nuvigo";
    row.innerHTML = BARS.map(([id, name]) => `<div class="nuvigo-tab${id === view.bar ? " on" : ""}" data-nuvigo-bar="${id}">${name}</div>`).join("");
    panel.querySelector(".player-subtitle-delay-header")?.after(row);
    const value = panel.querySelector(".player-subtitle-delay-value");
    if (view.bar === "both" && value) value.textContent = `${delayText(mainDelay())}  /  ${delayText(study.second.delay)}`;
    // It reads the file of the main one.
    if (view.bar !== "main") panel.querySelector('[data-subtitle-delay-focus="sync"]')?.remove();
    player.syncSubtitleDelayOverlayFocusDom();
  }

  function moveBar(to) {
    view.bar = to;
    player.renderSubtitleDelayOverlay();
    player.scheduleHideSubtitleDelayOverlay();
  }

  function focusBar(on) {
    player.subtitleDelayFocusTarget = on;
    player.syncSubtitleDelayOverlayFocusDom({ focus: true });
    player.scheduleHideSubtitleDelayOverlay();
    return true;
  }

  function barKey(code) {
    if (!two()) return false;
    const at = player.subtitleDelayFocusTarget;
    if (at === "nuvigo") {
      const i = BARS.findIndex(([id]) => id === view.bar) + (code === KEY.right ? 1 : code === KEY.left ? -1 : 0);
      if (code === KEY.left || code === KEY.right) moveBar(BARS[Math.min(BARS.length - 1, Math.max(0, i))][0]);
      else if (code === KEY.down || code === KEY.ok) focusBar("slider");
      return Object.values(KEY).includes(code);
    }
    if (at === "slider" && code === KEY.up) return focusBar("nuvigo");
    if (view.bar === "main") return false;
    if (at === "slider" && code === KEY.down) return focusBar("reset");
    return at === "reset" && (code === KEY.left || code === KEY.right);
  }

  const changed = {
    openSubtitleDialog() {
      Object.assign(view, { tab: "main", onTabs: false });
      return own.openSubtitleDialog.apply(this, arguments);
    },
    renderSubtitleDialog() {
      const out = within(() => own.renderSubtitleDialog.apply(this, arguments));
      document.documentElement.classList.toggle("nuvigo-in-menu", Boolean(player.subtitleDialogVisible));
      if (player.subtitleDialogVisible) drawTabs();
      return out;
    },
    syncSubtitleDialogFocusDom() {
      const out = within(() => own.syncSubtitleDialogFocusDom.apply(this, arguments));
      if (!view.onTabs || !player.subtitleDialogVisible) {
        drawTabs();
        return out;
      }
      for (const node of player.uiRefs.subtitleDialog.querySelectorAll(".focused")) node.classList.remove("focused");
      drawTabs();
      return true;
    },
    handleSubtitleDialogKey(event) {
      if (tabKey(Number(event?.keyCode))) return true;
      if (view.onTabs) return false; // Back closes the menu
      return within(() => own.handleSubtitleDialogKey.apply(this, arguments));
    },
    syncPointerFocus(target) {
      if (target?.closest?.("[data-subtitle-rail]")) view.onTabs = false;
      return within(() => own.syncPointerFocus.apply(this, arguments));
    },
    onPointerActivate(target) {
      const tab = player.subtitleDialogVisible && target?.closest?.("[data-nuvigo-tab]");
      if (!tab) return within(() => own.onPointerActivate.apply(this, arguments));
      turnTo(tab.dataset.nuvigoTab);
      return Promise.resolve(true);
    },
    showSubtitleDelayOverlay() {
      view.bar = player.subtitleDialogVisible ? view.tab : "main";
      return own.showSubtitleDelayOverlay.apply(this, arguments);
    },
    renderSubtitleDelayOverlay() {
      const screen = moved() === "second" ? Object.create(player, { subtitleDelayMs: { value: study.second.delay } }) : this;
      const out = own.renderSubtitleDelayOverlay.apply(screen, arguments);
      study.second.makeRoom(Boolean(player.subtitleDelayOverlayVisible) && two());
      if (player.subtitleDelayOverlayVisible) drawBar();
      return out;
    },
    /** The bar asks for the main one: a step from where that is, or none at all. */
    setSubtitleDelayValue(ms, options) {
      if (!player.subtitleDelayOverlayVisible || moved() === "main") return own.setSubtitleDelayValue.apply(this, arguments);
      study.second.setDelay(player.subtitleDelayFocusTarget === "reset" ? 0 : study.second.delay + Number(ms) - mainDelay());
      if (view.bar === "both") return own.setSubtitleDelayValue.apply(this, arguments);
      moveBar(view.bar);
    },
    handleSubtitleDelayOverlayKey(event) {
      return barKey(Number(event?.keyCode)) || own.handleSubtitleDelayOverlayKey.apply(this, arguments);
    },
    handleSubtitleDelayOverlayPointer(target) {
      const bar = target?.closest?.("[data-nuvigo-bar]");
      if (!bar) return own.handleSubtitleDelayOverlayPointer.apply(this, arguments);
      moveBar(bar.dataset.nuvigoBar);
      return true;
    },
  };

  study.startMenu = () =>
    study.whenLoaded("player", ({ PlayerScreen }) => {
      player = PlayerScreen;
      const names = new Set([...Object.keys(answers), ...PARTS, ...BAR]);
      const missing = [...names, ...NEEDS].filter((name) => typeof player[name] !== "function");
      if (missing.length) throw new Error(`Nuvio has no ${missing.join(", ")}`);
      own = Object.fromEntries([...names].map((name) => [name, player[name]]));
      for (const name of names) {
        if (answers[name]) {
          player[name] = function () {
            return inside ? answers[name].apply(player, arguments) : own[name].apply(this, arguments);
          };
        } else {
          player[name] = changed[name] ?? function () {
            return within(() => own[name].apply(this, arguments));
          };
        }
      }
    });
})();
