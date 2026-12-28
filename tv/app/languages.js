// The languages that can be learned, and how the words of those with spaces are found.
//
// Every word of a line gets the entries that can be meant, the most likely one first: a phrase that it begins ("echar de
// menos"), its verb with the part further on ("geht … aus"), the word itself, and the word that it is a form of. Forms are
// found with Yomitan's rules (assets/deinflect) and with the dictionary, where irregular ones point to their word. It goes
// the same way as src/dict/search.rs on a computer.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});

  // `tag` is for the browser: characters look different in Japan and in China.
  const LANGUAGES = {
    ja: { name: "Japanese", codes: /^(ja|jpn)(-|_|$)/i, tag: "ja" },
    zh: { name: "Chinese", codes: /^(zh|zho|chi|cmn|yue)(-|_|$)/i, tag: "zh-Hans" },
    en: { name: "English", codes: /^(en|eng)(-|_|$)/i, tag: "en", spaced: true },
    fr: { name: "French", codes: /^(fr|fra|fre)(-|_|$)/i, tag: "fr", spaced: true },
    de: { name: "German", codes: /^(de|deu|ger)(-|_|$)/i, tag: "de", spaced: true },
    es: { name: "Spanish", codes: /^(es|spa)(-|_|$)/i, tag: "es", spaced: true },
  };
  const NONE = { name: "None", codes: /^$/, tag: "" };
  study.languages = LANGUAGES;
  /** Whether a language is learned at all. Without one Nuvio is as it is: nothing is looked up, loaded or shown. */
  study.learns = () => Boolean(LANGUAGES[study.settings?.language]);
  study.learned = () => (study.learns() ? study.settings.language : "none");
  study.language = () => LANGUAGES[study.learned()] ?? NONE;
  /** Whether a dictionary is for words of the language that is learned. Those from before there were several are Japanese. */
  study.fits = (d) => study.learns() && ((d.of ?? "ja") === study.learned() || d.of === "");
  /** What a track says about its language: true, false, or null when it says nothing. */
  study.inLearned = (code) => (/^[a-z]{2,3}(-|_|$)/i.test(code ?? "") && !/^und/i.test(code) ? study.language().codes.test(code) : null);

  /** Whether a track is in a language, by their codes. */
  study.isIn = (track, code) => (code === study.learned() ? study.inLearned(track) === true : track === code || String(track ?? "").startsWith(`${code}-`));
  /** The language of the translation. What is learned is none, whatever the settings say. */
  study.translation = () => [study.settings.secondLanguage, study.settings.explainedIn, "en", "es"].find((code) => code && code !== study.learned());
  /**
   * What the second subtitle can be beside a main one in the language `main`, which is "off" when there is none. One of
   * the two is always in the language that is learned: the main one, or else this one.
   */
  study.secondLanguages = (main) => (main === "off" || study.inLearned(main) === false ? [study.learned()] : [study.translation()]);

  const KANA = /[ぁ-ゖァ-ヺ]/;
  const HANZI = /[㐀-䶿一-鿿豈-﫿]/;
  /** Whether a line has words of the language. Letters alone do not tell which one it is, so that needs the track. */
  study.canRead = (text, code) => {
    const learned = study.learned();
    if (learned === "ja") return study.isJapanese(text);
    if (study.inLearned(code) === false) return false;
    if (learned === "zh") return HANZI.test(text) && !KANA.test(text);
    return /\p{Script=Latin}/u.test(text) && !KANA.test(text) && !HANZI.test(text);
  };

  // ---- Words of a line ----

  const LETTER = /[\p{L}\p{N}\p{M}]/u;
  const JOINT = /['’\-‑]/;
  const SMALL = 64;
  const VERB = 1;
  const PHRASE = 6; // words
  const APART = 9;
  // After these a German verb has got its second part.
  const NEXT = new Set(["und", "oder", "aber", "denn", "sondern", "als", "wie", "dass", "weil", "wenn", "ob", "zu"]);
  const VERBAL = /person|participle|gerund|infinitive|preterite|imperative|subjunctive|tense|past|present|conditional/i;
  const NOMINAL = /plural|genitive|dative|accusative|nominative|comparative|superlative|feminine|masculine|diminutive/i;

  /** The words of a line: [{start, end, last}], where a part of the sentence ends after the last one. */
  function wordsOf(line) {
    const out = [];
    for (let at = 0; at < line.length; ) {
      if (!LETTER.test(line[at])) {
        // A line break, a quote or a dash between spaces does not have to end a sentence.
        if (!/\s/.test(line[at]) && !JOINT.test(line[at]) && out.length) out[out.length - 1].last = true;
        at++;
        continue;
      }
      const start = at;
      while (at < line.length && (LETTER.test(line[at]) || JOINT.test(line[at]))) at++;
      let end = at;
      while (end > start + 1 && /[-‑]/.test(line[end - 1])) end--;
      out.push({ start, end, last: false });
    }
    if (out.length) out[out.length - 1].last = true;
    return out;
  }

  /** l'eau as l' and eau, mother-in-law as its three words. */
  function partsOf(line, word) {
    const out = [];
    let start = word.start;
    for (let i = word.start; i < word.end; i++) {
      if (!JOINT.test(line[i])) continue;
      // In English the quote belongs to what comes after it: they and 've.
      if (study.learned() === "en" && /['’]/.test(line[i])) {
        if (i > start) out.push({ start, end: i, last: false });
        start = i;
        continue;
      }
      if (i > start) out.push({ start, end: /['’]/.test(line[i]) ? i + 1 : i, last: false });
      start = i + 1;
    }
    if (start < word.end) out.push({ start, end: word.end, last: word.last });
    return out;
  }

  const plain = (text) => text.replace(/[’]/g, "'").replace(/‑/g, "-");
  const large = (text) => text.charAt(0).toUpperCase() + text.slice(1);

  /** The spellings under which it may be in a dictionary, the text itself first. */
  function variants(text, language) {
    const own = plain(text);
    const lower = own.toLowerCase();
    const out = new Set([own, lower, large(lower)]);
    if (language === "de") for (const form of [...out]) out.add(form.replaceAll("ß", "ss")).add(form.replaceAll("ss", "ß"));
    out.delete("");
    return [...out];
  }

  /** "=1+ehen|5" for ging: the word, and what the form is. */
  function pointed(item, form, hows) {
    const [, same, rest, how] = /^=(\d+)\+([^|]*)\|?(\d*)$/.exec(item) ?? [];
    return same === undefined ? null : { word: form.slice(0, Number(same)) + rest, how: hows[Number(how || 0)] ?? "" };
  }

  /** Everything that `word` can be, from one dictionary, the most likely first. `whole` is false for a part of a word. */
  async function candidates(dictionary, d, line, words, at, word) {
    const { forms } = dictionary;
    const language = study.learned();
    const own = line.slice(word.start, word.end);
    const length = own.length;
    const begins = at === 0 || words[at - 1].last;
    const paths = [];
    const known = new Map(); // by text and weight: the fewest steps
    const add = (path) => {
      const key = `${path.weight} ${path.text}`;
      const steps = path.trace.length + path.said.length;
      if (known.has(key) && known.get(key) <= steps && !path.conditions) return;
      if (!known.has(key) || known.get(key) > steps) known.set(key, steps);
      if (d.known.has(path.text)) paths.push(path);
    };
    // What can come after it in a phrase, and the part of its verb.
    const rests = [];
    if (word.end === words[at].end) {
      for (let next = at + 1; next < words.length && next < at + APART && !words[next - 1].last; next++) {
        const more = line.slice(word.start, words[next].end).length;
        if (next < at + PHRASE) rests.push({ weight: more, text: plain(line.slice(word.end, words[next].end)).trim().replace(/\s+/g, " ") });
        const last = line.slice(words[next].start, words[next].end).toLowerCase();
        const after = words[next + 1];
        const ends = language !== "de" || words[next].last || (after && NEXT.has(line.slice(after.start, after.end).toLowerCase()));
        // In English the small word is often about something else, so the verb alone comes first.
        if (next > at + 1 && ends && forms.particles.has(last)) rests.push({ weight: language === "de" ? more : length, text: last, apart: true });
        if (forms.between.has(last) && next >= at + PHRASE) break;
      }
    }
    for (const [i, variant] of variants(own, language).entries()) {
      for (const form of forms.of(variant)) {
        const path = { text: form.text, conditions: form.conditions, trace: form.trace, said: [], weight: length, written: i === 0 && !form.trace.length };
        add(path);
        for (const rest of rests) add({ ...path, text: `${form.text} ${rest.text}`, weight: rest.weight, apart: rest.apart, written: false });
      }
    }
    const found = new Map();
    for (let round = 0, done = 0; round < 3 && done < paths.length; round++) {
      const now = paths.slice(done);
      done = paths.length;
      await Promise.all([...new Set(now.map((p) => d.keys.where(p.text)))].map((n) => d.keys.load(n)));
      for (const path of now) {
        const items = (d.keys.find(path.text) ?? "").split("\t").filter(Boolean);
        const pointers = items.filter((item) => item[0] === "=");
        // Some tables have every form point to all others: went to go, and to going, which points to go as well.
        if (path.said.length && pointers.some((p) => ((to) => to && to.word !== path.text && known.has(`${path.weight} ${to.word}`))(pointed(p, path.text, [])))) path.lesser = 1;
        let lemmas = items.filter((item) => item[0] !== "=").map((item) => study.Dictionary.parse(item, path.text));
        // Tables of pronouns have all persons in them, and "sie" is no form of "ich".
        const closed = lemmas.some((l) => l.classes & SMALL);
        // Two guesses in a row are one too many. Only "children's" needs it.
        if (!closed && (!path.trace.length || language === "en")) {
          for (const pointer of pointers) {
            const to = pointed(pointer, path.text, d.index.hows ?? []);
            // "pick" is also said for "pick 'em", but it is a word itself.
            if (!to || (lemmas.length && (to.how === "alternative" || path.said.length))) continue;
            const next = { ...path, text: to.word, conditions: 0, said: to.how ? [to.how, ...path.said] : [...path.said, "form"], written: false, kind: VERBAL.test(to.how) ? "verb" : NOMINAL.test(to.how) ? "other" : "" };
            add(next);
            if (path.weight === length && !path.apart) for (const rest of rests) add({ ...next, text: `${to.word} ${rest.text}`, weight: rest.weight, apart: rest.apart });
          }
        }
        if (d.index.rules) lemmas = lemmas.filter((l) => !path.conditions || path.conditions & forms.conditions(l.classes));
        // "walks" as a form of the verb is not about the noun.
        const same = lemmas.filter((l) => !path.kind || (path.kind === "verb") === Boolean(l.classes & VERB));
        for (const lemma of same.length ? same : lemmas) {
          // "habe" is hardly the noun Habe.
          const small = own[0] !== own[0].toUpperCase() && lemma.expression[0] !== lemma.expression[0].toLowerCase();
          const steps = path.trace.length + path.said.length + (path.lesser ?? 0) + (small ? 2 : 0);
          const before = found.get(lemma.entry);
          if (before && (before.weight > path.weight || (before.weight === path.weight && before.steps <= steps))) continue;
          // "a la" says no more than its two words.
          const weight = path.weight > length && lemma.classes & SMALL ? length - 1 : path.weight;
          found.set(lemma.entry, { ...lemma, from: d, steps, weight, trace: path.trace, said: path.said, plain: true, exact: path.written || (begins && !steps) });
        }
      }
    }
    const all = [...found.values()];
    // "est" is a word too, but être is so much more usual that it is meant. In a German sentence, a capital says that it is the noun.
    const noun = language === "de" && !begins;
    const written = all.filter((c) => !c.steps && !(noun && c.expression[0] !== c.expression[0].toLowerCase()));
    for (const c of all) {
      const rivals = written.filter((w) => w.weight === c.weight);
      c.ahead = c.steps === 1 && rivals.length > 0 && rivals.every((w) => !(w.classes & SMALL) && c.grade * 10 > w.grade * 24);
      c.rank = dictionary.often(c);
    }
    return all.sort((a, b) => b.weight - a.weight || b.ahead - a.ahead || b.exact - a.exact || a.steps - b.steps || (begins && (b.classes & SMALL) - (a.classes & SMALL)) || a.expression.split(" ").length - b.expression.split(" ").length || a.rank - b.rank || b.grade - a.grade);
  }

  /** The words of a line with what they can be: [{text, start, end, words, small}]. */
  study.splitWords = async (dictionary, line) => {
    const { using } = dictionary;
    const list = [using.main, ...using.words.filter((d) => d !== using.main)].filter(Boolean);
    const words = wordsOf(line);
    const search = async (at, word) => {
      for (const d of list) {
        const found = await candidates(dictionary, d, line, words, at, word);
        if (found.length) return found;
      }
      // A quote at the end is not always a letter that was left out.
      if (/.['’]$/.test(line.slice(word.start, word.end))) return search(at, { ...word, end: word.end - 1 });
      return [];
    };
    const token = (word, found) => {
      const [first] = found;
      const text = line.slice(word.start, word.end);
      found.forEach((c, i) => (c.cost = i * 0.5));
      const small = first ? first.weight <= text.length && Boolean(first.classes & SMALL) : !/\p{L}{2}/u.test(text);
      return { text, start: word.start, end: word.end, words: found.slice(0, 8), small };
    };
    const out = await Promise.all(
      words.map(async (word, at) => {
        const whole = await search(at, word);
        const parts = partsOf(line, word);
        // French writes short words together with the next one, and those are two words: l'eau, c'est.
        const joined = study.learned() === "fr" && /^(?:[cdjlmnst]|qu|jusqu|lorsqu|puisqu|quoiqu)['’]/i.test(line.slice(word.start, word.end)) && whole.every((c) => c.classes === SMALL && c.weight <= word.end - word.start);
        if (parts.length < 2 || (whole.length && !joined)) return [token(word, whole)];
        const apart = await Promise.all(parts.map(async (part) => token(part, await search(at, part))));
        return apart.some((t) => t.words.length) ? apart : [token(word, whole)];
      }),
    );
    return out.flat();
  };
})();
