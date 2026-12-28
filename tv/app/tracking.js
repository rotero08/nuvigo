// Logs what was watched in NihongoTracker and in the user's list on AniList, with the rules of src/tracking/ in the
// version for computers. A change in one of them belongs into both.
//
// When the outro of an episode starts, it counts as watched, and a log for each service goes into a queue. It stays
// there until the service has it. `study.watching()` says what plays: here with Nuvio's own player, and stage.js has
// one for Android.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const STORE = "nuvigo.tracking";
  const STEP = 2; // seconds between two looks at the video
  const SETTLED = 20; // Nuvio jumps to where a video was left, so its first seconds say nothing about where somebody begins
  const SHORTEST = 121; // shorter ones are what a service shows while it still fetches the file, also for Nuvio
  const DAY = 86400;
  const NT = "NihongoTracker";
  const AL = "AniList";
  const SERVICES = [NT, AL];
  study.places = { nihongotracker: "https://nihongotracker.app/api", anilist: "https://graphql.anilist.co", arm: "https://arm.haglund.dev/api/v2", anizip: "https://api.ani.zip", jiten: "https://api.jiten.moe/api" };

  const seconds = () => Date.now() / 1000;
  const own = (key) => study.settings[key];
  /** The key or token, if this service is in use. NihongoTracker is only for Japanese. */
  const keyOf = (service) => (service === NT ? own("trackLog") && study.learned() === "ja" && own("trackKey") : own("trackToken")) || "";
  const connected = () => SERVICES.filter(keyOf);

  let kept = { viewings: {}, queue: [] };
  try {
    kept = { ...kept, ...JSON.parse(localStorage.getItem(STORE)) };
  } catch (_) {}
  const old = seconds() - 90 * DAY;
  for (const [id, viewing] of Object.entries(kept.viewings)) if (!(viewing.at > old)) delete kept.viewings[id];
  kept.queue = kept.queue.filter((job) => job.at > old);
  const save = () => localStorage.setItem(STORE, JSON.stringify(kept));

  // ---- What plays ----

  /** What Nuvio's player shows: its names, where it is, and where the outro starts as a part of the length. */
  study.watching ??= () => {
    if (!study.inPlayer()) return null;
    const player = study.player();
    const about = player.buildScrobbleContext?.();
    if (!about || about.isLive || !(about.durationMs > 0)) return null;
    const { seasonNumber: season = null, episodeNumber: episode = null } = about;
    const sound = player.getAudioEntries?.().find((entry) => entry.selected)?.track;
    return {
      id: about.videoId || `${about.contentId}:${season ?? 0}:${episode ?? 0}`,
      show: about.contentId,
      more: [about.imdbId, about.tmdbId && `tmdb:${about.tmdbId}`].filter(Boolean),
      title: about.title,
      film: about.contentType === "movie" || episode == null,
      season,
      episode,
      position: about.positionMs / 1000,
      length: about.durationMs / 1000,
      end: about.contentEndPercent == null ? null : about.contentEndPercent / 100,
      speed: player.getPlaybackSpeed?.() || 1,
      sound: sound?.language || sound?.lang || "",
    };
  };

  const fresh = () => ({ watched: 0, seen: 0, logged: 0, [NT]: false, [AL]: false, at: seconds() });
  let on = null; // the video on the screen
  let last = null; // where it was
  let saved = 0;
  let known = "";
  let told = new Set();

  const mark = (video) => (own("trackAt") === "outro" && video.end >= 0.5 && video.end < 1 ? video.end : own("trackPercent") / 100);
  const minutes = (time) => Math.max(1, Math.round(time / 60));
  const nameOf = (video) => (video.film || video.episode == null ? video.title : `${video.title}, episode ${video.episode}`);

  function look() {
    const keys = SERVICES.map(keyOf).join("\n");
    if (keys !== known) {
      // With another key it may work now.
      known = keys;
      told.clear();
      for (const job of kept.queue) job.next = 0;
    }
    if (!connected().length) return void (on = last = null);
    void send();
    const video = study.watching();
    if (!video) {
      if (on) save();
      return void (on = last = null);
    }
    if (on?.video.id !== video.id) {
      if (on) save();
      on = { since: 0, moved: 0, settled: false, opened: 0 }; // for how long, how far it has come, and where it was opened
      last = null;
    }
    on.video = video;
    const viewing = (kept.viewings[video.id] ??= fresh());
    const now = performance.now() / 1000;
    const before = last;
    last = { position: video.position, speed: video.speed, at: now };
    if (before) {
      const moved = video.position - before.position;
      const time = now - before.at;
      // More than that is a jump. A pause does not move.
      const fastest = Math.max(video.speed, before.speed);
      if (moved > 0 && moved <= time * fastest + 1.5) {
        const watched = Math.min(moved / fastest, time);
        on.since += watched;
        on.moved += moved;
        viewing.watched += watched;
        viewing.seen += moved;
      }
    }
    viewing.at = seconds();
    if (!on.settled) {
      on.opened = Math.max(0, video.position - on.moved);
      if (on.moved < Math.min(SETTLED, video.length / 10)) return;
      on.settled = true;
      // It is watched once more.
      if ((viewing[NT] || viewing[AL]) && video.position < video.length / 2) Object.assign(viewing, fresh(), { watched: on.since, seen: on.moved });
    }
    if (now - saved > 30) {
      saved = now;
      save();
    }
    const place = mark(video) * video.length;
    // Who only jumps to the end has not watched it.
    if (video.length < SHORTEST || video.position < place || on.opened + viewing.seen < place / 2) return;
    let changed = false;
    // Many files do not say which language it is.
    const japanese = !video.sound || /^(und|jp|jpn|ja)\b/i.test(video.sound);
    if (!viewing[NT] && keyOf(NT) && (japanese || !own("trackSound"))) {
      const time = own("trackTime") === "episode" ? video.length - viewing.logged : viewing.watched - viewing.logged;
      // Who has logged nearly all of it by hand gets no log of a minute.
      if (time >= 30 || !viewing.logged) queue(NT, minutes(time), true, false);
      count(NT);
      changed = true;
    }
    if (!viewing[AL] && keyOf(AL)) {
      queue(AL, minutes(video.length), true, false);
      count(AL);
      changed = true;
    }
    if (!changed) return;
    save();
    void send();
  }

  function count(service) {
    const viewing = kept.viewings[on.video.id];
    viewing[service] = true;
    if (service === NT) viewing.logged = viewing.watched;
  }

  function queue(service, time, whole, asked) {
    const id = `nuvigo:${[...crypto.getRandomValues(new Uint8Array(12))].map((b) => b.toString(16).padStart(2, "0")).join("")}`;
    const { show, more, title, film, season, episode } = on.video;
    kept.queue.push({ id, service, video: { id: on.video.id, show, more, title, film, season, episode }, minutes: time, whole, at: Math.floor(seconds()), tries: 0, next: 0, asked });
  }

  // ---- By hand ----

  /** What of the video can be logged now. */
  study.loggable = () => {
    if (!on) return null;
    const { video } = on;
    const viewing = kept.viewings[video.id] ?? fresh();
    return {
      name: nameOf(video),
      film: video.film,
      watched: Math.round(Math.max(0, viewing.watched - viewing.logged) / 60),
      length: minutes(Math.max(0, video.length - viewing.logged)),
      counted: connected().every((service) => viewing[service]),
    };
  };
  study.logNow = (whole) => {
    if (!on) return;
    const { video } = on;
    const viewing = (kept.viewings[video.id] ??= fresh());
    if (whole) {
      for (const service of connected()) {
        if (viewing[service]) continue;
        queue(service, minutes(video.length - viewing.logged), true, true);
        count(service);
      }
    } else {
      const open = viewing.watched - viewing.logged;
      if (open < 30) return study.tell("There is less than a minute to log");
      queue(NT, minutes(open), false, true);
      viewing.logged = viewing.watched;
    }
    save();
    void send();
  };

  // ---- The queue ----

  /** Why something was not done: "later" it can work, "key" needs another key, and "never". */
  class Fail extends Error {
    constructor(kind, text = "") {
      super(text);
      this.kind = kind;
    }
  }

  let sending = false;
  async function send() {
    if (sending) return;
    sending = true;
    try {
      for (;;) {
        const job = kept.queue.find((other) => other.next <= seconds() && keyOf(other.service));
        if (!job) break;
        await sendOne(job);
        save();
        study.redraw?.();
      }
    } finally {
      sending = false;
    }
  }

  async function sendOne(job) {
    const gone = () => (kept.queue = kept.queue.filter((other) => other !== job));
    try {
      const said = await deliver(job);
      gone();
      if (said || job.asked) study.tell(said || `${job.service} had this already`);
    } catch (error) {
      const kind = error instanceof Fail ? error.kind : "later";
      if (kind === "never") {
        gone();
        return study.tell(`${job.service} did not take the log of ${nameOf(job.video)}: ${error.message}`);
      }
      job.tries += 1;
      job.next = seconds() + (kind === "key" ? DAY : [60, 300, 900, 3600][Math.min(job.tries, 4) - 1]);
      if (told.has(job.service)) return;
      told.add(job.service);
      study.tell(kind === "key" ? `${job.service} does not accept the key any more. The logs wait for a new one` : `${job.service} cannot be reached. The log is kept and sent later`);
    }
  }

  const matches = new Map();
  /** Answers with what the user is told, or nothing if there was nothing to do. */
  async function deliver(job) {
    const { video } = job;
    let found = matches.get(video.id);
    if (!found && !job.body) matches.set(video.id, (found = await find(video)));
    if (job.service === NT) {
      job.body ??= await logOf(job, found);
      save(); // when no answer comes, the same log has to go out again
      const answer = await ask(NT, `${study.places.nihongotracker}/logs`, { method: "POST", headers: { "X-API-Key": keyOf(NT), "Idempotency-Key": job.id, "Content-Type": "application/json" }, body: JSON.stringify(job.body) });
      if (answer.status === 401 || answer.status === 403) throw new Fail("key");
      if (!answer.ok) throw new Fail("never", answer.value?.message ?? `it answers with ${answer.status}`);
      return `${NT}: ${job.minutes} min of ${nameOf(video)}`;
    }
    if (found.kind === "other") {
      if (job.asked) throw new Fail("never", "only anime is there");
      return "";
    }
    if (!found.sure) throw new Fail("never", "its entry there was not found, so nothing was changed");
    const { title, changed } = await enter(found, job);
    return changed ? `${AL}: ${title}${video.film ? "" : `, episode ${found.episode}`}` : "";
  }

  // ---- The services ----

  async function ask(name, url, options = {}) {
    const stop = new AbortController();
    const timer = setTimeout(() => stop.abort(), 30000);
    try {
      const answer = await fetch(url, { ...options, signal: stop.signal });
      const { status, ok } = answer;
      if ([408, 425, 429].includes(status) || status >= 500) throw new Fail("later", `${name} answers with ${status}`);
      const text = await answer.text();
      let value = null;
      try {
        value = JSON.parse(text);
      } catch (_) {
        if (ok) throw new Fail("later", `${name} gives no useful answer`);
      }
      return { status, ok, value };
    } catch (error) {
      throw error instanceof Fail ? error : new Fail("later", `${name} cannot be reached`);
    } finally {
      clearTimeout(timer);
    }
  }
  /** What is at an address, or null. */
  const lookUp = async (name, url) => {
    const { ok, value } = await ask(name, url);
    return ok ? value : null;
  };

  async function anilist(query, variables, token = "") {
    const headers = { "Content-Type": "application/json", Accept: "application/json", ...(token && { Authorization: `Bearer ${token}` }) };
    const { status, ok, value } = await ask(AL, study.places.anilist, { method: "POST", headers, body: JSON.stringify({ query, variables }) });
    const said = value?.errors?.[0]?.message ?? "";
    if (ok && !said) return value.data;
    if (status === 404) return null;
    if (status === 401 || (token && /token/i.test(said))) throw new Fail("key");
    throw new Fail(status === 403 ? "later" : "never", said || `it answers with ${status}`);
  }

  const entries = new Map();
  async function anime(id) {
    if (!entries.has(id)) {
      const data = await anilist("query($id:Int){Media(id:$id,type:ANIME){id episodes duration format status title{native romaji english} coverImage{large} relations{edges{relationType node{id type format status}}}}}", { id });
      if (!data?.Media) return null;
      entries.set(id, data.Media);
    }
    return entries.get(id);
  }

  /** Whose key it is. */
  study.accountOf = async (service, key) => {
    if (service === "Jiten") return study.accountAtJiten(key);
    if (service === AL) return (await anilist("query{Viewer{name}}", {}, key))?.Viewer?.name ?? "?";
    const { status, ok, value } = await ask(NT, `${study.places.nihongotracker}/users/me`, { headers: { "X-API-Key": key } });
    if (status === 401 || status === 403) throw new Fail("key");
    if (!ok) throw new Fail("later", `${NT} answers with ${status}`);
    return value?.username ?? "?";
  };

  // ---- Which anime it is ----

  const KINDS = { anilist: "anilist", kitsu: "kitsu", mal: "myanimelist", myanimelist: "myanimelist", anidb: "anidb", tmdb: "themoviedb", tvdb: "thetvdb" };
  const RANK = ["anilist", "kitsu", "myanimelist", "anidb", "imdb", "themoviedb", "thetvdb"];
  /** The ids in Nuvio's names, like tt0388629:1:5, kitsu:46474:3 or tmdb:209867. */
  function ids(video) {
    const all = new Map();
    for (const name of [video.id, video.show, ...(video.more ?? [])]) {
      const parts = String(name ?? "").split(":");
      const kind = KINDS[parts[0]] ?? "imdb";
      const id = kind === "imdb" ? (/^tt\d+$/.test(parts[0]) ? parts[0] : "") : (parts.slice(1).find((part) => /^\d+$/.test(part)) ?? "");
      if (id && !all.has(kind)) all.set(kind, id);
    }
    return RANK.filter((kind) => all.has(kind)).map((kind) => [kind, all.get(kind)]);
  }

  const it = (id, episode, sure = true) => ({ kind: "anime", id, episode, sure });
  const LOST = { kind: "lost", sure: false };
  const OTHER = { kind: "other", sure: false };

  async function find(video) {
    const season = video.season ?? 1;
    const episode = video.episode ?? 1;
    const all = ids(video);
    // Sites for anime have an entry for each season, as AniList has.
    const [site, number] = all.find(([kind]) => RANK.indexOf(kind) < 4) ?? [];
    if (site) {
      const parts = video.id.split(":");
      const there = parts.length === 3 && /^\d+$/.test(parts[2]) ? Number(parts[2]) : episode;
      const id = site === "anilist" ? Number(number) : (await lookUp("arm", `${study.places.arm}/ids?source=${site}&id=${number}&include=anilist`))?.anilist;
      return id ? it(id, there) : LOST;
    }
    let found = [];
    for (const [kind, id] of all) {
      const list = (await lookUp("arm", `${study.places.arm}/${kind}?id=${id}&include=anilist,media,thetvdb-season,themoviedb-season`)) ?? [];
      const by = kind === "themoviedb" ? "themoviedb-season" : "thetvdb-season";
      found = list.filter((e) => e.anilist).map((e) => ({ id: e.anilist, film: e.media === "MOVIE", season: e[by] ?? null }));
      // TMDB counts films and series apart, so the same number can be both.
      if (kind === "themoviedb") found = found.filter((e) => e.film === video.film);
      if (found.length) break;
      if (list.length && kind !== "themoviedb") return LOST;
    }
    if (!found.length) return OTHER;
    if (video.film) return it((found.find((e) => e.film) ?? found[0]).id, 1);
    // What starts in this season, then what goes through all seasons, then the other seasons.
    const ranked = [...found.filter((e) => e.season === season), ...found.filter((e) => e.season === null && !e.film), ...(season ? found.filter((e) => e.season && e.season !== season && !e.film) : [])];
    for (const entry of ranked.slice(0, 8)) {
      const table = (await lookUp("ani.zip", `${study.places.anizip}/mappings?anilist_id=${entry.id}`)) ?? {};
      const row = Object.entries(table.episodes ?? {}).find(([, e]) => e.seasonNumber === season && e.episodeNumber === episode)?.[0];
      if (/^\d+$/.test(row ?? "")) return it(entry.id, Number(row));
    }
    if (!ranked.length || season <= 0) return LOST;
    // The 15th of 12 is the third of the sequel. That only holds from the first episode of a season on.
    let [id, rest] = [ranked[0].id, episode];
    for (let i = 0; i < 12; i++) {
      const entry = await anime(id);
      const order = { TV: 1, ONA: 1, TV_SHORT: 2, OVA: 3 };
      const next = (entry?.relations?.edges ?? [])
        .filter((e) => e.relationType === "SEQUEL" && e.node.type === "ANIME" && e.node.status !== "NOT_YET_RELEASED")
        .sort((a, b) => (order[a.node.format] ?? 4) - (order[b.node.format] ?? 4))[0];
      if (!entry?.episodes || rest <= entry.episodes || !next) break;
      rest -= entry.episodes;
      id = next.node.id;
    }
    return it(id, rest, ranked[0].season === season);
  }

  // ---- NihongoTracker ----

  const plain = (title) => String(title ?? "").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  /** What stands for a film or a series in the catalogue there. Only an exact title counts. */
  async function inCatalogue(video) {
    const [kind, letter, search] = video.film ? ["movie", "m", "movie"] : ["tv%20show", "s", "tv_show"];
    const base = `${study.places.nihongotracker}/media`;
    const tmdb = ids(video).find(([name]) => name === "themoviedb")?.[1];
    if (tmdb) return lookUp(NT, `${base}/${kind}/${letter}${tmdb}`);
    if (!video.title?.trim()) return null;
    const found = await lookUp(NT, `${base}/search?search=${encodeURIComponent(video.title.trim())}&type=${search}&page=1&perPage=8`);
    const list = Array.isArray(found) ? found : (found?.results ?? []);
    // Entries that somebody made by hand have a title as their id.
    return list.find((m) => new RegExp(`^${letter}\\d+$`).test(m.contentId) && ["contentTitleNative", "contentTitleEnglish", "contentTitleRomaji"].some((t) => m.title?.[t] && plain(m.title[t]) === plain(video.title))) ?? null;
  }

  async function logOf(job, found) {
    const { video } = job;
    const body = {
      type: found.kind !== "other" ? "anime" : video.film ? "movie" : "tv show", description: video.title?.trim() || "Unknown title",
      time: job.minutes, date: new Date(job.at * 1000).toISOString(), episodes: job.whole ? 1 : 0, chars: 0, pages: 0, private: own("trackPrivate"), unknownDate: false,
    };
    let media = null;
    if (found.kind === "anime") {
      const m = await anime(found.id);
      if (m) media = { contentId: String(found.id), contentTitleNative: m.title.native, contentTitleRomaji: m.title.romaji, contentTitleEnglish: m.title.english, contentImage: m.coverImage?.large, coverImage: m.coverImage?.large, type: "anime", episodes: m.episodes, episodeDuration: m.duration };
    } else if (found.kind === "other") {
      const m = await inCatalogue(video);
      if (m) media = { contentId: m.contentId, ...m.title, contentImage: m.contentImage, coverImage: m.coverImage, type: body.type, episodes: m.episodes, episodeDuration: m.episodeDuration, runtime: m.runtime };
    }
    if (!media) return body;
    media = Object.fromEntries(Object.entries(media).filter(([, value]) => value != null && value !== ""));
    media.contentTitleNative = media.contentTitleNative ?? media.contentTitleRomaji ?? media.contentTitleEnglish ?? body.description;
    return { ...body, description: media.contentTitleNative, mediaId: media.contentId, mediaData: media };
  }

  // ---- AniList ----

  /** What changes in the list with an episode, or null. It never takes something back. */
  study.listChange = (entry, episode, total, today) => {
    const progress = entry?.progress ?? 0;
    if (entry?.status === "COMPLETED" || progress >= episode) return null;
    const end = Boolean(total) && episode >= total;
    const again = entry?.status === "REPEATING";
    return {
      progress: total ? Math.min(episode, total) : episode,
      status: end ? "COMPLETED" : again ? "REPEATING" : "CURRENT",
      ...(end && again && { repeat: (entry.repeat ?? 0) + 1 }),
      ...(!again && !progress && { startedAt: today }),
      ...(end && !again && { completedAt: today }),
    };
  };

  async function enter(found, job) {
    const token = keyOf(AL);
    const media = (await anilist("query($id:Int){Media(id:$id,type:ANIME){episodes status title{romaji english native} mediaListEntry{status progress repeat}}}", { id: found.id }, token))?.Media;
    if (!media) throw new Fail("never", "it does not have this entry any more");
    const title = media.title.english || media.title.romaji || media.title.native || "";
    const day = new Date(job.at * 1000);
    // The number of episodes is no end while more of them come.
    const change = study.listChange(media.mediaListEntry, found.episode, media.status === "FINISHED" ? media.episodes : null, { year: day.getFullYear(), month: day.getMonth() + 1, day: day.getDate() });
    if (!change) return { title, changed: false };
    await anilist("mutation($mediaId:Int,$status:MediaListStatus,$progress:Int,$repeat:Int,$startedAt:FuzzyDateInput,$completedAt:FuzzyDateInput){SaveMediaListEntry(mediaId:$mediaId,status:$status,progress:$progress,repeat:$repeat,startedAt:$startedAt,completedAt:$completedAt){status progress}}", { mediaId: found.id, ...change }, token);
    return { title, changed: true };
  }

  // ---- The settings ----

  const accounts = new Map(); // by the key: whose it is, or why it does not work
  const problem = (error, service) => (error.kind === "key" ? `${service} does not accept this key` : error.message);
  function account(service) {
    const key = own(service === NT ? "trackKey" : "trackToken");
    if (!key) return "Not connected";
    if (!accounts.has(key)) {
      accounts.set(key, "One moment…");
      study.accountOf(service, key).then((name) => `Connected as ${name}`, (error) => problem(error, service)).then((text) => (accounts.set(key, text), study.redraw?.()));
    }
    return accounts.get(key);
  }
  const { onOff } = study;
  const ANILIST = "Anime episodes that you finish are added to your list. Nothing is ever taken back there";
  const connect = (service, about) => ({ id: `connect:${service}`, title: `Connect ${service}`, about, act: () => void study.showAccounts(service) });
  const away = (service, key) => ({ id: `off:${service}`, title: `Disconnect ${service}`, about: `The key is taken off the ${study.here}`, act: () => study.set(key, "") });

  study.trackingRow = () =>
    study.learns()
      ? { id: "tracking", title: "Tracking", about: `${NT}, and when a video counts as watched`, value: keyOf(NT) ? "On" : "Off", to: "tracking" }
      : { id: "tracking", title: "Tracking", about: `When an episode counts as watched, for ${AL}`, value: keyOf(AL) ? "On" : "Off", to: "tracking" };
  /** On a page of the study tools, and in Nuvio's own "Tracking" below its services. */
  study.trackingRows = () => {
    const rows = study.learns() ? [{ group: NT }] : [];
    if (!study.learns()) ;
    else if (study.learned() !== "ja") rows.push({ info: `${NT} is only for Japanese`, about: `You learn ${study.language().name} now` });
    else if (!own("trackKey")) rows.push(connect(NT, study.phone ? "Logs what you have watched" : "Logs what you have watched. You send your key from a phone or a computer"));
    else {
      rows.push({ info: account(NT), about: `If ${NT} imports your list from AniList, connect only one of the two here, or each episode counts twice there` }, { key: "trackLog", title: `Log in ${NT}`, values: onOff });
      rows.push({ key: "trackTime", title: "Time in a log", about: "Pauses do not count as watched", values: [["watched", "Watched"], ["episode", "Whole episode"]] });
      rows.push({ key: "trackSound", title: "Only with Japanese sound", values: onOff }, { key: "trackPrivate", title: "Private logs", about: "Others cannot see them", values: onOff }, away(NT, "trackKey"));
    }
    rows.push(
      { group: study.learns() ? `When it counts, for ${NT} and AniList` : `When it counts, for ${AL}` },
      { key: "trackAt", title: "A video counts as watched", about: "Nuvio knows the outro of many episodes", values: [["outro", "At its outro"], ["percent", "At a percentage"]] },
      { key: "trackPercent", title: own("trackAt") === "outro" ? "If the outro is not known" : "At this percentage", values: [50, 60, 70, 75, 80, 85, 90, 95].map((n) => [n, `${n} %`]) },
      { key: "trackButton", title: "Button in the player", about: "Logs what you have watched so far, or the whole episode", values: onOff },
    );
    if (kept.queue.length) rows.push({ group: "Waiting" }, { id: "again", title: "Send again", about: "Logs that did not reach a service yet", value: String(kept.queue.length), act: () => sendAgain() });
    return rows;
  };
  /** AniList is one of Nuvio's services. Android has a page for it while it is connected. */
  study.anilistRows = () => [{ info: account(AL), about: ANILIST }, away(AL, "trackToken")];
  study.anilistAbout = ANILIST;
  /** For the row of AniList among the services: whether it is connected, and what it says. */
  study.anilistState = () => ({ on: Boolean(own("trackToken")), text: own("trackToken") ? account(AL) : "Add the anime episodes that you finish to your list" });
  /** What is connected, and whose accounts that are when that is known already. */
  study.connections = () => {
    const state = (key) => ({ on: Boolean(key), text: accounts.get(key)?.startsWith("Connected") ? accounts.get(key) : "" });
    return { anilist: state(own("trackToken")), nihongotracker: state(study.learned() === "ja" && own("trackKey")) };
  };
  const sendAgain = () => {
    told.clear();
    accounts.clear();
    for (const job of kept.queue) job.next = 0;
    void send();
  };

  /** The page behind the button in the player. */
  study.logRows = () => {
    const now = study.loggable();
    const more = { id: "tracking", title: "Settings", value: "", to: "tracking" };
    if (!connected().length) return [{ info: "No account is connected yet" }, more];
    if (!now) return [{ info: "Nuvio does not say yet what this video is" }, more];
    const log = (whole) => () => (study.panel.close(), study.logNow(whole));
    return [
      { info: now.name },
      ...(keyOf(NT) ? [{ id: "watched", title: "What you have watched", value: now.watched ? `${now.watched} min` : "Nothing new yet", act: log(false) }] : []),
      now.counted ? { info: "The whole of it is logged already" } : { id: "whole", title: now.film ? "The whole film" : "The whole episode", value: keyOf(NT) ? `${now.length} min` : "", act: log(true) },
      more,
    ];
  };

  /** Keys are too long for a remote, so they come from a phone or a computer. */
  study.showAccounts = (service) =>
    study.showCode({
      title: `Connect ${service}`,
      steps: [
        "Scan this code with your phone, or open <b class=\"nuvigo-address\">…</b> in a browser on a computer. It has to be in the same network as the TV.",
        service === AL ? "Allow Nuvigo on AniList. The TV is connected by itself then." : "The page there shows where to get your key, and sends it to the TV.",
      ],
      html: study.accountsPage,
      service,
      async answer(body, say) {
        if (body.do === "hello") return say("Connected. Go on there."), { ok: true, service: service.toLowerCase() };
        const key = String(body.key ?? "").trim();
        if (body.do !== "key" || !/^[\x21-\x7e]{8,4000}$/.test(key)) return { error: "This is not a key" };
        let name;
        try {
          name = await study.accountOf(service, key);
        } catch (error) {
          return { error: problem(error, service) };
        }
        accounts.set(key, `Connected as ${name}`);
        study.set({ [NT]: "trackKey", [AL]: "trackToken", Jiten: "jitenKey" }[service], key);
        study.redraw?.();
        say(`${service} is connected${name === "?" ? "" : ` as ${name}`}.`);
        study.closeCode(2000);
        return { ok: true, name };
      },
    });

  /** A short message over whatever is on the screen. Two at once stand below each other. */
  study.tell = (text) => {
    const box = document.querySelector(".nuvigo-notes") ?? study.make("div", "nuvigo-notes", document.body);
    const node = study.make("div", "", box);
    node.textContent = text;
    setTimeout(() => (node.remove(), box.childElementCount || box.remove()), 5000);
  };

  study.startTracking = () => {
    setInterval(() => {
      try {
        look();
      } catch (error) {
        study.report("tracking", error);
      }
    }, STEP * 1000);
  };
})();
