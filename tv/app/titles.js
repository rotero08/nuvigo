// What Jiten says about every title, next to the rating of IMDb and below posters, on Samsung and LG TVs. The places in
// Nuvio's pages that ask for it are in the seventh patch, and home.js draws them again when something has changed.
//
// The difficulty is there at once, because the list of all titles is kept (titles/build.py). How much of a title somebody
// knows is asked for when it is drawn, and put into the page as it is.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const PAUSE = 250; // ms, because the titles of a page are drawn one after another
  const AT_ONCE = 100; // titles in one question

  let shows = null; // what somebody wants to see of a title, or null
  let found = new Map(); // what the list has about the titles that were drawn
  let known = new Map(); // how much of them somebody knows, in percent, by Jiten's number
  let asked = new Set();
  let wanted = new Set();
  let asking = false;
  let turn = 0; // it changes with the settings and with the list

  // ---- For Nuvio's pages. What fails here is nothing to them ----

  /** `item` is a title as Nuvio has it on any of its pages. */
  function about(item) {
    if (!shows || !item) return null;
    const film = (item.type ?? item.apiType ?? item.contentType) === "movie";
    const id = item.contentId || item.id;
    const key = `${film}:${id}`;
    if (!found.has(key)) found.set(key, study.advice.about({ id, more: [item.imdbId, item.imdb_id, item.tmdbId && `tmdb:${item.tmdbId}`].filter(Boolean), film, name: item.name || item.title, year: Number(String(item.releaseInfo || item.year || "").slice(0, 4)) || 0 }));
    const its = found.get(key);
    if (its && shows.known) want(its.deck);
    return its;
  }
  const careful = (work) => {
    try {
      return work() || "";
    } catch (error) {
      study.report("titles", error);
      return "";
    }
  };
  /** The difficulty, and how much of it somebody knows as soon as that is known. */
  const text = (hard, deck) => [hard, shows.known && known.get(deck) > 0 && `${known.get(deck)} %`].filter(Boolean).join(" · ");
  function node(name, { deck }, hard, sign = "") {
    const said = text(hard, deck);
    return said && `<span class="${name}" data-deck="${deck}" data-hard="${study.escape(hard)}">${sign}<span>${study.escape(said)}</span></span>`;
  }

  /** "Jiten 1.1 Easy · 90 %" */
  study.rating = (item) =>
    careful(() => {
      const its = about(item);
      return its && node("nuvigo-rating", its, shows.difficulty ? `${its.number} ${its.level}` : "", "<b>Jiten</b>");
    });
  /** "Easy 1.1 · 90 %", which stands below a poster instead of the year. */
  study.below = (item) =>
    careful(() => {
      const its = shows?.posters && about(item);
      return its && node("nuvigo-below", its, shows.difficulty ? `${its.level} ${its.number}` : "");
    });

  /** The same as a line of its own, for the pages where Nuvio has nothing below the name. */
  study.lineBelow = (item) => {
    const said = study.below(item);
    return said && `<div class="seeall-card-year" dir="ltr">${said}</div>`;
  };

  // ---- How much somebody knows ----

  function want(deck) {
    if (asked.has(deck)) return;
    wanted.add(deck);
    if (!asking) setTimeout(ask, PAUSE);
    asking = true;
  }
  /** Asks for some of them: the last ones first, as the title with the focus is drawn after its row. */
  async function ask() {
    const mine = turn;
    const some = [...wanted].slice(-AT_ONCE);
    for (const deck of some) {
      wanted.delete(deck);
      asked.add(deck);
    }
    const said = some.length ? await study.advice.answer({ do: "known", own: study.adviceOwn(), decks: some, fresh: true }).catch(() => null) : null;
    if (mine === turn && said) learn(said.known);
    asking = wanted.size > 0;
    if (asking) setTimeout(ask, PAUSE);
  }
  function learn(more) {
    let news = false;
    for (const [deck, percent] of Object.entries(more ?? {})) {
      news ||= known.get(Number(deck)) !== percent;
      known.set(Number(deck), percent);
    }
    if (!news) return;
    // Without a difficulty, nothing stands there yet that could get the number.
    if (shows && !shows.difficulty) study.redrawTitles?.();
    study.fillTitles();
  }
  /** Puts what is known by now into the pages. They keep what they have drawn once, so it is done after each drawing, too. */
  study.fillTitles = () => {
    if (!shows?.known) return;
    for (const one of document.querySelectorAll(".nuvigo-rating, .nuvigo-below")) {
      const said = text(one.dataset.hard, Number(one.dataset.deck));
      if (said && one.lastChild.textContent !== said) one.lastChild.textContent = said;
    }
  };

  // ---- The list and the settings ----

  /** Begins again with what is on now. The first time the list has to come from GitHub, which takes a moment. */
  async function begin() {
    const mine = ++turn;
    const own = study.adviceOwn();
    const { on, show, posters } = own.title;
    const next = on ? { difficulty: show.includes("difficulty"), known: show.includes("known") && Boolean(own.keys.jiten), posters } : null;
    const there = next && (await study.advice.open());
    const kept = there && next.known ? (await study.advice.answer({ do: "known", own })).known : {};
    if (mine !== turn) return;
    shows = there ? next : null;
    known = new Map(Object.entries(kept).map(([deck, percent]) => [Number(deck), percent]));
    [found, asked, wanted] = [new Map(), new Set(), new Set()];
    study.redrawTitles?.();
  }
  /** Also gets a new list when the old one is a few days old. */
  study.beginTitles = async () => {
    await begin();
    if (study.adviceOwn().title.on) await study.askAdvice({ do: "list" }, () => begin().catch((error) => study.report("titles", error)));
  };
})();
