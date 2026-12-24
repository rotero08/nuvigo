// Finds the words of a subtitle line in the small dictionary, on the TV itself.
//
// The dictionary is made by tv/dictionaries.py: sorted lines in small packed blocks. A line of subtitles is
// split into words as soon as it is on the screen, so the popup is ready before a key is pressed.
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
  const SMALL = 64;

  const hiragana = (text) => text.replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));
  // すっっごーーい, なーーに: what is stretched for effect is looked up without it.
  const calm = (text) => text.replace(/([ぁ-ゖァ-ヺ])[っッー〜～]+(?=.)/g, "$1");
  const less = (text) => text.replace(/([っッー〜～])\1+/g, "$1");

  // ---- Dictionary forms, with Yomitan's rules (assets/deinflect/japanese.json) ----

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
      // The classes as tv/dictionaries.py writes them.
      this.classes = ["v1", "v5", "vk", "vs", "vz", "adj-i"].map((name) => flags.get(name) || 0);
      this.names = raw.transforms.map((t) => t.name);
      this.known = new Map();
      this.byEnding = new Map();
      raw.transforms.forEach((transform, t) => {
        for (const [kind, from, to, before, after] of transform.rules) {
          const rule = { t, whole: kind === "w", from, to, before: all(before), after: all(after) };
          const ending = from[from.length - 1];
          if (!this.byEnding.has(ending)) this.byEnding.set(ending, []);
          this.byEnding.get(ending).push(rule);
        }
      });
    }

    conditions(classes) {
      let out = 0;
      for (let i = 0; i < 6; i++) if (classes & (1 << i)) out |= this.classes[i];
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
        const rules = this.byEnding.get(form.text[form.text.length - 1]);
        if (!rules || form.trace.length > 9) continue;
        for (const rule of rules) {
          if (form.conditions && !(form.conditions & rule.before)) continue;
          if (!form.text.endsWith(rule.from)) continue;
          const stem = form.text.length - rule.from.length;
          if (rule.whole && stem) continue;
          const next = form.text.slice(0, stem) + rule.to;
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
      let a = 0x811c9dc5;
      let b = 0x9747b28c;
      for (let i = 0; i < key.length; i++) {
        const unit = key.charCodeAt(i);
        a = Math.imul(a ^ unit, 0x01000193);
        b = Math.imul(b ^ unit, 0x5bd1e995);
      }
      a = (a ^ (a >>> 15)) >>> 0;
      b = ((b ^ (b >>> 13)) | 1) >>> 0;
      for (let i = 0; i < 4; i++) {
        const bit = (a + i * b) % this.size;
        if (!(this.bits[bit >> 3] & (1 << (bit & 7)))) return false;
      }
      return true;
    }
  }

  /** Reads files that belong to the app and unpacks parts of them. */
  class Files {
    constructor(folder, ask) {
      Object.assign(this, { folder, ask, recent: new Map() });
    }

    async read(name, at, size) {
      let whole = this.recent.get(name);
      if (!whole) {
        whole = this.ask(`${this.folder}/${name}.bin`);
        this.recent.set(name, whole);
        whole.catch(() => this.recent.delete(name));
        if (this.recent.size > 12) this.recent.delete(this.recent.keys().next().value);
      }
      const packed = new Uint8Array(await whole, at, size);
      return new Response(new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate-raw"))).text();
    }
  }

  // ---- Words ----

  const isName = (piece) => piece.length > 1 && (KANJI.test(piece[0]) || /^[ァ-ヺー]+$/.test(piece));

  class Dictionary {
    constructor(index, rules, ask, folder, known, names) {
      const files = new Files(folder, ask);
      this.known = new Known(known);
      this.knownNames = names ? new Known(names) : null;
      this.forms = new Forms(rules);
      this.keys = new Blocks("k", index.k, files, 160);
      this.names = index.n ? new Blocks("n", index.n, files, 24) : null;
      this.texts = new Blocks("d", index.d.blocks, files, 120);
      this.each = index.d.each;
      this.lists = index.lists;
      this.usual = index.lists.filter((list) => list.on).length; // these say how common a word is, whatever is shown
      this.about = { main: index.main, names: index.names, more: index.more, lists: index.lists, pitch: index.pitch };
      this.more = index.more.map((about, i) => ({ ...about, name: `m${i}`, texts: new Blocks(`m${i}-`, about.k, files, 30), own: null }));
      this.ask = (name) => ask(`${folder}/${name}.bin`);
      this.lines = new Map();
      this.using = { main: true, names: true, more: [], lists: index.lists.map(() => true), pitch: 0 };
    }

    /** What the user has chosen: `on(id)` says it for a dictionary or a frequency list, `pitch` is the name of one. */
    async use(on, pitch) {
      const turn = (this.turn = (this.turn ?? 0) + 1);
      const more = this.more.filter((d) => on(d.id));
      await Promise.all(more.map(async (d) => (d.own ??= new Known(await this.ask(`${d.name}own`)))));
      if (turn !== this.turn) return; // something else was chosen while the files came
      const { main, names, lists } = this.about;
      this.using = { main: on(main.id), names: Boolean(names) && on(names.id), more, lists: lists.map((l) => on(l.id)), pitch: this.about.pitch.indexOf(pitch) };
      this.lines.clear();
    }

    /** Loads the meanings of the most common words, a little at a time. */
    async warm(blocks = 24) {
      for (let i = 0; i < blocks; i++) await this.texts.load(i);
    }

    static parse(item, key) {
      const [expression, reading, entry, classes, grade, pairs, pitch] = item.split("|");
      return {
        expression: expression || key,
        reading: reading || key,
        entry: Number(entry),
        classes: Number(classes || 0),
        grade: Number(grade || 0),
        numbers: pairs ? pairs.split(",").map((pair) => pair.split("/").map((n) => Number(n) || null)) : [],
        pitch: pitch ? pitch.split("/").map((list) => (list ? list.split(" ").map(Number) : [])) : [],
      };
    }

    /** How common a word is as it is written here. A small number is a common word. */
    rank(word, kana) {
      const own = !KANJI.test(word.expression);
      let best = 0;
      for (const [plain, inKana] of word.numbers.slice(0, this.usual)) {
        const number = kana ? inKana || (own ? plain : 0) : plain;
        if (number && (!best || number < best)) best = number;
      }
      if (best) return best;
      if (kana && !own) return 400000;
      return word.grade > 1 ? 40000 : word.grade ? 150000 : 600000;
    }

    /** It is in kana in the line, and that is also how it is usually written. */
    mostlyKana(word) {
      if (!word.kana || !KANJI.test(word.expression)) return false;
      const both = word.numbers.slice(0, this.usual).filter(([, inKana]) => inKana);
      return both.length > 0 && both.every(([plain, inKana]) => !plain || inKana < plain);
    }

    /** The words that a line consists of: [{text, start, words}] with gaps between them left out. */
    split(line) {
      let work = this.lines.get(line);
      if (!work) {
        work = this.work(line);
        this.lines.set(line, work);
        work.catch(() => this.lines.delete(line));
        if (this.lines.size > 80) this.lines.delete(this.lines.keys().next().value);
      }
      return work;
    }

    async work(line) {
      const text = line.normalize("NFKC").length === line.length ? line.normalize("NFKC") : line;
      const size = text.length;
      const stops = Array.from({ length: size }, (_, i) => GAP.test(line[i]) || GAP.test(text[i]));
      const starts = [];
      const wanted = new Set();
      const names = new Set();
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
              if (there === undefined) tried.set(form.text, (there = this.known.has(form.text)));
              if (!there) continue;
              pieces.push({ length: end - start, form, plain: own === 0 });
              wanted.add(this.keys.where(form.text));
            }
            own++;
          }
          if (this.using.names && isName(piece) && this.knownNames?.has(piece)) {
            named.add(piece);
            names.add(this.names.where(piece));
          }
          if (ALONE.test(piece) && !owned.has(piece)) {
            const there = this.using.more.filter((d) => d.own.has(piece));
            owned.set(piece, there);
            for (const d of there) loads.push(d.texts.load(d.texts.where(piece)));
          }
        }
        starts.push([start, pieces]);
        // The picture and the subtitles come first.
        if (performance.now() - since > 8) {
          await new Promise((go) => setTimeout(go));
          since = performance.now();
        }
      }
      await Promise.all([...[...wanted].map((n) => this.keys.load(n)), ...[...names].map((n) => this.names.load(n)), ...loads]);

      const options = new Map();
      since = performance.now();
      for (const [start, pieces] of starts) {
        options.set(start, this.match(text, start, pieces, named, owned));
        if (performance.now() - since > 8) {
          await new Promise((go) => setTimeout(go));
          since = performance.now();
        }
      }
      return this.choose(line, text, stops, options);
    }

    /** Every word that can begin at `start`, by its length. */
    match(text, start, pieces, named, owned) {
      const byLength = new Map();
      const seen = new Map();
      const exact = new Set();
      for (const { length, form, plain } of pieces) {
        let found = seen.get(form.text);
        if (found === undefined) {
          const line = this.keys.find(form.text);
          found = line === null ? null : line.split("\t").map((item) => Dictionary.parse(item, form.text));
          seen.set(form.text, found);
        }
        if (!found) continue;
        const kana = !KANJI.test(form.text);
        for (const word of found) {
          if (form.conditions && !(form.conditions & this.forms.conditions(word.classes))) continue;
          const rank = this.rank(word, kana);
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
      if (named.size) {
        for (let length = Math.min(LONGEST, text.length - start); length > 1; length--) {
          const piece = text.slice(start, start + length);
          const line = !byLength.has(length) && named.has(piece) ? this.names.find(piece) : null;
          if (!line) continue;
          const names = line.split("\t").map((item) => item.split("|"));
          byLength.set(length, new Map([["name", { name: names, expression: piece, reading: "", cost: 17 - length, steps: 0, trace: [], numbers: [], pitch: [], classes: 0 }]]));
        }
      }
      // Words that only the other dictionaries have.
      for (let length = Math.min(LONGEST, text.length - start); length > 1; length--) {
        const piece = text.slice(start, start + length);
        if (byLength.has(length) || !owned.get(piece)?.some((d) => d.texts.find(piece))) continue;
        byLength.set(length, new Map([["own", { own: true, expression: piece, reading: piece, cost: 17 - length, steps: 0, trace: [], numbers: [], pitch: [], classes: 0 }]]));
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
        out.unshift({ text: line.slice(start, end), start, end, words, small: this.isSmall(line.slice(start, end), words) });
      }
      return out;
    }

    isSmall(text, words) {
      if (!words.length) return !JAPANESE.test(text) || text.length === 1;
      const [first] = words;
      return !first.name && Boolean(first.classes & SMALL) && text.length <= 3;
    }

    /** What one of the other dictionaries says about a word. */
    async explained(d, word) {
      const line = async (key) => {
        await d.texts.load(d.texts.where(key));
        return d.texts.find(key);
      };
      let found = await line(word.expression);
      let { expression } = word;
      if (found?.startsWith("=")) found = await line((expression = found.slice(1)));
      if (!found) return [];
      const wanted = hiragana(word.reading);
      const out = [];
      for (const item of found.split("\t")) {
        const [reading, ...senses] = item.split("|");
        if (word.own || (reading || hiragana(expression)).includes(wanted)) out.push(...senses);
      }
      return [...new Set(out)].slice(0, 8);
    }

    /** What the popup shows for a word of the line: the likely words first, each entry once. */
    async entries(token) {
      const seen = new Set();
      const words = token.words.filter((w) => w.name || w.own || (!seen.has(w.entry) && seen.add(w.entry)));
      // Words that only sound the same are not listed after one that is written like this.
      const same = words.filter((w) => w.name || !words[0] || (w.cost < words[0].cost + 7 && (w.plain || !words[0].plain)));
      const listed = same.slice(0, 6);
      const { using } = this;
      const more = new Map();
      const own = async (word) => {
        const parts = await Promise.all(using.more.map(async (d) => ({ id: d.id, language: d.language, senses: await this.explained(d, word) })));
        more.set(word, parts.filter((part) => part.senses.length));
      };
      await Promise.all(listed.flatMap((w) => (w.name ? [] : w.own ? [own(w)] : [own(w), this.texts.load(Math.floor(w.entry / this.each))])));
      return listed.map((word) => {
        if (word.own) return { word: word.expression, reading: "", senses: [], more: more.get(word), frequencies: [], pitch: [], trace: [] };
        if (word.name) return { word: word.expression, reading: "", names: word.name.map(([reading, kind]) => ({ reading, kind })), senses: [], frequencies: [], pitch: [], trace: [] };
        const block = this.texts.kept.get(Math.floor(word.entry / this.each)) ?? "";
        const line = block.split("\n")[word.entry % this.each] ?? "";
        const senses = line.split("\t").filter(Boolean).map((sense) => {
          const [kind, note, meaning] = sense.split("|");
          return { kind, note, meaning: meaning.split("; ") };
        });
        const frequencies = word.numbers
          .map(([plain, inKana], i) => ({ list: this.lists[i].id, number: using.lists[i] && ((word.kana && inKana) || plain || inKana) }))
          .filter((f) => f.number);
        return {
          word: word.expression,
          reading: word.reading === word.expression ? "" : word.reading,
          kana: this.mostlyKana(word),
          senses,
          // What none of the chosen dictionaries has is still explained.
          main: using.main || !more.get(word).length ? this.about.main.id : "",
          more: more.get(word),
          frequencies,
          pitch: word.pitch[using.pitch] ?? [],
          trace: word.trace.map((t) => this.forms.names[t]),
        };
      });
    }
  }

  const ask = (kind) => (address) =>
    new Promise((resolve, reject) => {
      // fetch() refuses file:// addresses, where the app lives on the TV.
      const request = new XMLHttpRequest();
      request.open("GET", address);
      request.responseType = kind;
      request.onload = () => (request.response ? resolve(request.response) : reject(new Error(`cannot read ${address}`)));
      request.onerror = () => reject(new Error(`cannot read ${address}`));
      request.send();
    });

  study.isJapanese = (text) => JAPANESE.test(text);
  study.hasKanji = (text) => KANJI.test(text);
  study.Dictionary = Dictionary;
  study.openDictionary = async (folder, forms) => {
    const raw = ask("arraybuffer");
    const [index, rules, known, names] = await Promise.all([
      ask("json")(`${folder}/index.json`),
      ask("json")(forms),
      raw(`${folder}/known.bin`),
      raw(`${folder}/names.bin`).catch(() => null),
    ]);
    return new Dictionary(index, rules, raw, folder, known, names);
  };
})();
