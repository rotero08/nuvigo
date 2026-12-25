// Makes a small dictionary for the TV from a Yomitan archive. It runs wherever the file is: in the browser of a
// phone or a computer that sends it to the TV, on the TV for the free ones that it downloads, and in the checks.
//
// A popup on a TV has to be read from the sofa without scrolling, so a dictionary is shortened to its explanations,
// without examples and remarks. What comes out are files, each made of blocks of sorted lines that are packed with
// deflate. The index says where a block is, so the TV reads one or two small blocks for a word:
//
//   k   by how a word is written or read:  key TAB word|reading|entry|classes|grade TAB ...
//   d   the entries, the usual ones first:  spellings TAB kind|note|meaning TAB ...
//   n   names:         spelling TAB readings|kind TAB ...
//   f   frequency:     spelling TAB reading|number|number for kana TAB ...   and c, the same for common words only
//   p   accents:       spelling TAB reading|positions TAB ...
//   known   a Bloom filter: it says without reading a block that a word does not exist
//
// The index says which language the words are of (`of`). Those of other languages than Japanese have more in k: the
// class of a word is one of LATIN, its grade says how much the dictionary has about it, which is much for usual words,
// and a form that only points to its word is =NUMBER+REST|how. Such a word begins with so many letters of the form and
// ends with the rest, and `how` is a place in the list `hows` of the index: "ging" has =1+ehen|5.
(() => {
  "use strict";
  const CLASSES = { v1: 1, v5: 2, vk: 4, vs: 8, vz: 16, "adj-i": 32 };
  const SMALL = 64; // particles and the like, which the remote passes over
  const COMMON = 30000;
  // What a word is, said shortly. The order decides which ones are shown when there are many.
  const KINDS = [
    ["verb", ["v1", "v1-s", "v5", "vk", "vs-i", "vs-s", "vz", "vn", "vr"]],
    ["adjective", ["adj-i", "adj-ix", "adj-na", "adj-ku", "adj-shiku", "adj-t", "adj-f", "adj-nari"]],
    ["noun", ["n", "adj-no", "n-suf", "n-pref", "vs", "vs-c"]],
    ["adverb", ["adv", "adv-to"]],
    ["pronoun", ["pn"]],
    ["before nouns", ["adj-pn"]],
    ["particle", ["prt"]],
    ["auxiliary", ["aux", "aux-v", "aux-adj", "cop"]],
    ["conjunction", ["conj"]],
    ["exclamation", ["int"]],
    ["counter", ["ctr"]],
    ["number", ["num"]],
    ["suffix", ["suf"]],
    ["prefix", ["pref"]],
    ["phrase", ["exp", "id", "proverb"]],
  ];
  const NOTES = {
    col: "casual", sl: "slang", "net-sl": "net slang", "m-sl": "manga slang", vulg: "vulgar", derog: "insulting", hon: "honorific",
    hum: "humble", pol: "polite", fam: "familiar", chn: "child's word", joc: "joking", fem: "female speech", male: "male speech",
    "on-mim": "sound word", abbr: "short form", dated: "dated", euph: "euphemism", ksb: "Kansai", yoji: "four-kanji word", poet: "poetic",
  };
  // Grammar that JMdict lists as phrases. んだ alone would be a dialect word for "that's right".
  const ENDINGS = new Set(["のだ", "のです", "んだ", "んです"]);
  // The same for dictionaries that do not say what a word is.
  const PARTICLES = new Set("は が を に で と も の へ や か ね よ な さ ぞ ぜ わ から まで より だけ しか って だ です ます た て ば けど のに ので".split(" "));
  const OLD = ["arch", "obs", "rare", "hist", "poet", "dated"];
  const NAMES = {
    surname: "surname", fem: "female name", masc: "male name", given: "given name", place: "place", person: "person",
    station: "station", company: "company", organization: "organization", product: "product", work: "title of a work",
    char: "character", unclass: "name", myth: "myth", group: "group", serv: "service", ship: "ship", obj: "thing",
  };

  // ---- The archive ----

  /** Reads single files of a zip. Archives with pictures can be larger than the memory of a phone. */
  async function openZip(blob) {
    const tail = new DataView(await blob.slice(Math.max(0, blob.size - 66000)).arrayBuffer());
    let end = tail.byteLength - 22;
    while (end >= 0 && tail.getUint32(end, true) !== 0x06054b50) end--;
    if (end < 0) throw new Error("this is not a .zip file");
    let size = tail.getUint32(end + 12, true);
    let start = tail.getUint32(end + 16, true);
    if (end >= 20 && tail.getUint32(end - 20, true) === 0x07064b50) {
      const at = Number(tail.getBigUint64(end - 12, true));
      const large = new DataView(await blob.slice(at, at + 56).arrayBuffer());
      size = Number(large.getBigUint64(40, true));
      start = Number(large.getBigUint64(48, true));
    }
    const list = new DataView(await blob.slice(start, start + size).arrayBuffer());
    const files = new Map();
    for (let at = 0; at + 46 <= list.byteLength && list.getUint32(at, true) === 0x02014b50; ) {
      const [name, extra, comment] = [28, 30, 32].map((o) => list.getUint16(at + o, true));
      const path = new TextDecoder().decode(new Uint8Array(list.buffer, at + 46, name));
      // Pictures and sounds are of no use here.
      if (/^[^/]*\.json$/.test(path)) files.set(path, { how: list.getUint16(at + 10, true), size: list.getUint32(at + 20, true), at: list.getUint32(at + 42, true) });
      at += 46 + name + extra + comment;
    }
    return {
      names: [...files.keys()],
      async json(path) {
        const file = files.get(path);
        const head = new DataView(await blob.slice(file.at, file.at + 30).arrayBuffer());
        const from = file.at + 30 + head.getUint16(26, true) + head.getUint16(28, true);
        const packed = blob.slice(from, from + file.size);
        return JSON.parse(file.how ? await inflate(packed) : await new Response(packed).text());
      },
    };
  }

  // ---- What an entry says ----

  function textOf(node) {
    if (typeof node === "string") return node;
    if (Array.isArray(node)) return node.map(textOf).join("");
    return node && typeof node === "object" ? textOf(node.content ?? "") : "";
  }

  /** Every part of an entry that is marked as `wanted`, for example its list of translations. */
  function parts(node, wanted, out = []) {
    if (Array.isArray(node)) for (const item of node) parts(item, wanted, out);
    else if (node && typeof node === "object") {
      if (node.data?.content === wanted) out.push(node);
      else parts(node.content ?? "", wanted, out);
    }
    return out;
  }

  /** An example in brackets goes when the translation is long without it. */
  function shorten(text) {
    if (text.length > 44) text = text.replace(/\s*\((?:e\.g\.|i\.e\.|esp\.|usu\.|also|incl\.)[^)]*\)/g, "") || text;
    if (text.length > 90) text = text.slice(0, 88).replace(/ [^ ]*$/, "").replace(/[,;]+$/, "") + "…";
    return text.replace(/[\t\n]/g, " ").replaceAll("|", "/");
  }

  function translations(glossary) {
    let out = [];
    for (const wanted of ["glossary", "infoGlossary"]) {
      for (const part of parts(glossary, wanted)) for (const item of [part.content ?? ""].flat()) out.push(textOf(item).trim());
      if (out.length) break;
    }
    if (!out.length && !parts(glossary, "formsTable").length) {
      const [see] = parts(glossary, "references");
      const links = see ? textOf(see).match(/[぀-ヿ㐀-鿿々]+/g) : null;
      out = links ? [`→ ${links[0]}`] : glossary.filter((g) => typeof g === "string");
    }
    return out.filter(Boolean).map(shorten);
  }

  function describe(tags) {
    let kinds = KINDS.filter(([name, members]) => tags.some((t) => members.includes(t) || (name === "verb" && t.startsWith("v5")))).map(([name]) => name);
    if (kinds.includes("verb")) {
      const how = [["vt", "transitive"], ["vi", "intransitive"]].filter(([tag]) => tags.includes(tag));
      kinds[0] = how.length === 1 ? `${how[0][1]} verb` : "verb";
      kinds = kinds.filter((k) => k !== "noun");
    } else if (tags.includes("vs") && kinds.includes("noun")) kinds[kinds.indexOf("noun")] = "noun, する verb";
    if (tags.includes("exp")) kinds = ["phrase"];
    const notes = tags.filter((t) => NOTES[t]).map((t) => NOTES[t]);
    if (tags.includes("arch") || tags.includes("obs")) notes.push("old");
    return `${kinds.slice(0, 2).join(", ")}|${notes.slice(0, 2).join(", ")}`;
  }

  // Dictionaries that explain in Japanese, and all that are not made like JMdict.
  const SKIP = new Set(["ルビG", "ルビ", "用例G", "用例", "言換M", "同意語M", "表外字マーク", "footer", "parent-link", "read-more-link", "series"]);
  const SENSE = new Set(["語義", "語義G"]);
  const EXPLAINS = new Set(["語釈", "definition", "意味", "summary"]);
  const NUMBER = "[①-⑳㉑-㉟❶-❿㊀-㊉㋐-㋾]";
  const BEGINS = new RegExp(`^(?:${NUMBER}\\s*)+`);
  const AFTER = /^(?:\[(?:補説|用法|類語|派生|下接|可能|下接句)|類義語|参考|➜|◆|◇)/;
  const nameOf = (node) => node.data?.name ?? node.data?.pixiv;

  /** The text without examples and without small readings. */
  function plain(node) {
    if (typeof node === "string") return node;
    if (Array.isArray(node)) return node.map(plain).join("");
    if (!node || typeof node !== "object" || node.tag === "rt" || node.tag === "rp") return "";
    if (node.tag === "br") return "\n";
    return SKIP.has(nameOf(node)) ? "" : plain(node.content ?? "");
  }

  function items(node, out = []) {
    if (Array.isArray(node)) for (const item of node) items(item, out);
    else if (node && typeof node === "object") node.tag === "li" ? out.push(node) : items(node.content ?? "", out);
    return out;
  }

  /** The explanations of an entry whose parts have names. A sense is [explanation, what it refers to]. */
  function marked(node, out) {
    if (Array.isArray(node)) for (const item of node) marked(item, out);
    else if (node && typeof node === "object") {
      const name = nameOf(node);
      if (EXPLAINS.has(name)) out[out.length - 1][0] += plain(node);
      else if (name === "参照G") out[out.length - 1][1] ||= plain(node);
      else if (name === "definitions") {
        const found = items(node);
        for (const item of found.length ? found : [node.content].flat().slice(1)) if (plain(item)) out.push([plain(item), ""]);
      } else if (!SKIP.has(name)) {
        if (SENSE.has(name)) out.push(["", ""]);
        marked(node.content ?? "", out);
      }
    }
    return out;
  }

  /** The explanations of an entry that is only text: numbered, with examples in 「」 and remarks at the end. */
  function written(text) {
    const out = [""];
    const lines = text.split("\n");
    for (let i = 0; i < lines.length; i++) {
      let line = lines[i].trim();
      if (AFTER.test(line)) break;
      if (!line || (i === 0 && /【.*】$|^[ぁ-ゖァ-ヺー・‐／ ]+$/.test(line) && lines.length > 1) || /^[「〈（［《]?[^」]*」?〈[^〉]*〉$/.test(line)) continue;
      line = line.replace(/^(?:［[^］]*］|《[^》]*》|\((?:スル|形動[^)]*)\))+\s*/, "");
      if (BEGINS.test(line)) {
        out.push("");
        line = line.replace(BEGINS, "");
      }
      if (!line.startsWith("「") || !out[out.length - 1]) out[out.length - 1] += line;
    }
    // What stands before the first number is about the form of the word.
    return out.length > 1 ? out.slice(1) : out;
  }

  /** The first sentence, and the second one when both are short. */
  function tidy(text) {
    text = text.replace(/\u2009?\([ぁ-ゖァ-ヺー・]+\)\u2009?/g, "").replace(/[△▽▼︿×]/g, "").replace(/\s/g, " ").replaceAll("|", "／").trim();
    text = text.replace(/(?<=[。）])[⇔↔→⇨☞].*$/, "").replace(/(?:「[^」]*[―━][^」]*」[・／]?)+/g, "");
    if (text.startsWith("「") && text.endsWith("」") && text.split("「").length === 2) return "";
    const sentences = text.match(/[^。]+。?[」）〕]*/g) ?? [];
    let out = sentences[0] ?? "";
    if (sentences.length > 1 && out.length + sentences[1].length <= 56) out += sentences[1];
    out = out.trim();
    const most = /[ぁ-ゖ]/.test(out) ? 96 : 160;
    if (out.length > most) {
      const cut = Math.max(out.lastIndexOf("、", most - 2), out.lastIndexOf("）", most - 2), out.lastIndexOf(" ", most - 2));
      out = out.slice(0, cut > 40 ? cut : most - 2).replace(/、+$/, "") + "…";
    }
    return out.split("。").length === 2 ? out.replace(/。$/, "") : out;
  }

  function explanations(glossary) {
    let out = marked(glossary, [["", ""]]).map(([text, see]) => tidy(text) || tidy(see).replaceAll("⇨", "→"));
    const links = glossary.filter((g) => g?.content?.tag === "a");
    // A list of idioms explains nothing.
    if (!out.some(Boolean) && links.length < 2) out = written(glossary.map(plain).join("\n")).map(tidy);
    return [...new Set(out.filter((t) => t && !t.includes("を参照")))];
  }

  // ---- Entries of other languages ----

  const LATIN = { v: 1, n: 2, adj: 4, adv: 8 };
  const TYPES = {
    v: "verb", n: "noun", adj: "adjective", adv: "adverb", name: "name", pron: "pronoun", prep: "preposition", "prep-phrase": "phrase", conj: "conjunction",
    intj: "exclamation", num: "number", phrase: "phrase", prov: "proverb", artic: "article", det: "determiner", ptcl: "particle", postp: "postposition",
    contr: "short form", pref: "prefix", suf: "suffix", char: "letter", symb: "symbol",
  };
  // What the remote passes over. Every line is full of them.
  const TINY = new Set(["artic", "det", "pron", "prep", "postp", "conj", "contr", "ptcl", "symb", "punct"]);
  const TINY_CHINESE = new Set([..."的了吗嗎呢吧啊着著过過地得么麼嘛呀哦啦个個们們和与與在是"]);
  const GENDERS = { masc: "masculine", fem: "feminine", neut: "neuter", "pl-only": "plural" };
  const REMARKS = { inf: "casual", col: "casual", sl: "slang", net: "net slang", vulg: "vulgar", derog: "insulting", offens: "insulting", formal: "formal", ltrry: "literary", poet: "poetic", humor: "joking", euph: "euphemism", child: "child's word" };
  const GONE = ["obs", "arch", "dated", "hist", "rare"];
  const ASIDE = /^(?:tags|preamble|backlink|extra-info|example|details)/;
  const HEAD = new Set(["headword", "alt-pronunciation"]);

  /** The text without examples, grammar and small readings. */
  function bare(node) {
    if (typeof node === "string") return node;
    if (Array.isArray(node)) return node.map(bare).join("");
    if (!node || typeof node !== "object" || node.tag === "rt" || node.tag === "rp") return "";
    if (node.tag === "br") return "\n";
    if (ASIDE.test(node.data?.content ?? "") || HEAD.has(node.data?.cccedict)) return "";
    return bare(node.content ?? "");
  }

  function meanings(glossary) {
    const lists = parts(glossary, "glosses");
    const all = items(lists.length ? lists : glossary);
    const texts = all.length ? all.map(bare) : glossary.map((g) => bare(g?.type === "text" ? g.text : g)).flatMap((t) => t.split("\n"));
    return [...new Set(texts.map((t) => t.replace(/\s+/g, " ").trim()).filter(Boolean))].map((text) => {
      if (text.length > 120) text = text.slice(0, 118).replace(/ [^ ]*$/, "").replace(/[,;:]+$/, "") + "…";
      return text.replaceAll("|", "/");
    });
  }

  // ---- The files ----

  const pack = async (data) => {
    const older = globalThis.NuvigoOlder;
    if (older) return older.deflateRaw(typeof data === "string" ? new TextEncoder().encode(data) : data);
    return new Uint8Array(await new Response(new Blob([data]).stream().pipeThrough(new CompressionStream("deflate-raw"))).arrayBuffer());
  };
  /** The text in a packed blob. TVs before 2024 cannot do that by themselves (tv/older). */
  const inflate = async (packed) => {
    const older = globalThis.NuvigoOlder;
    if (older) return new TextDecoder().decode(older.inflateRaw(new Uint8Array(await new Response(packed).arrayBuffer())));
    return new Response(packed.stream().pipeThrough(new DecompressionStream("deflate-raw"))).text();
  };
  const hiragana = (text) => text.replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));

  /** Packed blocks, several in one file. */
  class Files {
    constructor(name, emit, size = 150000) {
      Object.assign(this, { name, emit, size, count: 0, parts: [], length: 0 });
    }

    async add(text) {
      const packed = await pack(text);
      if (this.length && this.length + packed.length > this.size) await this.close();
      const place = [this.count, this.length, packed.length];
      this.parts.push(packed);
      this.length += packed.length;
      return place;
    }

    async close() {
      if (!this.length) return;
      const whole = new Uint8Array(this.length);
      let at = 0;
      for (const part of this.parts) whole.set(part, at), (at += part.length);
      await this.emit(this.name + this.count, whole);
      Object.assign(this, { count: this.count + 1, parts: [], length: 0 });
    }
  }

  async function sorted(name, lines, emit, raw = 16000) {
    const files = new Files(name, emit);
    const index = [];
    let block = [];
    let size = 0;
    const flush = async () => {
      if (block.length) index.push([block[0].slice(0, block[0].indexOf("\t")), ...(await files.add(block.join("\n")))]);
      block = [];
      size = 0;
    };
    // The order in which JavaScript compares text is the one that the TV searches in.
    for (const key of [...lines.keys()].sort()) {
      const line = `${key}\t${lines.get(key)}`;
      block.push(line);
      if ((size += line.length) >= raw) await flush();
    }
    await flush();
    await files.close();
    return index;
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

  function bloom(keys, count) {
    let size = 1 << 13;
    while (size < count * 12) size *= 2;
    const out = new Uint8Array(size / 8);
    for (const key of keys) {
      const [a, b] = hash(key);
      for (let i = 0; i < 4; i++) {
        const bit = (a + i * b) % size;
        out[bit >> 3] |= 1 << (bit & 7);
      }
    }
    return out;
  }

  const append = (map, key, text) => map.set(key, map.has(key) ? `${map.get(key)}\t${text}` : text);
  const odd = (text) => /[\t\n|]/.test(text);
  const trim = (fields) => fields.join("|").replace(/\|+$/, "");

  // ---- One kind of dictionary after the other ----

  async function words(rows, emit) {
    const texts = new Map(); // what an entry says, and which one it is
    const entries = []; // [its text, how usual it is, its spellings]
    const listed = [];
    const cache = new Map();
    let japanese = 0;
    let tagged = false;

    const keep = (word) => {
      const [expression, reading, , , senses] = word;
      if (odd(expression) || odd(reading)) return;
      const said = [];
      const current = senses.filter((s) => s.text.length && !OLD.some((t) => s.tags.includes(t)));
      for (const sense of (current.length ? current : senses.filter((s) => s.text.length)).slice(0, 8)) {
        if (sense.whole) for (const text of sense.text.slice(0, 8)) said.push(`||${text}`);
        else said.push(`${describe(sense.tags)}|${sense.text.slice(0, 6).join("; ")}`);
      }
      if (!said.length) return;
      const text = said.join("\t");
      let entry = texts.get(text);
      if (entry === undefined) {
        entry = entries.length;
        texts.set(text, entry);
        entries.push([text, -Infinity, []]);
      }
      const own = entries[entry];
      own[1] = Math.max(own[1], word[3]);
      if (own[2].length < 8) own[2].push(reading === expression ? expression : `${expression}/${reading}`);
      listed.push([expression, reading, word[2], word[3], entry]);
    };

    let last = null;
    for await (const [expression, reading = "", tagText, rules, score, glossary] of rows) {
      const tags = (tagText || "").split(" ").filter(Boolean);
      if (!expression || tags.includes("forms")) continue;
      const like = Array.isArray(glossary) ? glossary : [glossary];
      let sense;
      // The rows of one entry often repeat for each of its spellings.
      const key = JSON.stringify(like);
      const known = key.length < 4000 ? cache.get(key) : undefined;
      if (known) sense = known;
      else {
        const jmdict = parts(like, "glossary").length || parts(like, "infoGlossary").length || parts(like, "references").length || parts(like, "formsTable").length;
        const simple = !jmdict && like.every((g) => typeof g === "string") && like.length > 1;
        sense = jmdict || simple ? { text: translations(like) } : { text: explanations(like), whole: true };
        if (sense.text.some((t) => /[ぁ-ゖ]{2}/.test(t) && !/[a-z]{3}/i.test(t))) sense.japanese = true;
        if (key.length < 4000) {
          if (cache.size > 4000) cache.clear();
          cache.set(key, sense);
        }
      }
      if (sense.japanese) japanese++;
      const number = /^\d+$/.test(tags[0] ?? "") ? Number(tags[0]) : 0;
      const said = reading || expression;
      if (!last || last[0] !== expression || last[1] !== said || number <= last.number) {
        if (last) keep(last);
        last = [expression, said, 0, score || 0, []];
      }
      for (const rule of (rules || "").split(" ")) last[2] |= CLASSES[rule] ?? 0;
      last[3] = Math.max(last[3], score || 0);
      if (!last[4].length && tags.some((t) => ["prt", "cop", "aux", "aux-v", "aux-adj"].includes(t))) {
        last[2] |= SMALL;
        tagged = true;
      }
      last.number = number || 1;
      last[4].push({ ...sense, tags });
    }
    if (last) keep(last);
    cache.clear();
    texts.clear();
    if (!listed.length) throw new Error("it has no entries that fit on a TV");

    const explains = tagged ? listed.find((row) => row[0] === "のだ") : null;
    if (explains) {
      for (const row of listed) if (row[0] === "んだ") Object.assign(row, { 2: 0, 3: 0, 4: explains[4] });
      listed.push(["んだ", "んだ", SMALL, 1e7, explains[4]]);
      for (const row of listed) if (row[4] === explains[4] && ENDINGS.has(row[0])) row[2] |= SMALL;
    } else if (!tagged) for (const row of listed) if (PARTICLES.has(row[1])) row[2] |= SMALL;

    const ranked = entries.map((_, i) => i).sort((a, b) => entries[b][1] - entries[a][1] || a - b);
    const number = new Uint32Array(entries.length);
    ranked.forEach((entry, i) => (number[entry] = i));
    const keys = new Map();
    for (const [expression, reading, classes, score, entry] of listed) {
      const grade = score > 1_000_000 ? 3 : score > 0 ? 2 : score > -5000 ? 1 : 0;
      const rest = [number[entry], classes || "", grade];
      append(keys, expression, trim(["", reading === expression ? "" : reading, ...rest]));
      if (reading === expression) continue;
      append(keys, reading, trim([expression, "", ...rest]));
      const simple = hiragana(reading);
      if (simple !== reading && simple !== expression) append(keys, simple, trim([expression, reading, ...rest]));
    }
    const count = listed.length;
    await emit("known", bloom(keys.keys(), keys.size));
    const index = { k: await sorted("k", keys, emit) };
    keys.clear();
    const files = new Files("d", emit);
    index.d = { each: 64, blocks: [] };
    for (let at = 0; at < ranked.length; at += 64) {
      index.d.blocks.push(await files.add(ranked.slice(at, at + 64).map((i) => `${entries[i][2].join(",")}\t${entries[i][0]}`).join("\n")));
    }
    await files.close();
    return { ...index, kind: "words", words: entries.length, language: japanese > count * 0.4 ? "ja" : "en", tagged, rules: listed.some((row) => row[2] & 63) };
  }

  /** The word of a pointer, as said at the top. */
  function pointer(form, word) {
    let same = 0;
    while (same < form.length && form[same] === word[same]) same++;
    return `=${same}+${word.slice(same)}`;
  }

  /** Words of any other language than Japanese. Each entry is one kind of word: "walk" the verb and "walk" the noun. */
  async function foreign(rows, emit, of) {
    const entries = []; // [its text, how much there is about it, the word]
    const keys = new Map();
    const listed = []; // [word, reading, classes, entry]
    const hows = new Map();
    let pointers = 0;
    for await (const [expression, reading = "", tagText, rules, , glossary] of rows) {
      const like = Array.isArray(glossary) ? glossary : [glossary];
      if (!expression || odd(expression) || odd(reading) || !like.length) continue;
      const texts = like.every(Array.isArray) ? [] : meanings(like).slice(0, 8);
      // Entries that only name their word: "gerund of dar combined with lo".
      // In simple English: "The plural form of walk; more than one walk."
      const named = texts.map((text) => /^(.+) of (\S+) combined with (.+)$/.exec(text) ?? /^The ((?:simple |past|present|third-person|plural)[a-z -]*) of ([^\s.;,]+)/.exec(text));
      const points = texts.length ? (named.every(Boolean) ? named.map(([, form, word, rest]) => [word, rest ? `${form} + ${rest}` : form]) : null) : like;
      if (points) {
        const seen = new Set();
        // "mangé" can be other things, but it is hardly ever said for them.
        const participle = ([, how]) => /participle/.test(String([how].flat()[0]));
        for (const [word, how] of [...points.filter(participle), ...points.filter((p) => !participle(p))]) {
          if (typeof word !== "string" || odd(word) || word === expression || seen.has(word)) continue;
          seen.add(word);
          const said = String([how].flat()[0] ?? "").replace(/ only used in .*|^redirected from .*/, "").replace(/\b([a-z]+)\/\1\b/g, "$1");
          if (!hows.has(said)) hows.set(said, hows.size);
          append(keys, expression, `${pointer(expression, word)}|${hows.get(said) || ""}`.replace(/\|$/, ""));
          pointers++;
        }
        continue;
      }
      if (!texts.length) continue;
      const tags = (tagText || "").split(" ").filter(Boolean);
      const types = [...new Set([...tags.filter((t) => TYPES[t]), ...(rules || "").split(" ")])].filter(Boolean);
      const old = tags.some((t) => GONE.includes(t));
      const kind = types.map((t) => TYPES[t]).filter(Boolean)[0] ?? "";
      const gender = kind === "noun" ? Object.keys(GENDERS).filter((t) => tags.includes(t)).map((t) => GENDERS[t]).join("/") : "";
      const notes = [...new Set([...(old ? ["old"] : []), ...tags.map((t) => REMARKS[t]).filter(Boolean)])].slice(0, 2).join(", ");
      const first = `${[kind, gender].filter(Boolean).join(", ")}|${notes}|`;
      let classes = types.reduce((sum, t) => sum | (LATIN[t] ?? 0), 0);
      if (types.some((t) => TINY.has(t)) || (of === "zh" && TINY_CHINESE.has(expression))) classes |= SMALL;
      // What a dictionary has much to say about is a usual word.
      let size = JSON.stringify(like).length / (old ? 4 : 1);
      // In Chinese a syllable without a tone is the usual particle: 了 is le before it is liǎo.
      if (of === "zh") size = meanings(like).length * 100 * (expression.length > 1 || /[āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ]/.test(reading) ? 1 : 4);
      listed.push([expression, reading === expression ? "" : reading, classes, entries.length]);
      entries.push([texts.map((text, i) => (i ? `||${text}` : first + text)).join("\t"), size, expression]);
    }
    if (!listed.length) throw new Error("it has no entries that fit on a TV");
    const ranked = entries.map((_, i) => i).sort((a, b) => entries[b][1] - entries[a][1] || a - b);
    const number = new Uint32Array(entries.length);
    ranked.forEach((entry, i) => (number[entry] = i));
    const own = new Map();
    for (const [expression, reading, classes, entry] of listed) append(own, expression, trim(["", reading, number[entry], classes || "", Math.max(1, Math.round(entries[entry][1] / 50))]));
    // Simplified and traditional characters are two ways to write a word, and not a form of it.
    if (of === "zh") {
      const simple = String(hows.get("Simplified-Chinese"));
      for (const [form, line] of [...keys]) {
        const all = line.split("\t").map((item) => /^=(\d+)\+([^|]*)\|?(\d*)$/.exec(item));
        const best = all.filter((m) => (m[3] || "0") === simple);
        const items = new Set((best.length ? best : all).flatMap((m) => own.get(form.slice(0, Number(m[1])) + m[2])?.split("\t") ?? []));
        if (own.has(form) || !items.size) keys.delete(form);
        else keys.set(form, [...items].slice(0, 6).join("\t"));
      }
    }
    for (const [expression, items] of own) append(keys, expression, items);
    own.clear();
    await emit("known", bloom(keys.keys(), keys.size));
    const index = { k: await sorted("k", keys, emit), hows: [...hows.keys()] };
    keys.clear();
    const files = new Files("d", emit);
    index.d = { each: 64, blocks: [] };
    for (let at = 0; at < ranked.length; at += 64) {
      index.d.blocks.push(await files.add(ranked.slice(at, at + 64).map((i) => `${entries[i][2]}\t${entries[i][0]}`).join("\n")));
    }
    await files.close();
    return { ...index, kind: "words", words: entries.length, forms: pointers, language: "", tagged: false, rules: listed.some((row) => row[2] & 63) };
  }

  /** Which language the words are of. Most dictionaries for Japanese do not say it. */
  const LANGUAGES = [["ja", /^(ja|jpn)/], ["zh", /^(zh|zho|chi|cmn|yue)/], ["en", /^(en|eng|simple)/], ["fr", /^(fr|fra|fre)/], ["de", /^(de|deu|ger)/], ["es", /^(es|spa)/]];
  function languageOf(about, rows) {
    const code = String(about.sourceLanguage ?? "").toLowerCase();
    if (code) return LANGUAGES.find(([, known]) => known.test(code))?.[0] ?? code;
    const some = rows.slice(0, 2000).map((row) => `${row[0]}${typeof row[1] === "string" ? row[1] : ""}${row[2]?.reading ?? ""}`);
    if (some.some((text) => /[ぁ-ゖァ-ヺ]/.test(text))) return "ja";
    if (some.some((text) => /[㐀-鿿]/.test(text) && /[āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜü]|[a-z][1-5]\b/i.test(text))) return "zh";
    // A list of words in letters can be for any language.
    return some.some((text) => /[㐀-鿿]/.test(text)) ? "ja" : "";
  }

  async function names(rows, emit) {
    const lines = new Map();
    for await (const [expression, , tags, , , glossary] of rows) {
      if (odd(expression)) continue;
      const kind = (tags || "").split(" ").find((t) => NAMES[t]);
      const line = `${glossary.map(textOf).slice(0, 3).join(", ")}|${NAMES[kind] ?? "name"}`.replace(/[\t\n]/g, " ");
      const known = lines.get(expression)?.split("\t") ?? [];
      if (known.length < 3 && !known.includes(line)) append(lines, expression, line);
    }
    await emit("known", bloom(lines.keys(), lines.size));
    return { n: await sorted("n", lines, emit), kind: "names", words: lines.size, language: "names" };
  }

  async function frequency(rows, emit, { highest }) {
    // By word and reading: the number for it, and the one for writing it in kana (marked ㋕).
    const all = new Map();
    for await (const [expression, mode, data] of rows) {
      if (mode !== "freq" || odd(expression)) continue;
      const wrapped = data !== null && typeof data === "object";
      const value = wrapped && data.frequency !== undefined ? data.frequency : data;
      const shown = String(typeof value === "object" ? (value.displayValue ?? value.value) : value);
      const number = Number(typeof value === "object" ? value.value : typeof value === "string" ? value.match(/\d+/)?.[0] : value);
      if (!Number.isFinite(number)) continue;
      const key = `${expression}\t${(wrapped && hiragana(data.reading ?? "")) || hiragana(expression)}`;
      const slot = all.get(key) ?? all.set(key, [0, 0]).get(key);
      const kana = shown.includes("㋕") ? 1 : 0;
      if (!slot[kana] || (highest ? number > slot[kana] : number < slot[kana])) slot[kana] = Math.trunc(number);
    }
    const lines = new Map();
    const common = new Map();
    const usual = highest ? [] : [...all].filter(([, [a, b]]) => Math.min(a || Infinity, b || Infinity) <= COMMON);
    for (const [target, from] of [[lines, all], [common, usual]]) {
      for (const [key, [a, b]] of from) {
        const [expression, reading] = key.split("\t");
        append(target, expression, trim([reading === expression ? "" : reading, a || "", b || ""]));
      }
    }
    const count = all.size;
    all.clear();
    return { f: await sorted("f", lines, emit), c: await sorted("c", common, emit, 1e9), kind: "frequency", words: count, highest };
  }

  async function pitch(rows, emit) {
    const lines = new Map();
    const seen = new Map();
    for await (const [expression, mode, data] of rows) {
      if (mode !== "pitch" || odd(expression)) continue;
      const reading = hiragana(data.reading || expression);
      const key = `${expression}\t${reading}`;
      const found = seen.get(key) ?? seen.set(key, []).get(key);
      for (const { position } of data.pitches ?? []) if (Number.isInteger(position) && !found.includes(position) && found.length < 2) found.push(position);
    }
    for (const [key, found] of seen) {
      const [expression, reading] = key.split("\t");
      if (found.length) append(lines, expression, `${reading === expression ? "" : reading}|${found.join(" ")}`);
    }
    return { p: await sorted("p", lines, emit), kind: "pitch", words: lines.size };
  }

  /** The name without its edition, date and remarks. */
  const short = (title) => title.replace(/^JMdict \((?!English)(\w+)\).*/, "JMdict $1").replace(/^wty-simple-simple$/, "Wiktionary simple English").replace(/^(?:kty|wty)-([a-z]+)-([a-z]+)$/, "Wiktionary $1-$2").replace(/\s*[[(].*$/, "").replace(/(v\d+[.\d]*)?[㋕]|\s*Freq$|\s*第.版$/g, "").trim() || title;

  /**
   * Reads the archive in `blob` and gives every file of the small dictionary to `emit(name, bytes)`. Returns its
   * index. `say(share)` hears how far it is, from 0 to 1.
   */
  async function convert(blob, emit, say = () => {}) {
    const zip = await openZip(blob);
    if (!zip.names.includes("index.json")) throw new Error("this .zip is not a Yomitan dictionary");
    const about = await zip.json("index.json");
    const banks = (kind) => zip.names.filter((n) => new RegExp(`^${kind}_bank_\\d+\\.json$`).test(n)).sort((a, b) => a.match(/\d+/)[0] - b.match(/\d+/)[0]);
    let bytes = 0;
    const count = async (name, data) => {
      bytes += data.length;
      await emit(name, data);
    };
    async function* rows(kind) {
      const all = banks(kind);
      for (let i = 0; i < all.length; i++) {
        say((i / all.length) * 0.75);
        yield* await zip.json(all[i]);
      }
      say(0.8);
    }
    let made;
    const some = banks("term")[0] ?? banks("term_meta")[0];
    const of = some ? languageOf(about, await zip.json(some)) : "ja";
    if (banks("term").length && of !== "ja") {
      made = await foreign(rows("term"), count, of);
      const code = String(about.targetLanguage ?? "").toLowerCase();
      made.language = LANGUAGES.find(([, known]) => known.test(code))?.[0] ?? (code || "en");
    } else if (banks("term").length) made = await (/JMnedict/i.test(about.title) ? names : words)(rows("term"), count);
    else if (banks("term_meta").length) {
      const [first] = await zip.json(banks("term_meta")[0]);
      if (first?.[1] === "pitch") made = await pitch(rows("term_meta"), count);
      else if (first?.[1] === "freq") made = await frequency(rows("term_meta"), count, { highest: about.frequencyMode === "occurrence-based" });
    }
    if (!made) throw new Error("it has no words, only kanji or something else that the TV does not show");
    if (!made.words) throw new Error("it is empty");
    say(1);
    // JMdict in other languages does not say it in its index.
    const other = /^JMdict \((Dutch|French|German|Hungarian|Russian|Slovenian|Spanish|Swedish)\)/.exec(about.title)?.[1];
    if (other && made.language) made.language = { Dutch: "nl", French: "fr", German: "de", Hungarian: "hu", Russian: "ru", Slovenian: "sl", Spanish: "es", Swedish: "sv" }[other];
    return { id: short(String(about.title)), title: String(about.title), revision: String(about.revision ?? ""), of, bytes, ...made };
  }

  globalThis.NuvigoConvert = { convert, hash, inflate, short };
})();
