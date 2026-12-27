// Makes a small dictionary for the TV from a Yomitan archive. It runs wherever the file is: in the browser of a
// phone or a computer that sends it to the TV, on the TV for the free ones that it downloads, and in the checks.
//
// The work itself is a program in Rust (dict/src/small, which also says what is in the files), as WebAssembly, and
// tv/build.py puts it into the page as `NuvigoProgram`. This gives it out: workers make a part of each bank of the
// archive, two of them put the parts together, and all of them pack what comes out. Each worker is this same script
// again. Where there are no workers, this thread does it all.
(function converter() {
  "use strict";
  // The numbers of `Kind::ALL` and `Job::ALL` there. Only the first three kinds have entries.
  const KINDS = { words: 0, foreign: 1, chinese: 2, names: 3, frequency: 4, occurrences: 5, pitch: 6 };
  const [ALL, LINES, ENTRIES] = [0, 1, 2];

  // ---- The program ----

  const bytesOf = (blob) => (blob.arrayBuffer ? blob.arrayBuffer() : new Response(blob).arrayBuffer()); // before 2019
  /** The bytes that a text in base64 stands for. */
  function decode(text) {
    const raw = atob(text);
    const out = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
    return out;
  }

  /** What one worker can do. Each has a memory of its own, so all parts have to go to whoever puts them together. */
  async function hands(program) {
    const made = await WebAssembly.instantiate(program);
    const { exports: own } = made.instance || made;
    const put = (data) => {
      const at = own.input(data.length) >>> 0; // first, as the memory can be another one after it
      new Uint8Array(own.memory.buffer, at, data.length).set(data);
    };
    const get = (length) => {
      const out = new Uint8Array(own.memory.buffer, own.output() >>> 0, length === -1 ? own.length() : length).slice();
      if (length === -1) throw new Error(new TextDecoder().decode(out));
      return out;
    };
    const text = (length) => new TextDecoder().decode(get(length));
    /** A file as the archive has it. Before it comes its name again, and how long that part is only stands there. */
    const load = async (blob, { at, size, whole, packed, head }) => {
      let data = new Uint8Array(await bytesOf(blob.slice(at, at + head + size)));
      const view = new DataView(data.buffer);
      const from = 30 + view.getUint16(26, true) + view.getUint16(28, true);
      data = from + size <= data.length ? data.subarray(from, from + size) : new Uint8Array(await bytesOf(blob.slice(at + from, at + from + size)));
      put(data);
      get(own.bank(packed ? whole : 0));
    };
    return {
      ready: () => true,
      /** The text of a small file. */
      async read(blob, file) {
        await load(blob, file);
        return text(own.whole());
      },
      async look(blob, bank) {
        await load(blob, bank);
        return text(own.about());
      },
      /** The three pieces of a part: its tables, its lines, and what its entries say. */
      async part(blob, bank, kind) {
        await load(blob, bank);
        get(own.part(kind));
        return [0, 1, 2].map((piece) => get(own.piece(piece)));
      },
      take(kind, job, ...pieces) {
        pieces.forEach((data, piece) => data && (put(data), get(own.give(piece))));
        get(own.take(kind, job));
      },
      next: () => get(own.next()),
      finish: () => [get(own.known()), text(own.index())],
      pack(blocks) {
        put(blocks);
        return get(own.packed());
      },
      unpack(block) {
        put(block);
        return text(own.unpacked());
      },
    };
  }

  /** What is given away and not copied. */
  const buffers = (given) => given.filter((data) => data && data.buffer).map((data) => data.buffer);

  /** In a worker: does what it is asked for, one after the other. */
  function serve() {
    let own;
    let last = Promise.resolve();
    onmessageerror = () => {
      throw new Error("it cannot take the program");
    };
    onmessage = ({ data: { id, program, work, given } }) => {
      if (program) own = hands(program);
      last = last.then(async () => {
        try {
          const said = await (await own)[work](...given);
          postMessage({ id, said }, buffers([].concat(said)));
        } catch (error) {
          postMessage({ id, problem: String((error && error.message) || error) });
        }
      });
    };
  }

  /** The same as `hands`, in a worker. TVs before 2021 cannot give it the program when it is compiled. */
  function worker(program, bytes) {
    const code = URL.createObjectURL(new Blob([`self.globalThis || (self.globalThis = self); (${converter})(); NuvigoConvert.serve();`], { type: "text/javascript" }));
    const own = new Worker(code);
    URL.revokeObjectURL(code);
    const asked = new Map();
    let count = 0;
    own.onmessage = ({ data: { id, said, problem } }) => {
      const [done, fail] = asked.get(id);
      asked.delete(id);
      if (problem === undefined) done(said);
      else fail(new Error(problem));
    };
    own.onerror = (event) => {
      if (event.preventDefault) event.preventDefault();
      for (const [, fail] of asked.values()) fail(new Error(event.message || "it was stopped"));
      asked.clear();
    };
    const ask = (work, given, more = {}) =>
      new Promise((done, fail) => {
        asked.set((count += 1), [done, fail]);
        own.postMessage({ id: count, work, given, ...more }, buffers(given));
      });
    const started = ask("ready", [], { program }).catch((error) => {
      if (error.name !== "DataCloneError") throw error;
      return ask("ready", [], { program: bytes });
    });
    const out = { end: () => own.terminate(), started };
    for (const work of ["read", "look", "part", "take", "next", "pack", "finish"]) out[work] = async (...given) => ask(work, given);
    return out;
  }

  let program = null;
  /** The program, which the page has as a text: compiled, and its bytes. */
  function ready() {
    if (typeof WebAssembly === "undefined") throw new Error("this browser is too old for it. Try another one");
    if (!program) {
      const bytes = decode(globalThis.NuvigoProgram);
      program = Promise.all([WebAssembly.compile(bytes), bytes]);
    }
    return program;
  }

  /** As many workers as the banks need. One processor stays free for the page, which may show a film. The first two also put the parts together. */
  async function team(banks) {
    const count = Math.max(2, Math.min(8, ((globalThis.navigator && navigator.hardwareConcurrency) || 4) - 1, banks));
    const all = [];
    const [own, bytes] = await ready();
    try {
      if (typeof Worker === "undefined") throw new Error("there are none");
      for (let i = 0; i < count; i++) all.push(worker(own, bytes));
      await Promise.all(all.map((one) => one.started));
    } catch (_) {
      for (const one of all) one.end();
      const here = await hands(own);
      const one = { end() {} };
      for (const work in here) one[work] = async (...given) => here[work](...given);
      all.splice(0, all.length, one);
    }
    const free = [...all].reverse(); // the first two have other work
    const waiting = [];
    const next = () => {
      while (free.length && waiting.length) {
        const own = free.shift();
        const [work, given, done, fail] = waiting.shift();
        own[work](...given).then(done, fail).then(() => {
          if (all.indexOf(own) < 2) free.push(own);
          else free.unshift(own);
          next();
        });
      }
    };
    return {
      all,
      /** Gives work to whoever is free. */
      ask: (work, ...given) => new Promise((done, fail) => (waiting.push([work, given, done, fail]), next())),
      end: () => all.forEach((one) => one.end()),
    };
  }

  // ---- The archive ----

  /** The texts in a zip, by their names. Archives with pictures can be larger than the memory of a phone, so only a list is read. */
  async function openZip(blob) {
    const tail = new DataView(await bytesOf(blob.slice(Math.max(0, blob.size - 66000))));
    let end = tail.byteLength - 22;
    while (end >= 0 && tail.getUint32(end, true) !== 0x06054b50) end--;
    if (end < 0) throw new Error("this is not a .zip file");
    const large = (view, at) => view.getUint32(at, true) + view.getUint32(at + 4, true) * 2 ** 32;
    let size = tail.getUint32(end + 12, true);
    let start = tail.getUint32(end + 16, true);
    if (end >= 20 && tail.getUint32(end - 20, true) === 0x07064b50) {
      const at = large(tail, end - 12);
      const more = new DataView(await bytesOf(blob.slice(at, at + 56)));
      size = large(more, 40);
      start = large(more, 48);
    }
    const list = new DataView(await bytesOf(blob.slice(start, start + size)));
    const files = new Map();
    for (let at = 0; at + 46 <= list.byteLength && list.getUint32(at, true) === 0x02014b50; ) {
      const [name, extra, comment] = [28, 30, 32].map((o) => list.getUint16(at + o, true));
      const path = new TextDecoder().decode(new Uint8Array(list.buffer, at + 46, name));
      if (/\.json$/.test(path)) {
        files.set(path, { packed: list.getUint16(at + 10, true) !== 0, size: list.getUint32(at + 20, true), whole: list.getUint32(at + 24, true), at: list.getUint32(at + 42, true), head: 30 + name + 64 });
      }
      at += 46 + name + extra + comment;
    }
    // Somebody has packed the folder, and not what is in it.
    const [, folder = ""] = [...files.keys()].map((path) => /^([^/]+\/)index\.json$/.exec(path)).find(Boolean) || [];
    if (files.has("index.json") || !folder) return files;
    return new Map([...files].filter(([path]) => path.startsWith(folder)).map(([path, file]) => [path.slice(folder.length), file]));
  }

  // ---- The files ----

  /** Packed blocks, several in one file. What has more than 64 KB takes a browser several times as long to read. */
  class Files {
    constructor(name, emit, size = 60000) {
      Object.assign(this, { name, emit, size, count: 0, parts: [], length: 0, index: [] });
    }

    async add(first, packed) {
      if (this.length && this.length + packed.length > this.size) await this.close();
      const place = [this.count, this.length, packed.length];
      this.index.push(first === null ? place : [first, ...place]);
      this.parts.push(packed);
      this.length += packed.length;
    }

    async close() {
      if (!this.length) return;
      const whole = new Uint8Array(this.length);
      let at = 0;
      for (const part of this.parts) whole.set(part, at), (at += part.length);
      Object.assign(this, { count: this.count + 1, parts: [], length: 0 });
      await this.emit(this.name + (this.count - 1), whole);
    }
  }

  let reader = null;
  /** The text in a block of a dictionary. The page has a program of its own for these, as they are small and many. */
  async function inflate(block) {
    reader = reader || ready().then(([program]) => hands(program));
    return (await reader).unpack(block);
  }

  /** The blocks that a worker has packed: COUNT, for each the size of it and of its first key, all keys, all blocks. */
  function unpack(packed) {
    const view = new DataView(packed.buffer, packed.byteOffset);
    const sizes = Array.from({ length: view.getUint32(0, true) }, (_, i) => [view.getUint32(4 + i * 8, true), view.getUint32(8 + i * 8, true)]);
    let key = 4 + sizes.length * 8;
    let at = sizes.reduce((sum, [, size]) => sum + size, key);
    return sizes.map(([size, first]) => [new TextDecoder().decode(packed.subarray(key, (key += first))), packed.subarray(at, (at += size))]);
  }

  /** Two numbers for a text, which give its places in a Bloom filter. */
  function hash(key) {
    let a = 0x811c9dc5;
    let b = 0x9747b28c;
    for (let i = 0; i < key.length; i++) {
      const unit = key.charCodeAt(i);
      a = Math.imul(a ^ unit, 0x01000193);
      b = Math.imul(b ^ unit, 0x5bd1e995);
    }
    return [(a ^ (a >>> 15)) >>> 0, ((b ^ (b >>> 13)) | 1) >>> 0];
  }

  // ---- A dictionary ----

  /** Which language the words are of. Most dictionaries for Japanese do not say it. */
  const LANGUAGES = [["ja", /^(ja|jpn)/], ["zh", /^(zh|zho|chi|cmn|yue)/], ["en", /^(en|eng|simple)/], ["fr", /^(fr|fra|fre)/], ["de", /^(de|deu|ger)/], ["es", /^(es|spa)/]];
  const languageOf = (said) => {
    const code = String(said || "").toLowerCase();
    return (LANGUAGES.find(([, known]) => known.test(code)) || [code])[0];
  };

  /** The name without its edition, date and remarks. */
  const short = (title) => title.replace(/^JMdict \((?!English)(\w+)\).*/, "JMdict $1").replace(/^wty-simple-simple$/, "Wiktionary simple English").replace(/^(?:kty|wty)-([a-z]+)-([a-z]+)$/, "Wiktionary $1-$2").replace(/\s*[[(].*$/, "").replace(/(v\d+[.\d]*)?[㋕]|\s*Freq$|\s*第.版$/g, "").trim() || title;

  /**
   * Reads the archive in `blob` and gives every file of the small dictionary to `emit(name, bytes)`. Returns its
   * index. `say(share)` hears how far it is, from 0 to 1.
   */
  async function convert(blob, emit, say = () => {}) {
    const files = await openZip(blob);
    if (!files.has("index.json")) throw new Error("this .zip is not a Yomitan dictionary");
    const banks = (kind) => [...files.keys()].filter((n) => new RegExp(`^${kind}_bank_\\d+\\.json$`).test(n)).sort((a, b) => a.match(/\d+/)[0] - b.match(/\d+/)[0]).map((n) => files.get(n));
    const terms = banks("term");
    const all = terms.length ? terms : banks("term_meta");
    const none = "it has no words, only kanji or something else that the TV does not show";
    if (!all.length) throw new Error(none);
    let bytes = 0;
    const count = async (name, data) => {
      bytes += data.length;
      await emit(name, data);
    };
    const own = await team(all.length);
    try {
      const about = JSON.parse(await own.ask("read", blob, files.get("index.json")));
      const [guess, lists] = (await own.ask("look", blob, all[0])).split(",");
      const of = languageOf(about.sourceLanguage) || guess;
      let kind = KINDS[{ freq: about.frequencyMode === "occurrence-based" ? "occurrences" : "frequency", pitch: "pitch" }[lists]];
      if (terms.length) kind = of === "zh" ? KINDS.chinese : of !== "ja" ? KINDS.foreign : /JMnedict/i.test(about.title) ? KINDS.names : KINDS.words;
      if (kind === undefined) throw new Error(none);

      // The lines and the entries are two jobs. The parts are taken in their order, whichever worker is done first.
      const [lines, entries] = own.all;
      const two = kind <= KINDS.chinese && entries;
      const taken = all.map((bank) => own.ask("part", blob, bank, kind));
      taken.forEach((part) => part.catch(() => {}));
      const given = [];
      for (let i = 0; i < taken.length; i++) {
        const [tables, sorted, said] = await taken[i];
        taken[i] = null;
        if (two) given.push(entries.take(kind, ENTRIES, tables.slice(), null, said));
        given.push(two ? lines.take(kind, LINES, tables, sorted) : lines.take(kind, ALL, tables, sorted, said));
        given.slice(-2).forEach((take) => take.catch(() => {}));
        say(((i + 1) / taken.length) * 0.75);
      }
      await Promise.all(given);

      const places = {};
      const written = (letter) => (places[letter] = places[letter] || new Files(letter, count));
      const write = async (merger) => {
        const packing = [];
        let saved = Promise.resolve();
        for (;;) {
          const next = await merger.next();
          if (!next.length) break;
          const letter = String.fromCharCode(next[0]);
          const packed = own.ask("pack", next.subarray(4).slice());
          packed.catch(() => {});
          saved = saved.then(async () => {
            for (const [first, block] of unpack(await packed)) await written(letter).add(letter === "d" ? null : first, block);
          });
          saved.catch(() => {});
          // Not more than the workers can do, as all of it is in the memory.
          packing.push(packed);
          if (packing.length > own.all.length) await packing[packing.length - own.all.length];
        }
        await saved;
      };
      await Promise.all([write(lines), two && write(entries)]);
      for (const letter in places) await places[letter].close();
      say(0.95);
      const [known, said] = await lines.finish();
      if (known.length) await count("known", known);
      const made = JSON.parse(said);
      if (!made.words) throw new Error("it is empty");
      for (const letter in places) made[letter] = letter === "d" ? { each: 64, blocks: places.d.index } : places[letter].index;
      if (kind === KINDS.frequency || kind === KINDS.occurrences) made.c = made.c || [];
      // JMdict in other languages does not say it in its index.
      const other = /^JMdict \((Dutch|French|German|Hungarian|Russian|Slovenian|Spanish|Swedish)\)/.exec(about.title);
      if (made.language === "") made.language = languageOf(about.targetLanguage) || "en";
      if (other && made.language) made.language = { Dutch: "nl", French: "fr", German: "de", Hungarian: "hu", Russian: "ru", Slovenian: "sl", Spanish: "es", Swedish: "sv" }[other[1]];
      say(1);
      return { id: short(String(about.title)), title: String(about.title), revision: String(about.revision || ""), of, bytes, ...made };
    } finally {
      own.end();
    }
  }

  /** This script with its program, for another page. */
  const script = () => `globalThis.NuvigoProgram = ${JSON.stringify(globalThis.NuvigoProgram)}; (${converter})();`;

  globalThis.NuvigoConvert = { convert, decode, hash, inflate, script, serve };
})();
