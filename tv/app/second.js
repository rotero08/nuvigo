// A second subtitle at the other end of the picture, in a language of its own: a translation, or the language that is
// learned when the main one is a translation already.
//
// The TV's player gives the text of one track, so this one is read by us: from the address of an addon, or from
// inside of the file with the service that Nuvio brings along, a piece at a time. Nuvio's own code draws it, on
// a stand-in for the player that has its own lines and its own place, so it looks like the first subtitle.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  // Seconds of a file that are read at once. The service asks for each line on its own, and reads just what is asked
  // for up to a minute. So the first piece is short, to be there soon.
  const FIRST = 15;
  const PIECE = 60;
  const AHEAD = 30;
  const AGAIN = 15000; // after a failure in the middle of a video
  const READER = 2715; // the port of the service that reads files
  const PATIENCE = 8000; // for Nuvio to look into the file, before the subtitle of an addon is taken
  const PICTURES = /pgs|hdmv|vobsub|dvd|dvb|bitmap/i;
  const LATER = /sign|song|commentary|sdh|\bcc\b|closed/i;

  let player = null;
  // `choice` is a track that somebody has chosen, and `delay` are milliseconds, later when above zero.
  const now = { video: "", id: "", language: "", title: "", source: null, screen: null, node: null, start: 0, end: 0, loading: null, wait: 0, failed: new Set(), choice: null, since: 0, delay: 0 };
  study.second = now;

  const wants = () => study.settings.second && study.learns();
  const number = (value) => (value === null || value === undefined || value === "" ? NaN : Number(value));

  /** Where the text of a track is, or null when we cannot get it. */
  function sourceOf(option) {
    const track = option.entry?.track;
    if (!track) return null;
    if (option.sourceType === "addon") return track.url ? { url: String(track.url), track } : null;
    // The list of the TV's player does not say where in the file a track is. Nuvio's own look into the file does.
    const inside = track.avplayTrackIndex === undefined ? track : player.getEmbeddedSubtitleTrackForAvPlayTrack?.(track, track.avplayTrackIndex);
    if (!inside) return null;
    const codec = [track, inside].map((t) => `${t.codec ?? ""} ${t.format ?? ""} ${t.codecId ?? ""}`).join(" ");
    if (track.bitmapSubtitle || inside.bitmapSubtitle || PICTURES.test(codec)) return null;
    const [ordinal, id] = [number(inside.sourceTrackOrdinal), number(inside.sourceTrackId)];
    if (/tx3g|mov_text/i.test(codec)) return id > 0 ? { trackNumber: id } : null;
    return ordinal >= 0 ? { trackOrdinal: ordinal } : null;
  }

  // The track and its delay are kept for each video, as Nuvio does it for the first one.
  const KEPT = "nuvigo.second";
  const videoId = () => String(player.getSubtitleDelayPreferenceVideoId?.() ?? "");
  function kept() {
    try {
      const list = JSON.parse(localStorage.getItem(KEPT));
      return Array.isArray(list) ? list : [];
    } catch (_) {
      return [];
    }
  }
  function keep() {
    const video = videoId();
    if (!video) return;
    const others = kept().filter((k) => k.video !== video);
    localStorage.setItem(KEPT, JSON.stringify([...(now.choice || now.delay ? [{ video, id: now.choice ?? now.id, chosen: Boolean(now.choice), delay: now.delay }] : []), ...others].slice(0, 200)));
  }

  /** The most likely ones come first: those in the file fit the video. */
  const order = (o) => (o.isForced ? 4 : 0) + (o.sourceType === "addon" ? 2 : 0) + (LATER.test(`${o.title} ${o.meta ?? ""}`) ? 1 : 0);
  now.order = order;
  now.canShow = (o) => !o.disabled && Boolean(sourceOf(o));

  const all = () => player.collectSubtitleOptionItems?.() ?? [];
  const wanted = () => study.secondLanguages(now.main());
  const fits = (o, code) => !o.selected && !o.isForced && study.isIn(o.languageKey, code);

  /** The tracks in the best language that there is one in, and the one that was chosen, whatever its language is. */
  function tracks() {
    const ready = all().filter((o) => !o.selected && now.canShow(o) && !now.failed.has(o.id));
    const code = wanted().find((code) => ready.some((o) => fits(o, code)));
    return ready
      .filter((o) => o.id === now.choice || (code && fits(o, code)))
      .map((o, i) => [o, i])
      .sort(([a, i], [b, k]) => order(a) - order(b) || i - k)
      .map(([o]) => o);
  }

  function stop() {
    clearTimeout(now.screen?.htmlSubtitleRenderTimer);
    if (now.screen) now.screen.htmlSubtitleCues = [];
    now.node?.remove();
    Object.assign(now, { id: "", language: "", title: "", source: null, screen: null, node: null, start: 0, end: 0, loading: null, wait: 0 });
    document.documentElement.classList.remove("nuvigo-original-top");
  }

  /** The stand-in: it reads from the player what it does not have itself, and writes nothing into it. */
  function standIn(node) {
    const screen = Object.create(player);
    return Object.assign(screen, {
      uiRefs: { htmlSubtitles: node },
      htmlSubtitleCues: [],
      htmlSubtitleCueIndex: null,
      htmlSubtitleActiveCueKey: "",
      htmlSubtitleRenderTimer: null,
      htmlSubtitleRenderLoopActive: false,
      htmlSubtitleSelectedId: "nuvigo-second",
      selectedAddonSubtitleId: null,
      subtitleRtlSession: null,
      subtitleRtlKey: "",
      subtitleDelayMs: now.delay,
      renderHtmlSubtitleOverlayCue(cues) {
        player.renderHtmlSubtitleOverlayCue.call(this, cues);
        apart();
      },
    });
  }

  function show(body, more) {
    const parsed = player.parseSubtitleCues(String(body ?? ""));
    // Its place is the other end of the picture, whatever the file says.
    const cues = parsed.filter((cue) => cue.text?.trim()).map(({ start, end, text }) => ({ start, end, text }));
    const known = more ? now.screen.htmlSubtitleCues : [];
    const is = new Set(known.map((cue) => `${cue.start} ${cue.text}`));
    now.screen.htmlSubtitleCues = [...known, ...cues.filter((cue) => !is.has(`${cue.start} ${cue.text}`))].sort((a, b) => a.start - b.start);
    now.screen.scheduleHtmlSubtitleOverlayRender();
    if (!now.screen.htmlSubtitleCues.length) now.screen.renderHtmlSubtitleOverlayCue([]);
    return cues.length;
  }

  async function read(source, start, length) {
    if (source.url) {
      const raw = await player.fetchSubtitleRawBody(source.url, { timeoutMs: 15000, languageHint: now.language, subtitleHeaders: source.track.headers });
      let body = raw?.body ?? "";
      if (/^\s*\[Script Info\]|^Dialogue:/im.test(body)) body = plain(body);
      return { body, start: 0, end: Infinity };
    }
    const { TizenEngineFsService: service } = study.shared("platform/tizen/tizenEngineFsService");
    const ready = await service.ensureStarted({ purpose: "subtitle" });
    if (ready?.status !== "success") throw new Error(ready?.detail || "the service that reads files does not start");
    const address = new URL(service.getLocalBaseUrls()[0]);
    address.port = READER;
    address.pathname = source.trackNumber ? "/tx3g" : "/embedded-text";
    address.search = new URLSearchParams({ url: player.getTrackProbeUrl(), ...source, startSeconds: start, endSeconds: start + length });
    const stop = new AbortController();
    const late = setTimeout(() => stop.abort(), 60000);
    const answer = await fetch(address, { cache: "no-store", signal: stop.signal }).finally(() => clearTimeout(late));
    const piece = await answer.json();
    if (!answer.ok || piece.returnValue === false) throw new Error(piece.errorText || `the file cannot be read (${answer.status})`);
    return { body: piece.body, start, end: start + length };
  }

  /** The dialogue of an ASS file as plain lines. */
  function plain(body) {
    const time = (t) => t.trim().replace(/^(\d):/, "0$1:").replace(/\.(\d\d)$/, ".$10");
    const out = ["WEBVTT", ""];
    for (const [, start, end, text] of body.matchAll(/^Dialogue:[^,]*,([^,]*),([^,]*),(?:[^,]*,){6}(.*)$/gm)) {
      const said = text.replace(/\{[^}]*\}/g, "").replace(/\\[Nn]/g, "\n").replace(/\\h/g, " ").trim();
      if (said && !/\\p[1-9]/.test(text)) out.push(`${time(start)} --> ${time(end)}`, said, "");
    }
    return out.join("\n");
  }

  async function load(seconds) {
    const { id, source } = now;
    const more = seconds >= now.start && seconds < now.end;
    const piece = { from: more ? now.end : Math.floor(seconds), to: more ? now.end + PIECE : Math.floor(seconds) + FIRST };
    now.loading = piece;
    try {
      const got = await read(source, piece.from, piece.to - piece.from);
      if (now.loading !== piece) return;
      Object.assign(now, { start: more ? now.start : got.start, end: got.end });
      if (!show(got.body, more) && source.url) throw new Error("the subtitle is empty");
      now.loading = null;
    } catch (error) {
      if (now.loading !== piece) return;
      now.loading = null;
      now.wait = Date.now() + AGAIN;
      // One that has worked can fail for a moment. Another one is taken when it never has.
      if (now.end > 0 && !source.url) return;
      now.failed.add(id);
      console.warn("[Nuvigo] second subtitle", error?.message ?? error);
      stop();
    }
  }

  function look() {
    const video = study.inPlayer() ? String(player.getTrackProbeUrl?.() ?? "") : "";
    if (video !== now.video) {
      stop();
      now.failed.clear();
      const before = video ? kept().find((k) => k.video === videoId()) : null;
      Object.assign(now, { video, choice: before?.chosen ? before.id : null, since: Date.now(), delay: 0 });
    }
    if (!video || !wants()) return now.id ? stop() : undefined;
    const main = document.getElementById("playerHtmlSubtitles");
    if (!main) return;
    const list = tracks();
    const [best] = wanted();
    if (!list.length || list[0].sourceType === "addon" || !fits(list[0], best)) {
      const known = all().some((o) => o.sourceType === "internal" && fits(o, best) && !now.failed.has(o.id));
      if (!now.id && known && Date.now() - now.since < PATIENCE) return;
    }
    // It stays the same one while the list grows, unless a better kind is found.
    const chosen = list.find((o) => o.id === now.choice) ?? list.find((o) => o.id === now.id && o.sourceType === list[0].sourceType) ?? list[0];
    if (!chosen) return now.id ? stop() : undefined;
    if (chosen.id !== now.id || !now.node?.isConnected) {
      stop();
      const before = kept().find((k) => k.video === videoId() && k.id === chosen.id);
      now.delay = Number(before?.delay) || 0;
      const node = study.make("div", "player-html-subtitles nuvigo-second hidden", main.parentElement);
      node.id = "nuvigoSecondSubtitles";
      Object.assign(now, { id: chosen.id, language: String(chosen.languageKey ?? ""), title: [chosen.title, chosen.sourceLabel].filter(Boolean).join(", "), source: sourceOf(chosen), node, screen: standIn(node) });
    }
    // The size, the colour and the room for the controls are set on the first one.
    now.node.style.cssText = main.style.cssText;
    now.node.classList.toggle("player-html-subtitles-block-background", main.classList.contains("player-html-subtitles-block-background"));
    document.documentElement.classList.toggle("nuvigo-original-top", study.settings.original === "top");
    // Nuvio draws styled lines higher while its controls are there.
    const styled = document.getElementById("playerAssSubtitles");
    if (styled?.firstElementChild) study.beforeRead(styled);
    apart();
    const seconds = Math.max(0, (Number(player.getPlaybackCurrentSeconds?.()) || 0) - now.delay / 1000);
    const inside = seconds >= now.start && seconds < now.end;
    // After a jump the piece on its way can be the wrong one, and nobody waits for that.
    const coming = now.loading && (now.source.url || inside || (seconds >= now.loading.from && seconds < now.loading.to));
    if (coming || Date.now() < now.wait) return;
    if (!inside || seconds > now.end - AHEAD) return void load(seconds);
  }

  // ---- Places ----

  const edge = () => (document.documentElement.classList.contains("nuvigo-in-bar") ? 0.43 : 0.06); // of the height, as in study.css
  const rects = (nodes) => nodes.filter((n) => n.textContent.trim()).map((n) => ({ n, r: n.getBoundingClientRect() })).filter(({ r }) => r.width && r.height);

  /** Styled subtitles have their places from the file. Those at the bottom go up as one when the original is at the top. Says whether it has moved any. */
  study.beforeRead = (box) => {
    if (box.id !== "playerAssSubtitles") return false;
    const all = [...box.querySelectorAll(".ASS-dialogue")];
    for (const node of all) study.shift(node, 0);
    if (!document.documentElement.classList.contains("nuvigo-original-top")) return false;
    const found = rects(all);
    const low = found.filter(({ r }) => (r.top + r.bottom) / 2 > innerHeight * 0.6);
    if (!low.length) return false;
    // The controls push lines up. The upper one of two can then be above the middle, and still belongs to the lower one.
    const onTop = (a, b) => Math.abs(b.top - a.bottom) < a.height * 0.6 && a.left < b.right && a.right > b.left;
    for (let next; (next = found.find((f) => !low.includes(f) && low.some(({ r }) => onTop(f.r, r)))); ) low.push(next);
    const way = Math.min(...low.map(({ r }) => r.top)) - innerHeight * edge();
    for (const { n } of low) study.shift(n, -way);
    return true;
  };

  /** A sign can be where the second subtitle belongs. Then that one goes past it. */
  function apart() {
    const { node } = now;
    if (!node || node.classList.contains("hidden")) return;
    const cue = node.firstElementChild;
    if (!cue) return;
    study.shift(cue, 0);
    const top = study.settings.original !== "top";
    const others = rects([...(document.getElementById("playerAssSubtitles")?.querySelectorAll(".ASS-dialogue") ?? []), ...document.querySelectorAll("#playerHtmlSubtitles .player-html-subtitle-cue")]);
    const own = cue.getBoundingClientRect();
    let way = 0;
    for (let i = 0; i < 4; i++) {
      const hit = others.find(({ r }) => r.left < own.right && r.right > own.left && r.top < own.bottom + way && r.bottom > own.top + way);
      if (!hit) break;
      way = top ? hit.r.bottom - own.top + 8 : hit.r.top - own.bottom - 8;
    }
    // Nothing is gained when it ends in the middle of the picture.
    if (way && Math.abs(way) < innerHeight * 0.3) study.shift(cue, way);
  }

  /** The language of the first subtitle as far as Nuvio knows it, "off" when it is switched off, or nothing before there is one. */
  now.main = () => {
    const code = (player ? all() : []).find((o) => o.selected)?.languageKey;
    return code === "__off__" ? "off" : code;
  };
  /** Words are looked up in the main subtitle. In this one when only it is known to be in the language that is learned. */
  now.hasWords = () => Boolean(now.node?.isConnected && study.inLearned(now.language)) && study.inLearned(now.main()) !== true;

  /** Somebody chooses a track, or none. */
  let choosing = false;
  now.choose = (option) => {
    if (!option) return study.set("second", false);
    choosing = true;
    if (!study.settings.second) study.set("second", true);
    // The language that is learned comes by itself where it is needed, and the other videos keep their translation.
    if (study.inLearned(option.languageKey) === false && !study.isIn(option.languageKey, study.settings.secondLanguage)) study.set("secondLanguage", option.languageKey);
    choosing = false;
    now.failed.delete(option.id);
    now.choice = option.id;
    look();
    keep();
  };

  now.setDelay = (ms) => {
    now.delay = Math.min(180000, Math.max(-180000, Math.round(ms) || 0));
    keep();
    if (!now.screen) return;
    now.screen.subtitleDelayMs = now.delay;
    if (now.screen.htmlSubtitleCues.length) now.screen.scheduleHtmlSubtitleOverlayRender();
  };

  /** The next track in the same language. */
  study.nextSecond = () => {
    const list = tracks();
    if (list.length < 2) return;
    now.choose(list[(list.findIndex((o) => o.id === now.id) + 1) % list.length]);
  };
  /** The bar for the delay is at the top, where one of them is. That one goes below it. */
  now.makeRoom = (bar) => {
    const { classList } = document.documentElement;
    if (classList.contains("nuvigo-in-bar") === bar) return;
    classList.toggle("nuvigo-in-bar", bar);
    const box = document.getElementById("playerAssSubtitles");
    if (box) study.beforeRead(box);
    apart();
  };
  study.secondChanged = (key) => {
    if (!player || choosing) return;
    if (key === "secondLanguage") {
      now.choice = null;
      if (study.inPlayer()) keep();
    }
    if (key !== "original") now.failed.clear();
    look();
    const box = document.getElementById("playerAssSubtitles");
    if (box) study.beforeRead(box);
    apart();
  };

  study.startSecond = () =>
    study.whenLoaded("player", ({ PlayerScreen }) => {
      player = PlayerScreen;
      for (const name of ["collectSubtitleOptionItems", "renderHtmlSubtitleOverlayCue", "scheduleHtmlSubtitleOverlayRender", "parseSubtitleCues", "fetchSubtitleRawBody", "getTrackProbeUrl"]) {
        if (typeof player[name] !== "function") throw new Error(`Nuvio has no ${name}`);
      }
      let told = false;
      setInterval(() => {
        if (!wants() && !now.id) return;
        try {
          look();
        } catch (error) {
          stop();
          if (!told) study.report("second", error);
          told = true;
        }
      }, 500);
    });
})();
