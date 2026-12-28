// What advice.js says, in Nuvio's own pages on Samsung and LG TVs: rows on the home, a few numbers next to the title of
// its first row, and a line on the page of a title. What stands next to the rating of IMDb is in titles.js.
//
// For Nuvio the rows belong to a media server at home. So its settings for the home can move, hide and rename them, and
// nothing of them gets into the account. Its home does not load them, because it waits for all addons of a first group
// before it draws anything new. They are put in whenever it orders its rows, which it does after everything that it loads.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const ID = "media-server-nuvigo-";
  const BASE = "nuvio-server://nuvigo-";
  const CATALOG = "resume"; // Nuvio writes no "Series" or "Movies" behind the title of this one
  const SETTLED = 1500; // ms after somebody has come to the home, when nothing slides any more
  const KEPT = 700; // ms that Nuvio gets to read the rows of the last time, if some of them are above ours
  const SOON = 40; // ms
  const REST = 60000; // ms between two looks at what was watched

  const careful = (name, work) => {
    try {
      return work();
    } catch (error) {
      study.report(name, error);
    }
  };
  const failed = (name) => (error) => study.report(name, error);

  /** Everything that was watched with Nuvio, the newest first. Nothing of it is recommended. */
  async function seen() {
    const { watchProgressRepository: started } = study.shared("data/repository/watchProgressRepository");
    const { watchedItemsRepository: done } = study.shared("data/repository/watchedItemsRepository");
    const all = await Promise.all([started.getAll(), done.getAll(Infinity)].map((work) => work.catch(() => [])));
    const titles = new Map();
    for (const item of all.flat()) {
      const at = Number(item.updatedAt ?? item.watchedAt) || 0;
      if (!item.contentId || titles.get(item.contentId)?.at >= at) continue;
      titles.set(item.contentId, { id: item.contentId, more: [item.imdbId, item.tmdbId && `tmdb:${item.tmdbId}`].filter(Boolean), film: item.contentType === "movie", name: item.title || item.name || "", at });
    }
    return [...titles.values()].sort((a, b) => b.at - a.at).slice(0, 5000);
  }

  // ---- Rows ----

  const isOurs = (one) => String(one?.addonId ?? one?.id).startsWith(ID);
  const addon = ({ id, name }) => ({
    id: ID + id, name: "Nuvigo", displayName: "Nuvigo", version: "1", baseUrl: BASE + id, types: ["movie", "series"], resources: [{ name: "catalog", types: [] }],
    catalogs: [{ id: CATALOG, type: "series", apiType: "series", name, extra: [] }],
  });

  function startRows(home) {
    const { MediaServerRepository: servers } = study.shared("data/mediaserver/mediaServerRepository");
    const { addonRepository } = study.shared("data/repository/addonRepository");
    const { catalogRepository } = study.shared("data/repository/catalogRepository");
    const { HomeCatalogStore: order } = study.shared("data/local/homeCatalogStore");
    const isOpen = () => study.shared("ui/navigation/routerState")?.Router?.getCurrent?.() === "home";
    const on = () => globalThis.NuvigoAdvice.rows(study.adviceOwn());

    let said = new Map(); // what advice.js has for each row
    let next = null; // the same rows as Nuvio's home has them, or null as long as they were not read
    let drawn = null; // the ones that it shows. A row stays as it is while somebody looks at it
    let older = []; // and before that, those of the last time
    const fresh = new Set(); // the new ones, for as long as nobody has moved since they are there
    let met = []; // those of them that the home has shown
    let top = false; // at a start all of them are new, and the home begins at its top
    let gone = false; // whether one of ours went away

    /** A new row starts at the top, below those of ours that are there. After that it is where somebody moves it. */
    function arrange() {
      const placed = order.get().order;
      const own = on().map(({ id }) => `${ID}${id}_series_${CATALOG}`);
      const fresh = own.filter((key) => !placed.includes(key));
      if (!fresh.length) return;
      const at = placed.slice(0, own.length + 2).reduce((last, key, i) => (key.startsWith(ID) ? i + 1 : last), 0);
      order.setOrder([...placed.slice(0, at), ...fresh, ...placed.slice(at)], { silentSync: true });
    }

    const { addons, catalog } = servers;
    servers.addons = function () {
      careful("rows", arrange);
      return [...addons.apply(this, arguments), ...(careful("rows", () => on().map(addon)) ?? [])];
    };
    const { getInstalledAddons } = addonRepository;
    addonRepository.getInstalledAddons = async function (options) {
      const all = await getInstalledAddons.apply(this, arguments);
      return options?.includeMediaServers && options.staleWhileRevalidate ? all.filter((one) => !isOurs(one)) : all; // that is the home
    };
    servers.catalog = async function ({ addonBaseUrl, skip }) {
      if (!String(addonBaseUrl).startsWith(BASE)) return catalog.apply(this, arguments);
      const row = said.get(addonBaseUrl.slice(BASE.length));
      if (!row) return { status: "error", message: "servers_failure_not_found" };
      const its = { addonId: ID + row.id, addonName: "Nuvigo" };
      // Those that bring a large picture are shown at once (heroReady, see the ninth patch).
      const items = skip ? [] : row.metas.map((meta) => ({ ...catalogRepository.mapMeta(meta), ...its, addonBaseUrl: "", catalogType: meta.type, ...(meta.background && { heroReady: true }) }));
      return { status: "success", data: { ...its, addonBaseUrl, catalogId: CATALOG, catalogName: row.name, apiType: "series", items, isLoading: false, hasMore: false, currentPage: 0, supportsSkip: false, skipStep: 100, nextSkip: 0 } };
    };

    const { sortAndFilterRows } = home;
    home.sortAndFilterRows = function (rows, ...more) {
      const own = (rows ?? []).filter(isOurs);
      if (own.length) older = own;
      const all = [...(rows ?? []).filter((row) => !isOurs(row)), ...(drawn ?? older)];
      if (drawn?.length) careful("rows", arrange);
      return sortAndFilterRows.call(this, all, ...more);
    };
    // The wide pictures of the other layouts stay those of the addons, unless somebody has chosen one of our rows.
    for (const name of ["collectHeroCandidates", "pickHeroItem"]) {
      const { [name]: choose } = home;
      home[name] = function (rows, ...more) {
        const others = this.layoutMode === "modern" || this.layoutPrefs?.heroCatalogKeys?.length ? [] : (rows ?? []).filter((row) => !isOurs(row) && row.result?.data?.items?.length);
        return choose.call(this, others.length ? others : rows, ...more);
      };
    }

    const titles = (row) => row.result.data.items.map((item) => item.id).join();
    const byId = (rows) => new Map((rows ?? []).map((row) => [row.addonId, row]));
    /** Notes which rows the home does not have yet, and whether it has one too many. */
    function look() {
      const before = byId(drawn);
      const now = byId(next);
      if ([...before.keys()].some((id) => !now.has(id))) gone = true;
      const more = next.filter((row) => !before.has(row.addonId));
      if (!drawn) top = more.length > 0;
      for (const { addonId } of more) fresh.add(`${addonId}_series_${CATALOG}`);
    }
    function goTo(rowKey) {
      home.clearStoredReturnFocusState();
      home.isRestoringFocusFromBack = false;
      home.setSidebarExpanded(false);
      home.restoreFocusState({ layoutMode: home.layoutMode, focusKind: "item", rowKey, itemIndex: 0, mainScrollTop: home.getHomeViewport()?.scrollTop });
    }
    /**
     * Nuvio stays at the title where somebody was, and new rows can be above that and out of sight. So whoever has
     * switched them on is taken to the first one, unless they are on their way already.
     */
    function lead() {
      if (!fresh.size || home.isInitialHomeLoading || !isOpen()) return;
      const all = [...home.container.querySelectorAll("[data-row-key]")].map((node) => node.dataset.rowKey);
      met = all.filter((key) => fresh.has(key));
      if (home.hasUserInteractedSinceHomePaint) return leave();
      const rowKey = top ? all[0] : met[0];
      const now = home.getCurrentFocusedNode()?.closest("[data-row-key]")?.dataset.rowKey;
      // At its top the home can have a large picture above all rows.
      if (met.length && now !== rowKey && !(top && !now)) goTo(rowKey);
    }
    /** Whoever was in a row that is gone now is at the top again, but Nuvio does not scroll there. */
    function settle() {
      const node = gone && home.getCurrentFocusedNode();
      gone = false;
      const row = node && node.closest("[data-row-key]");
      if (row && !home.hasUserInteractedSinceHomePaint && !home.isNodeWithinMainViewport(node)) goTo(row.dataset.rowKey);
    }
    /** From here on those that the home has shown are like any other row. */
    function leave() {
      if (met.length) top = false;
      for (const key of met.splice(0)) fresh.delete(key);
    }
    /** Puts our rows into the home: all of them as they are now, or only some while the others stay as they were. */
    function show(ids) {
      const before = byId(drawn);
      look();
      drawn = next.map((row) => {
        const old = before.get(row.addonId);
        return !ids || !old || ids.has(row.addonId) || titles(old) === titles(row) ? row : old;
      });
      if (!isOpen()) return;
      if (home.isInitialHomeLoading) return first();
      home.rows = home.sortAndFilterRows(home.rows, home.collections);
      home.requestBackgroundRender();
    }
    let starting = 0;
    /** At a start ours do not wait for any addon. Nuvio puts its rows of the last time below them, and what the addons answer. */
    function first(waited = 0) {
      clearTimeout(starting);
      if (!home.isInitialHomeLoading || !drawn?.length || !isOpen()) return;
      home.rows = home.sortAndFilterRows(home.rows, home.collections);
      if (!home.rows.length) return;
      // What somebody goes on watching comes first, and so do rows that they have moved above ours.
      if (!home.continueWatchingInitialResolved || (waited < KEPT && !order.get().order[0]?.startsWith(ID))) {
        starting = setTimeout(() => careful("rows", () => first(waited + SOON)), SOON);
        return;
      }
      home.heroCandidates = home.collectHeroCandidates(home.rows);
      home.heroItem ||= home.pickInitialHero();
      home.releaseInitialHomeLoading();
      home.requestBackgroundRender();
    }

    let turn = 0;
    let past = [];
    let waits = new Set(); // rows that are not yet what the settings ask for
    /** Reads what is known by now. `renew` also has new rows made for those that are old, and `all` shows each one at once. */
    async function gather({ renew = true, all = false } = {}) {
      const mine = ++turn;
      let rows = [];
      if (study.adviceOwn().rows.on) {
        if (renew) past = await seen();
        const question = { do: "rows", seen: past };
        ({ rows } = renew ? await study.askAdvice(question, () => gather({ renew: false }).catch(failed("rows"))) : await study.advice.answer({ ...question, own: study.adviceOwn() }));
      }
      if (mine !== turn) return;
      const waited = waits;
      waits = new Set(rows.filter((row) => row.other).map((row) => ID + row.id));
      said = new Map(rows.map((row) => [row.id, row]));
      const made = await home.fetchCatalogRows(rows.filter((row) => row.metas.length).map(({ id, name }) => ({ addonBaseUrl: BASE + id, addonId: ID + id, addonName: "Nuvigo", catalogId: CATALOG, catalogName: name, type: "series", supportsSkip: false, skipStep: 100, extraArgs: {} })));
      if (mine !== turn) return;
      const started = next === null;
      const before = byId(next);
      const same = (row, old) => old && old.catalogName === row.catalogName && JSON.stringify(old.result) === JSON.stringify(row.result);
      next = made.map((row) => (same(row, before.get(row.addonId)) ? before.get(row.addonId) : row));
      show(started || all ? null : waited);
    }
    const again = (how) => gather(how).catch(failed("rows"));

    // A row is ready long before all of them are.
    let soon = 0;
    study.adviceKept = (name) => {
      if (!waits.has(ID + name.replace(/^row\./, ""))) return;
      clearTimeout(soon);
      soon = setTimeout(again, 120, { renew: false });
    };
    let changed = 0;
    let last = 0;
    return {
      start: () => again(),
      first,
      lead,
      settle,
      leave,
      changed() {
        clearTimeout(changed);
        changed = setTimeout(again, 400, { all: true });
      },
      /** Before somebody comes to the home. True if it has to be drawn again, because Nuvio only looks whether rows have come or gone. */
      enter() {
        const news = next !== null && (next.length !== drawn.length || next.some((row, i) => row !== drawn[i]));
        if (news) {
          look();
          drawn = next;
        }
        return news;
      },
      /** A moment after that: what was watched since then goes. */
      entered() {
        if (Date.now() - last < REST) return;
        last = Date.now();
        void again();
      },
    };
  }

  // ---- Numbers ----

  function startNumbers(home) {
    let shown = "";
    let asked = 0;
    const draw = () => {
      const head = home.container?.querySelector(".home-row-head, .home-grid-section-divider");
      const old = home.container?.querySelector(".nuvigo-numbers");
      if (old && (!shown || old.parentElement !== head)) old.remove();
      if (!shown || !head) return;
      head.classList.add("nuvigo-head");
      const node = head.querySelector(".nuvigo-numbers") ?? study.make("div", "nuvigo-numbers", head);
      if (node.textContent !== shown) node.textContent = shown;
    };
    const say = ({ parts }) => {
      shown = parts.map((part) => part.text).join("  ·  ");
      careful("numbers", draw);
    };
    return {
      draw,
      ask() {
        // Not with each drawing: there are many of them.
        if (Date.now() - asked < 20000) return;
        asked = Date.now();
        void study.askAdvice({ do: "numbers" }, say).then(say, failed("numbers"));
      },
      changed: () => (asked = 0),
    };
  }

  // ---- The page of a title ----

  function startTitle(detail) {
    const lines = new Map(); // the last ones, so that a new drawing has it at once
    const text = (parts) => parts.filter(({ id }) => !["difficulty", "known"].includes(id)).map((part) => `<span>${study.escape(part.text)}</span>`).join('<span class="detail-meta-dot"></span>');
    const { renderHeroMetaRows } = detail;
    detail.renderHeroMetaRows = function (meta) {
      const html = renderHeroMetaRows.apply(this, arguments);
      study.redrawPage = () => {
        const old = document.querySelector(".detail-meta-stack");
        if (old && this.meta === meta) old.outerHTML = this.renderHeroMetaRows(meta);
      };
      return careful("title", () => {
        const { title: wants } = study.adviceOwn();
        if (!wants.on || !meta?.name || !wants.show.some((id) => !["difficulty", "known"].includes(id))) return html;
        const { itemId, originalItemId, itemType } = this.params ?? {};
        const title = { id: itemId, more: [originalItemId, meta.imdbId ?? meta.imdb_id, meta.tmdbId && `tmdb:${meta.tmdbId}`].filter(Boolean), film: (meta.type ?? itemType) === "movie", name: meta.name, year: Number(String(meta.releaseInfo ?? meta.year ?? "").slice(0, 4)) || 0 };
        const key = `${title.film}:${itemId}`;
        const say = ({ parts }) => {
          lines.set(key, text(parts));
          for (const node of document.querySelectorAll(".nuvigo-line-of-title")) if (node.dataset.key === key && node.innerHTML !== lines.get(key)) node.innerHTML = lines.get(key);
        };
        if (!lines.has(key)) lines.set(key, "");
        void study.askAdvice({ do: "title", title }, say).then(say, failed("title"));
        const line = `<div class="detail-meta-row secondary nuvigo-line-of-title" data-key="${study.escape(key)}">${lines.get(key)}</div>`;
        return html.replace(/<\/div>\s*$/, `${line}</div>`);
      }) ?? html;
    };
  }

  study.startHome = () => {
    const { HomeScreen: home } = study.shared("ui/screens/home/homeScreen");
    const rows = startRows(home);
    const numbers = startNumbers(home);
    const { mount, render } = home;
    let old = false; // what it shows is from before something was changed
    let coming = false;

    home.render = function () {
      const out = render.apply(this, arguments);
      old = false;
      if (!coming) careful("rows", () => (rows.lead(), rows.settle()));
      careful("numbers", numbers.draw);
      careful("numbers", numbers.ask);
      careful("titles", study.fillTitles);
      return out;
    };
    home.mount = function () {
      careful("rows", rows.leave);
      old = careful("rows", rows.enter) || old;
      coming = true; // Nuvio puts the focus where it was after it has drawn
      const out = mount.apply(this, arguments);
      coming = false;
      Promise.resolve(out).then(() => (rows.first(), rows.lead(), rows.settle())).catch(failed("rows"));
      // Who comes back finds the home as it was, and Nuvio draws nothing.
      if (old) careful("rows", () => home.requestBackgroundRender());
      careful("numbers", numbers.ask);
      setTimeout(() => careful("rows", rows.entered), SETTLED);
      return out;
    };
    /** After a change of what is said about titles. */
    study.redrawTitles = () => {
      home.rowMarkupCache = null;
      old = true;
      careful("titles", () => home.requestBackgroundRender()); // which does nothing on another page
      careful("titles", () => study.redrawPage?.());
    };
    const begin = () => study.beginTitles().catch(failed("titles"));
    study.adviceChanged = () => {
      numbers.changed();
      rows.changed();
      void begin();
    };
    study.whenLoaded("detail", ({ MetaDetailsScreen }) => startTitle(MetaDetailsScreen));
    void rows.start();
    void begin();
  };
})();
