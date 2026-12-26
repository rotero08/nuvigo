// Finds the words of a subtitle line in the dictionaries on the TV.
//
// They are made by convert.js: sorted lines in small packed blocks. A line of subtitles is split into words as soon
// as it is on the screen, so the popup is ready before a key is pressed. One dictionary says which words there are,
// at best JMdict, as it knows what kind of word each one is. All that are switched on explain them.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});

  const KANJI = /[㐀-䶿一-鿿豈-﫿々〆〇𠀀-𲎯]/u;
  const KATAKANA = /[ァ-ヺー]/;
  const JAPANESE = /[ぁ-ゖァ-ヺ㐀-䶿一-鿿々〆〇]/;
  // Between words. A line break counts, but not the long vowel of ラーメン.
  const GAP = /[\s、。，．,.!?！？…‥「」『』（）()［］\[\]【】〈〉《》<>＜＞・:：;；"“”'‘’~〜～♪♫♬♡♥★☆→←—–―\-＝=／/|｜]/;
  const ALONE = /^[㐀-鿿々ァ-ヺー]{2,14}$/;
  const LONGEST = 14;
  // What can follow a word without making another one of it: 存分に, 気になる, 意外と.
  const JOINS = /^[にとがをのもでは]/;
  const SMALL = 64;

  const hiragana = (text) => text.replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));
  // すっっごーーい, なーーに: what is stretched for effect is looked up without it.
  const calm = (text) => text.replace(/([ぁ-ゖァ-ヺ])[っッー〜～]+(?=.)/g, "$1");
  const less = (text) => text.replace(/([っッー〜～])\1+/g, "$1");

  // ---- Dictionary forms, with Yomitan's rules (assets/deinflect) ----

  class Forms {
    constructor(raw) {
      const flags = new Map();
      let next = 0;
      while (flags.size < raw.conditions.length) {
        for (const c of raw.conditions) {
          if (flags.has(c.id)) continue;
          if (!c.sub.length) flags.set(c.id, 1 << next++);
          else if (c.sub.every((s) => flags.has(s))) flags.set(c.id, c.sub.reduce((all, s) => all | flags.get(s), 0));
        }
      }
      const all = (names) => names.reduce((sum, name) => sum | flags.get(name), 0);
      // The classes as convert.js writes them.
      this.classes = (flags.has("v5") ? ["v1", "v5", "vk", "vs", "vz", "adj-i"] : ["v", "n", "adj", "adv"]).map((name) => flags.get(name) || 0);
      // Words that a verb can have further on (geht … aus), and those that cannot be between the two.
      this.particles = new Set(raw.particles);
      this.between = new Set(raw.between);
      this.names = raw.transforms.map((t) => t.name);
      this.known = new Map();
      this.byEnding = new Map();
      this.beginnings = [];
      raw.transforms.forEach((transform, t) => {
        for (const [kind, from, to, before, after, otherFrom = "", otherTo = ""] of transform.rules) {
          const rule = { t, kind, from, to, before: all(before), after: all(after), otherFrom, otherTo };
          if (kind === "p") {
            this.beginnings.push(rule);
            continue;
          }
          const ending = from[from.length - 1];
          if (!this.byEnding.has(ending)) this.byEnding.set(ending, []);
          this.byEnding.get(ending).push(rule);
        }
      });
    }

    /** The word that a rule makes of a text, or "" when it is not for it. The kinds are in tools/update-deinflection.mjs. */
    static apply({ kind, from, to, otherFrom, otherTo }, text) {
      if (kind === "p") return text.startsWith(from) ? to + text.slice(from.length) : "";
      if (!text.endsWith(from)) return "";
      const stem = text.slice(0, text.length - from.length);
      if (kind === "s") return stem + to;
      if (kind === "w") return stem ? "" : to;
      if (kind === "c") return stem.startsWith(otherFrom) && stem.length > otherFrom.length ? otherTo + stem.slice(otherFrom.length) + to : "";
      const at = stem.indexOf(otherFrom);
      return at < 0 ? "" : stem.slice(0, at) + otherTo + stem.slice(at + otherFrom.length) + to;
    }

    conditions(classes) {
      let out = 0;
      for (let i = 0; i < this.classes.length; i++) if (classes & (1 << i)) out |= this.classes[i];
      return out;
    }

    of(text) {
      let out = this.known.get(text);
      if (!out) {
        out = this.all(text);
        this.known.set(text, out);
        if (this.known.size > 6000) this.known.delete(this.known.keys().next().value);
      }
      return out;
    }

    all(text) {
      const out = [{ text, conditions: 0, trace: [] }];
      for (let at = 0; at < out.length && out.length < 1500; at++) {
        const form = out[at];
        const rules = this.byEnding.get(form.text[form.text.length - 1]) ?? [];
        if (form.trace.length > 9) continue;
        for (const rule of this.beginnings.length ? [...rules, ...this.beginnings] : rules) {
          if (form.conditions && !(form.conditions & rule.before)) continue;
          const next = Forms.apply(rule, form.text);
          if (next) out.push({ text: next, conditions: rule.after, trace: [rule.t, ...form.trace] });
        }
      }
      return out;
    }
  }

  // ---- The files ----

  class Blocks {
    constructor(name, places, files, most) {
      Object.assign(this, { name, places, files, most, kept: new Map(), coming: new Map() });
    }

    /** The block that a key would be in. */
    where(key) {
      let low = 0;
      let high = this.places.length;
      while (low < high) {
        const middle = (low + high) >> 1;
        if (this.places[middle][0] <= key) low = middle + 1;
        else high = middle;
      }
      return low - 1;
    }

    load(number) {
      if (number < 0 || number >= this.places.length) return null;
      const kept = this.kept.get(number);
      if (kept !== undefined) {
        // The least used block is the first of the map.
        this.kept.delete(number);
        this.kept.set(number, kept);
        return null;
      }
      if (!this.coming.has(number)) {
        const [file, at, size] = this.places[number].slice(-3);
        const work = this.files.read(this.name + file, at, size).then((text) => {
          this.kept.set(number, text);
          if (this.kept.size > this.most) this.kept.delete(this.kept.keys().next().value);
        });
        const done = () => this.coming.delete(number);
        work.then(done, done);
        this.coming.set(number, work);
      }
      return this.coming.get(number);
    }

    /** What follows the key in its line, or null. The block has to be loaded. */
    find(key, number = this.where(key)) {
      const text = this.kept.get(number);
      if (!text) return null;
      let low = 0;
      let high = text.length;
      while (low < high) {
        const start = text.lastIndexOf("\n", ((low + high) >> 1) - 1) + 1;
        const tab = text.indexOf("\t", start);
        const here = text.slice(start, tab);
        const end = text.indexOf("\n", tab);
        if (here === key) return text.slice(tab + 1, end < 0 ? text.length : end);
        if (here < key) low = end < 0 ? text.length : end + 1;
        else high = start;
      }
      return null;
    }
  }

  /** Says at once that a word does not exist, which is the answer for nearly every form that is tried. */
  class Known {
    constructor(bits) {
      this.bits = new Uint8Array(bits);
      this.size = this.bits.length * 8;
    }

    has(key) {
      const [a, b] = globalThis.NuvigoConvert.hash(key);
      for (let i = 0; i < 4; i++) {
        const bit = (a + i * b) % this.size;
        if (!(this.bits[bit >> 3] & (1 << (bit & 7)))) return false;
      }
      return true;
    }
  }

  /** Reads the files of one dictionary and unpacks parts of them. */
  class Files {
    constructor(ask) {
      Object.assign(this, { ask, recent: new Map() });
    }

    async read(name, at, size) {
      let whole = this.recent.get(name);
      if (!whole) {
        whole = this.ask(name);
        this.recent.set(name, whole);
        whole.catch(() => this.recent.delete(name));
        if (this.recent.size > 10) this.recent.delete(this.recent.keys().next().value);
      }
      const packed = new Uint8Array(await whole, at, size);
      return globalThis.NuvigoConvert.inflate(new Blob([packed]));
    }
  }

  /** One dictionary, opened. */
  async function load(record, read) {
    const index = await read(record.key, "index");
    const files = new Files((name) => read(record.key, name));
    const d = { key: record.key, id: record.id, kind: index.kind, language: index.language, index };
    if (index.kind === "words" || index.kind === "names") d.known = new Known(await read(record.key, "known"));
    if (index.kind === "words") {
      d.keys = new Blocks("k", index.k, files, 120);
      d.texts = new Blocks("d", index.d.blocks, files, 120);
      d.each = index.d.each;
    } else if (index.kind === "names") d.lines = new Blocks("n", index.n, files, 24);
    else if (index.kind === "pitch") d.lines = new Blocks("p", index.p, files, 40);
    else {
      d.lines = new Blocks("f", index.f, files, 40);
      d.common = new Blocks("c", index.c, files, 1);
      await d.common.load(0);
    }
    return d;
  }

  // ---- Words ----

  const isName = (piece) => piece.length > 1 && (KANJI.test(piece[0]) || /^[ァ-ヺー]+$/.test(piece));

  /**
   * The item of a line that is about this reading. The first field is a reading, or empty when it is the spelling.
   * Some lists have words in kanji without a reading, and those count for each one.
   */
  const about = (line, expression, reading) => {
    const wanted = hiragana(reading);
    const items = (line?.split("\t") ?? []).map((item) => item.split("|"));
    return items.find((fields) => (fields[0] || hiragana(expression)) === wanted) ?? (KANJI.test(expression) ? items.find((fields) => !fields[0]) : null) ?? null;
  };

  class Dictionary {
    constructor(rules, read) {
      Object.assign(this, { read, open: new Map(), lines: new Map(), turn: 0 });
      this.using = { main: null, words: [], names: null, frequency: [], pitch: [] };
      this.speak(rules);
    }

    /** The rules of the language that is learned. */
    speak(rules) {
      this.forms = new Forms(rules);
      this.lines.clear();
    }

    /** Uses the dictionaries of this list that are switched on, in its order. */
    async use(list) {
      const turn = ++this.turn;
      list = list.filter(study.fits);
      // JMdict knows best where a word ends, so it also does that when its meanings are switched off.
      const guide = list.some((d) => d.on && d.kind === "words") && !list.some((d) => d.on && d.tagged) ? list.find((d) => d.tagged) : null;
      const wanted = list.filter((d) => d.on || d === guide);
      const loaded = await Promise.all(
        wanted.map(async (record) => {
          try {
            if (!this.open.has(record.key)) this.open.set(record.key, load(record, this.read));
            return await this.open.get(record.key);
          } catch (error) {
            this.open.delete(record.key);
            study.report?.(record.id, error);
            return null;
          }
        }),
      );
      if (turn !== this.turn) return; // something else was chosen while the files came
      for (const key of [...this.open.keys()]) if (!wanted.some((d) => d.key === key)) this.open.delete(key);
      const of = (kind) => loaded.filter((d) => d?.kind === kind);
      const all = of("words");
      const main = all.find((d) => d.index.tagged) ?? all.find((d) => d.index.rules) ?? all[0] ?? null;
      const words = all.filter((d) => d.key !== guide?.key);
      this.using = { main, words, names: of("names")[0] ?? null, frequency: of("frequency"), pitch: of("pitch") };
      // The lists that say how common a word is when a line is split.
      this.usual = this.using.frequency.filter((d) => !d.index.highest).slice(0, 3);
      this.lines.clear();
    }

    /** Loads the meanings of the most common words, a little at a time. */
    async warm(blocks = 24) {
      const { main } = this.using;
      for (let i = 0; main && i < blocks; i++) await main.texts.load(i);
    }

    static parse(item, key) {
      const [expression, reading, entry, classes, grade] = item.split("|");
      return { expression: expression || key, reading: reading || key, entry: Number(entry), classes: Number(classes || 0), grade: Number(grade || 0) };
    }

    /** How common a word is as it is written here. A small number is a common word. */
    rank(word, kana) {
      const own = !KANJI.test(word.expression);
      if (study.learned() === "zh") return this.often(word, 60000 / Math.max(1, word.grade));
      let best = 0;
      for (const list of this.usual) {
        const found = about(list.common.find(word.expression, 0), word.expression, word.reading);
        if (!found) continue;
        const [plain, inKana] = [Number(found[1] || 0), Number(found[2] || 0)];
        const number = kana ? inKana || (own ? plain : 0) : plain;
        if (number && (!best || number < best)) best = number;
      }
      if (best) return best;
      if (kana && !own) return 400000;
      const [none, some, usual, common] = this.usual.length ? [600000, 150000, 60000, 60000] : [600000, 150000, 30000, 4000];
      return [none, some, usual, common][word.grade] ?? none;
    }

    /** The same for a language without kana. `none` is for words that no list has. */
    often(word, none = 1e6) {
      let best = 0;
      for (const list of this.usual) {
        const found = about(list.common.find(word.expression, 0), word.expression, word.reading);
        const number = Number(found?.[1] || 0);
        if (number && (!best || number < best)) best = number;
      }
      return best || none;
    }

    /** The words that a line consists of: [{text, start, words}] with gaps between them left out. */
    split(line) {
      let work = this.lines.get(line);
      if (!work) {
        work = study.language().spaced ? study.splitWords(this, line) : this.work(line);
        this.lines.set(line, work);
        work.catch(() => this.lines.delete(line));
        if (this.lines.size > 80) this.lines.delete(this.lines.keys().next().value);
      }
      return work;
    }

    async work(line) {
      const { main, words, names } = this.using;
      if (!main) return [];
      const others = words.filter((d) => d !== main);
      const text = line.normalize("NFKC").length === line.length ? line.normalize("NFKC") : line;
      const size = text.length;
      const stops = Array.from({ length: size }, (_, i) => GAP.test(line[i]) || GAP.test(text[i]));
      const starts = [];
      const wanted = new Set();
      const named = new Set();
      const owned = new Map();
      const loads = [];
      const tried = new Map();
      let since = performance.now();
      for (let start = 0; start < size; start++) {
        if (stops[start] || /[\uDC00-\uDFFF]/.test(text[start])) continue;
        const pieces = [];
        for (let end = start + 1; end <= Math.min(size, start + LONGEST) && !stops[end - 1]; end++) {
          const piece = text.slice(start, end);
          const written = new Set([piece]);
          if (KATAKANA.test(piece)) written.add(hiragana(piece));
          if (/[っッー〜～]/.test(piece.slice(1, -1))) for (const change of [less, calm]) written.add(change(piece)).add(hiragana(change(piece)));
          let own = 0;
          for (const variant of written) {
            for (const form of this.forms.of(variant)) {
              let there = tried.get(form.text);
              if (there === undefined) tried.set(form.text, (there = main.known.has(form.text)));
              if (!there) continue;
              pieces.push({ length: end - start, form, plain: own === 0 });
              wanted.add(main.keys.where(form.text));
            }
            own++;
          }
          if (names && isName(piece) && !named.has(piece) && names.known.has(piece)) {
            named.add(piece);
            loads.push(names.lines.load(names.lines.where(piece)));
          }
          // Words that only another dictionary has are found when they are written in kanji or katakana only.
          if (others.length && ALONE.test(piece) && !owned.has(piece)) {
            const there = main.known.has(piece) ? [] : others.filter((d) => d.known.has(piece));
            owned.set(piece, there);
            for (const d of there) loads.push(d.keys.load(d.keys.where(piece)));
          }
        }
        starts.push([start, pieces]);
        // The picture and the subtitles come first.
        if (performance.now() - since > 8) {
          await new Promise((go) => setTimeout(go));
          since = performance.now();
        }
      }
      await Promise.all([...[...wanted].map((n) => main.keys.load(n)), ...loads]);

      const options = new Map();
      since = performance.now();
      for (const [start, pieces] of starts) {
        options.set(start, this.match(text, start, pieces, { main, names, named, owned }));
        if (performance.now() - since > 8) {
          await new Promise((go) => setTimeout(go));
          since = performance.now();
        }
      }
      return this.choose(line, text, stops, options);
    }

    /** Every word that can begin at `start`, by its length. */
    match(text, start, pieces, { main, names, named, owned }) {
      const byLength = new Map();
      const seen = new Map();
      const exact = new Set();
      for (const { length, form, plain } of pieces) {
        let found = seen.get(form.text);
        if (found === undefined) {
          const line = main.keys.find(form.text);
          found = line === null ? null : line.split("\t").map((item) => Dictionary.parse(item, form.text));
          seen.set(form.text, found);
        }
        if (!found) continue;
        const kana = !KANJI.test(form.text);
        for (const word of found) {
          // A dictionary that does not say how its words are conjugated gets the benefit of the doubt.
          if (form.conditions && main.index.rules && !(form.conditions & this.forms.conditions(word.classes))) continue;
          const rank = (word.rank ??= this.rank(word, kana));
          const steps = form.trace.length;
          // A bare stem is hardly ever what was said, and neither is a rare word that only sounds like this.
          let cost = Math.log(rank + 20) + 2.4 + steps * 0.45 + (plain ? 0 : 1.2);
          if (length === 1 && !(word.classes & SMALL)) cost += kana ? 5 : 1.2;
          if (!steps && plain && word.grade > 1) exact.add(length);
          const all = byLength.get(length) ?? byLength.set(length, new Map()).get(length);
          const key = `${word.expression}|${word.reading}`;
          const known = all.get(key);
          if (!known || cost < known.cost) all.set(key, { ...word, cost, steps, rank, kana, plain, trace: form.trace });
        }
      }
      for (const length of exact) for (const word of byLength.get(length).values()) if (word.steps) word.cost += 3;
      // ケタケタ stands in the dictionary as it is, so it is not shown as けたけた, and it is as common as that.
      for (const all of byLength.values()) {
        for (const word of all.values()) {
          if (word.plain || word.steps) continue;
          const same = [...all.values()].find((other) => other.plain && !other.steps && other.entry === word.entry);
          if (!same) continue;
          same.cost = Math.min(same.cost, word.cost);
          word.cost = same.cost + 0.1;
        }
      }
      const alone = (length, word) => byLength.set(length, new Map([["alone", { reading: "", cost: 17 - length, steps: 0, trace: [], classes: 0, ...word }]]));
      for (let length = Math.min(LONGEST, text.length - start); length > 1; length--) {
        if (byLength.has(length)) continue;
        const piece = text.slice(start, start + length);
        const line = named.has(piece) ? names.lines.find(piece) : null;
        if (line) alone(length, { name: line.split("\t").map((item) => item.split("|")), expression: piece });
        else if (owned.get(piece)?.some((d) => d.keys.find(piece))) alone(length, { own: true, expression: piece });
      }
      return byLength;
    }

    /** The cheapest way through the line: common words, and few of them. */
    choose(line, text, stops, options) {
      const size = text.length;
      const best = new Array(size + 1).fill(Infinity);
      const from = new Array(size + 1).fill(null);
      best[0] = 0;
      const take = (start, length, cost, words) => {
        if (best[start] + cost < best[start + length]) {
          best[start + length] = best[start] + cost;
          from[start + length] = { start, length, words };
        }
      };
      for (let start = 0; start < size; start++) {
        if (best[start] === Infinity) continue;
        if (stops[start]) {
          take(start, 1, 0, null);
          continue;
        }
        for (const [length, words] of options.get(start) ?? []) {
          const sorted = [...words.values()].sort((a, b) => a.cost - b.cost);
          take(start, length, sorted[0].cost, sorted);
        }
        // Unknown text: a run of katakana, letters or digits stays together.
        const run = /^(?:[ァ-ヺー]+|[A-Za-z0-9Ａ-Ｚａ-ｚ０-９]+|[\uD800-\uDBFF][\uDC00-\uDFFF]|.)/.exec(text.slice(start))[0].length;
        take(start, run, (KATAKANA.test(text[start]) ? 13 : 15) + run * 0.5, []);
      }
      const out = [];
      for (let end = size; end > 0; end = from[end].start) {
        const { start, length, words } = from[end];
        if (words === null) continue;
        const small = this.isSmall(line.slice(start, end), words);
        out.unshift({ text: line.slice(start, end), start, end, words, inner: words.length && !small ? this.inner(text, start, end, words[0], options.get(start)) : [], small });
      }
      return out;
    }

    /**
     * The shorter words that it begins with, the longest first: 存分 for 存分に. `joined` is for those that are the same
     * word with something after it. The others are only for a dictionary that does not have the whole one.
     */
    inner(text, start, end, first, byLength) {
      const out = [];
      if (first.name) return out;
      const chinese = study.learned() === "zh";
      const whole = hiragana(first.reading);
      for (const length of [...byLength.keys()].filter((n) => n < end - start).sort((a, b) => b - a)) {
        const piece = text.slice(start, start + length);
        const kana = !KANJI.test(piece);
        const joins = !chinese && JOINS.test(text.slice(start + length, end));
        if (kana ? length < 3 : length < 2 && !joins) continue;
        const word = [...byLength.get(length).values()]
          .sort((a, b) => a.cost - b.cost)
          .find((w) => {
            if (w.name || w.classes & SMALL || w.entry === first.entry) return false;
            if (w.own || chinese) return true;
            // 上 is no part of 上がる, which is read in another way. The last kana of a verb changes: 持って来る and 持つ.
            const reading = hiragana(w.reading);
            return whole.startsWith(w.steps ? reading.slice(0, -1) || reading : reading);
          });
        if (!word) continue;
        const joined = joins && !word.steps && !word.own && word.plain && length > (kana ? 3 : 0) && whole.startsWith(hiragana(word.reading) + text[start + length]);
        out.push({ ...word, joined });
        if (out.length === 4) break;
      }
      return out;
    }

    isSmall(text, words) {
      if (!words.length) return !JAPANESE.test(text) || text.length === 1;
      const [first] = words;
      return !first.name && Boolean(first.classes & SMALL) && text.length <= 3;
    }

    /** An entry of a dictionary: the spellings that it has, and its meanings. */
    async entry(d, number) {
      const block = Math.floor(number / d.each);
      await d.texts.load(block);
      const [spellings = "", ...senses] = (d.texts.kept.get(block) ?? "").split("\n")[number % d.each]?.split("\t") ?? [];
      return {
        spellings: spellings.split(","),
        senses: senses.map((sense) => {
          const [kind, note, meaning] = sense.split("|");
          return { kind, note, meaning: d.language === study.learned() ? [meaning] : meaning.split("; ") };
        }),
      };
    }

    /** What a dictionary says about a word that was found in another one. */
    async explained(d, word, spellings) {
      const same = spellings.map((s) => s.split("/")).filter(([expression, reading = expression]) => expression !== word.expression && reading === word.reading);
      for (const expression of [word.expression, ...same.slice(0, 5).map(([other]) => other)]) {
        if (!d.known.has(expression)) continue;
        await d.keys.load(d.keys.where(expression));
        const items = (d.keys.find(expression) ?? "").split("\t").filter((item) => item && item[0] !== "=").map((item) => Dictionary.parse(item, expression));
        // Words without a reading of their own were found by their spelling alone. Pinyin is not written the same way everywhere.
        const right = items.filter((item) => (word.own || study.learned() !== "ja" ? item.expression === expression : item.expression === expression && hiragana(item.reading) === hiragana(word.reading)));
        if (!right.length) continue;
        const entries = await Promise.all([...new Set(right.map((item) => item.entry))].slice(0, 3).map((n) => this.entry(d, n)));
        return { reading: right[0].reading, senses: entries.flatMap((e) => e.senses).slice(0, 8) };
      }
      return null;
    }

    async numbers(word) {
      return Promise.all(
        this.using.frequency.map(async (d) => {
          await d.lines.load(d.lines.where(word.expression));
          const found = about(d.lines.find(word.expression), word.expression, word.reading);
          return { list: d.id, plain: Number(found?.[1] || 0), kana: Number(found?.[2] || 0), highest: d.index.highest };
        }),
      );
    }

    /** What the accent dictionaries say, in the user's order. A TV shows one accent, so the first that has the word is enough. */
    async accents(word) {
      const all = [];
      for (const d of this.using.pitch) {
        await d.lines.load(d.lines.where(word.expression));
        const found = about(d.lines.find(word.expression), word.expression, word.reading);
        if (found) all.push({ list: d.id, positions: found[1].split(" ").map(Number) });
        if (found && !study.phone) break;
      }
      return all;
    }

    async view(word) {
      if (word.name) return { word: word.expression, reading: "", from: this.using.names?.id, names: word.name.map(([reading, kind]) => ({ reading, kind })), parts: [], frequencies: [], pitch: [], trace: [] };
      const { words } = this.using;
      const main = word.from ?? this.using.main;
      const own = word.own || !main ? { spellings: [], senses: [] } : await this.entry(main, word.entry);
      const found = await Promise.all(words.map((d) => (d === main ? own : this.explained(d, word, own.spellings))));
      const parts = words.map((d, i) => ({ id: d.id, language: d.language, senses: found[i]?.senses ?? [] })).filter((part) => part.senses.length);
      if (word.own) {
        const reading = found.find((f) => f?.reading)?.reading ?? "";
        word = { ...word, reading: reading || word.expression };
      }
      const [numbers, accents] = await Promise.all([this.numbers(word), this.accents(word)]);
      // It is in kana in the line, and that is also how it is usually written.
      const both = numbers.filter((n) => n.kana && !n.highest);
      const kana = Boolean(word.kana) && KANJI.test(word.expression) && both.length > 0 && both.every((n) => !n.plain || n.kana < n.plain);
      return {
        weight: word.weight ?? 0,
        word: word.expression,
        reading: word.reading === word.expression ? "" : word.reading,
        kana,
        kind: own.senses[0]?.kind ?? "",
        note: own.senses[0]?.note ?? "",
        parts,
        frequencies: numbers.map((n) => ({ list: n.list, number: (word.kana && n.kana) || n.plain || n.kana })).filter((f) => f.number),
        accents,
        pitch: accents[0]?.positions ?? [],
        trace: [...(word.said ?? []), ...word.trace.map((t) => this.forms.names[t])],
      };
    }

    /** What the popup shows for a word of the line: the likely words first, each entry once. */
    async entries(token) {
      const seen = new Set();
      const words = token.words.filter((w) => w.name || w.own || (!seen.has(w.entry) && seen.add(w.entry)));
      // Words that only sound the same are not listed after one that is written like this.
      const same = words.filter((w) => w.name || !words[0] || (w.cost < words[0].cost + 7 && (w.plain || !words[0].plain)));
      const views = (await Promise.all(same.slice(0, 6).map((word) => this.view(word)))).filter((view) => view.names || view.parts.length);
      return this.complete(token, same, views);
    }

    /**
     * Not every dictionary has the same words: one has 存分に and another only 存分. Each one that says nothing about the
     * first word tells what it has about a shorter one, as an entry of its own (`shorter` is "entry"). A word that only has
     * に or と after it is named in any case.
     */
    async complete(token, words, views) {
      const [first] = views;
      if (first?.names) return views;
      const missing = new Set(this.using.words.map((d) => d.id).filter((id) => !first?.parts.some((part) => part.id === id)));
      // In a language with spaces the shorter words are among the others already: the verb of a phrase.
      const spaced = study.language().spaced;
      const inner = spaced ? views.slice(1).filter((view) => view.weight < first.weight) : await Promise.all((token.inner ?? []).filter((word) => missing.size || word.joined).map(async (word) => ({ ...(await this.view(word)), joined: word.joined })));
      const added = [];
      for (const view of inner) {
        const parts = view.parts.filter((part) => missing.has(part.id));
        for (const part of parts) missing.delete(part.id);
        if (parts.length) added.push({ ...view, parts, shorter: "entry" });
        else if (!spaced && view.joined && view.parts.length) added.push({ ...view, shorter: "line" });
      }
      if (!added.length) return views;
      if (!first) return added.map((view, i) => (i ? view : { ...view, shorter: "" }));
      return [first, ...added, ...views.slice(1).filter((view) => !added.some((a) => a.word === view.word && a.reading === view.reading))];
    }
  }

  study.isJapanese = (text) => JAPANESE.test(text);
  study.hasKanji = (text) => KANJI.test(text);
  study.Dictionary = Dictionary;
})();
