// What advice.js says, in Nuvio's own pages on Samsung and LG TVs: rows on the home, a few numbers next to the title of
// its first row, and a line on the page of a title.
//
// For Nuvio the rows belong to a media server at home. So its settings for the home can move, hide and rename them, and
// nothing of them gets into the account.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const ID = "media-server-nuvigo-";
  const BASE = "nuvio-server://nuvigo-";
  const CATALOG = "resume"; // Nuvio writes no "Series" or "Movies" behind the title of this one

  const rows = () => globalThis.NuvigoAdvice.rows(study.adviceOwn());
  const careful = (name, work) => {
    try {
      return work();
    } catch (error) {
      study.report(name, error);
    }
  };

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

  const addon = ({ id, name }) => ({
    id: ID + id, name: "Nuvigo", displayName: "Nuvigo", version: "1", baseUrl: BASE + id, types: ["movie", "series"], resources: [{ name: "catalog", types: [] }],
    catalogs: [{ id: CATALOG, type: "series", apiType: "series", name, extra: [] }],
  });

  function startRows(home) {
    const { MediaServerRepository: servers } = study.shared("data/mediaserver/mediaServerRepository");
    const { catalogRepository } = study.shared("data/repository/catalogRepository");
    const { HomeCatalogStore: order } = study.shared("data/local/homeCatalogStore");
    const { addons, catalog } = servers;
    servers.addons = function () {
      const own = careful("rows", () => rows().map(addon)) ?? [];
      // A new row starts at the top. After that it is where somebody moves it.
      const keys = own.map(({ id }) => `${id}_series_${CATALOG}`).filter((key) => !order.get().order.includes(key));
      if (keys.length) order.setOrder([...keys, ...order.get().order], { silentSync: true });
      return [...addons.apply(this, arguments), ...own];
    };
    servers.catalog = async function ({ addonBaseUrl, skip }) {
      if (!String(addonBaseUrl).startsWith(BASE)) return catalog.apply(this, arguments);
      const id = addonBaseUrl.slice(BASE.length);
      const own = rows().find((row) => row.id === id);
      if (!own) return { status: "error", message: "servers_failure_not_found" };
      const { metas } = await study.askAdvice({ do: "row", id, seen: await seen() }, ({ metas: found }) => {
        // The first time it takes a moment, and the home is there before.
        if (!metas.length && found.length) again();
      });
      const items = skip ? [] : metas.map((meta) => ({ ...catalogRepository.mapMeta(meta), nuvigo: meta.status?.slice(2), addonBaseUrl: "", addonId: ID + id, addonName: "Nuvigo", catalogType: meta.type }));
      return { status: "success", data: { addonId: ID + id, addonName: "Nuvigo", addonBaseUrl, catalogId: CATALOG, catalogName: own.name, apiType: "series", items, isLoading: false, hasMore: false, currentPage: 0, supportsSkip: false, skipStep: 100, nextSkip: 0 } };
    };

    // Who comes back to the home finds it as it was, unless something has changed. Nuvio would take our rows for a change.
    const { buildHomeRouteInputSignature: sign } = home;
    home.buildHomeRouteInputSignature = function (all) {
      const signed = sign.call(this, all?.filter((one) => !String(one.id).startsWith(ID)));
      const { rows: on, title, keys } = study.adviceOwn();
      return signed && `${signed} ${JSON.stringify(on.on && [on, title, keys])}`;
    };
    const again = () => {
      if (study.shared("ui/navigation/routerState")?.Router?.getCurrent?.() !== "home") home.loadedHomeRouteInputSignature = "";
      else careful("rows", () => home.requestHomeBackgroundRefresh({ preserveReturnState: true, reason: "nuvigo" }));
    };
  }

  // ---- Numbers ----

  function startNumbers(home) {
    let shown = "";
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
    let asked = 0;
    const ask = () => {
      // Not with each drawing: there are many of them.
      if (Date.now() - asked < 20000) return;
      asked = Date.now();
      void study.askAdvice({ do: "numbers" }, say).then(say, (error) => study.report("numbers", error));
    };
    const { mount, render } = home;
    home.render = function () {
      const out = render.apply(this, arguments);
      careful("numbers", draw);
      ask();
      return out;
    };
    // Who comes back finds the home as it was, and nothing is drawn.
    home.mount = function () {
      careful("numbers", ask);
      return mount.apply(this, arguments);
    };
    study.adviceChanged = () => (asked = 0);
  }

  // ---- The page of a title ----

  function startTitles(detail) {
    const lines = new Map(); // the last ones, so that a new drawing has it at once
    const text = (parts) => parts.map((part) => `<span>${study.escape(part.text)}</span>`).join('<span class="detail-meta-dot"></span>');
    const { renderHeroMetaRows } = detail;
    detail.renderHeroMetaRows = function (meta) {
      const html = renderHeroMetaRows.apply(this, arguments);
      return careful("title", () => {
        if (!study.adviceOwn().title.on || !meta?.name) return html;
        const { itemId, originalItemId, itemType } = this.params ?? {};
        const title = { id: itemId, more: [originalItemId, meta.imdbId ?? meta.imdb_id, meta.tmdbId && `tmdb:${meta.tmdbId}`].filter(Boolean), film: (meta.type ?? itemType) === "movie", name: meta.name, year: Number(String(meta.releaseInfo ?? meta.year ?? "").slice(0, 4)) || 0 };
        const key = `${title.film}:${itemId}`;
        const say = ({ parts }) => {
          lines.set(key, text(parts));
          for (const node of document.querySelectorAll(".nuvigo-line-of-title")) if (node.dataset.key === key && node.innerHTML !== lines.get(key)) node.innerHTML = lines.get(key);
        };
        if (!lines.has(key)) lines.set(key, "");
        void study.askAdvice({ do: "title", title }, say).then(say, (error) => study.report("title", error));
        const line = `<div class="detail-meta-row secondary nuvigo-line-of-title" data-key="${study.escape(key)}">${lines.get(key)}</div>`;
        return html.replace(/<\/div>\s*$/, `${line}</div>`);
      }) ?? html;
    };
  }

  study.startHome = () => {
    const { HomeScreen } = study.shared("ui/screens/home/homeScreen");
    startRows(HomeScreen);
    startNumbers(HomeScreen);
    study.whenLoaded("detail", ({ MetaDetailsScreen }) => startTitles(MetaDetailsScreen));
  };
})();
