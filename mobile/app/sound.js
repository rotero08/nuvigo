// Recordings of words on phones: for the speaker in the popup (popup.js) and for cards (android/app/anki.js). They come
// from the sources that the version for computers asks, too, in the same order (assets/default-config.toml).
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const PATIENCE = 6000; // milliseconds for one answer
  const ALTOGETHER = 12000; // after that it asks nobody else
  const KEPT = 40; // words
  const NOTHING = 52288; // bytes. JapanesePod101 has a recording that says that there is none
  const kept = new Map();

  /** A page of an iPhone's app cannot read other servers, so the app does it. On Android it does so by itself. */
  async function bring(address) {
    const stop = new AbortController();
    setTimeout(() => stop.abort(), PATIENCE);
    const answer = await fetch(globalThis.NuvigoKind.ios ? `/away?${encodeURIComponent(address)}` : address, { signal: stop.signal });
    if (!answer.ok) throw new Error(`${answer.status}`);
    return answer;
  }

  /** Words that volunteers have read, most of them for Lingua Libre. The same search as in src/audio.rs. */
  const CODES = { ja: "jpn", zh: "cmn", en: "eng", fr: "fra", de: "deu", es: "spa" };
  async function commons(word, reading) {
    const language = study.learned();
    // Japanese names have the reading after the word. For the others the whole end of the name is known.
    const name = language === "ja" ? `"${word.replace(/["\\]/g, " ")}"` : `/-${word.replace(/[^\p{L}\p{N} '-]/gu, ".")}\\.wav/`;
    const about = {
      action: "query", format: "json", formatversion: "2", generator: "search", gsrnamespace: "6", gsrlimit: "50",
      gsrsearch: `intitle:${name} incategory:"Lingua Libre pronunciation-${CODES[language]}"`,
      prop: "videoinfo", viprop: "url|derivatives|user", vilimit: "1",
    };
    const { query } = await (await bring(`https://commons.wikimedia.org/w/api.php?${new URLSearchParams(about)}`)).json();
    // It also finds longer words. The names of the files tell which ones are ours: "LL-Q5287 (jpn)-SPEAKER-日本 (にほん).wav".
    const ends = [`-${word}`, `-${word} (${reading})`, `-${word}（${reading}）`];
    const found = (query?.pages ?? []).map(({ title, index, videoinfo: [file] }) => {
      const name = title.replace(/\.[^.]*$/, "").split(`(${CODES[language]})-`)[1] ?? "";
      const end = ends.find((end) => name.endsWith(end));
      const speaker = end && name.slice(0, -end.length);
      // Nearly everybody brings the own voice, which tells where the name ends: "Ann-summer-house" by Ann is another word.
      const other = !speaker || (speaker !== file.user && name.startsWith(`${file.user}-`));
      return { file, index, other, unclear: Number(speaker !== file.user && speaker?.includes("-")) };
    });
    return found
      .filter(({ other }) => !other)
      .sort((a, b) => a.unclear - b.unclear || a.index - b.index)
      .map(({ file }) => file.derivatives?.find(({ type }) => type === "audio/mpeg")?.src ?? file.url.split("?")[0]);
  }

  /** Each gives the addresses where it can have the word. */
  const SOURCES = [
    { language: "ja", places: async (word, reading) => [`https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?${new URLSearchParams({ kanji: word, kana: reading })}`] },
    { language: "ja", places: async (word, reading) => [`https://raw.githubusercontent.com/tofugu/japanese-vocabulary-pronunciation-audio/master/lib/mp3/${encodeURIComponent(`${word}【${reading}】`)}.mp3`] },
    { places: commons },
  ];

  function text(bytes) {
    let out = "";
    for (let at = 0; at < bytes.length; at += 8192) out += String.fromCharCode(...bytes.subarray(at, at + 8192));
    return btoa(out);
  }

  async function look(word, reading) {
    const end = Date.now() + ALTOGETHER;
    for (const { language, places } of SOURCES) {
      if (language && language !== study.learned()) continue;
      // A server that is busy or away gives nothing, and then the next recording or the next source may.
      for (const address of (await places(word, reading).catch(() => [])).slice(0, 3)) {
        if (Date.now() > end) return null;
        const bytes = new Uint8Array(await bring(address).then((answer) => answer.arrayBuffer()).catch(() => []));
        if (bytes.length > 100 && bytes.length !== NOTHING) return { address, data: text(bytes) };
      }
    }
    return null;
  }

  /** The recording of a word: { address, data }, or null when nobody has one. */
  study.recording = (view) => {
    const reading = view.reading || view.names?.[0].reading || view.word;
    const key = [study.learned(), view.word, reading].join("\t");
    if (!kept.has(key)) {
      kept.set(key, look(view.word, reading));
      // Without a connection there is nothing, either, so it is asked for again.
      void kept.get(key).then((found) => found || kept.delete(key));
      if (kept.size > KEPT) kept.delete(kept.keys().next().value);
    }
    return kept.get(key);
  };
})();
