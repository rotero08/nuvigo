// Small Yomitan dictionaries for the checks, with what the subtitles of the test video need. The English one has
// entries of JMdict (words.json), which is the property of the Electronic Dictionary Research and Development Group
// and used under its licence: https://www.edrdg.org/edrdg/licence.html. Everything else is made up.
import { readFileSync } from "node:fs";
import { crc32, deflateRawSync } from "node:zlib";

function zip(files) {
  const parts = [];
  const list = [];
  let at = 0;
  for (const [name, content] of Object.entries(files)) {
    const [path, raw] = [Buffer.from(name), Buffer.from(typeof content === "string" ? content : JSON.stringify(content))];
    const data = deflateRawSync(raw);
    const about = Buffer.alloc(26);
    [[20, 0], [0x0800, 2], [8, 4]].forEach(([value, to]) => about.writeUInt16LE(value, to));
    [[crc32(raw), 10], [data.length, 14], [raw.length, 18]].forEach(([value, to]) => about.writeUInt32LE(value, to));
    about.writeUInt16LE(path.length, 22);
    const [head, entry] = [Buffer.from("PK\x03\x04"), Buffer.alloc(46)];
    entry.write("PK\x01\x02", "latin1");
    entry.writeUInt16LE(20, 4);
    about.copy(entry, 6);
    entry.writeUInt32LE(at, 42);
    parts.push(head, about, path, data);
    list.push(entry, path);
    at += 30 + path.length + data.length;
  }
  const directory = Buffer.concat(list);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(Object.keys(files).length, 8);
  end.writeUInt16LE(Object.keys(files).length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, directory, end]);
}

const node = (tag, content, data) => ({ tag, content, ...(data ? { data } : {}) });
const jmdict = JSON.parse(readFileSync(new URL("words.json", import.meta.url), "utf8")).map(([word, reading, tags, rules, score, meanings], i) => [
  word, reading, tags, rules, score,
  [{ type: "structured-content", content: [node("ul", meanings.map((m) => node("li", m)), { content: "glossary" }), node("div", "an example that is left out", { content: "example-sentence" })] }],
  i, "",
]);

const explains = (word, reading, ...senses) => [word, reading, "", "", 0, [{ type: "structured-content", content: senses.map((text) => node("div", [node("span", text, { name: "語釈" }), node("span", "「見本の文」", { name: "用例G" })], { name: "語義" })) }], 0, ""];
const japanese = [
  explains("困る", "こまる", "どうしたらよいか分からず、苦しい気持ちになる", "物やお金がなくて、苦しむ"),
  explains("人", "ひと", "人間", "ほかの者"),
  explains("見る", "みる", "目で知る"),
  explains("助ける", "たすける", "力をかして、苦しみや危険からのがれさせる"),
  explains("剣", "けん", "両側に刃のある刀"),
  explains("形見", "かたみ", "死んだ人や別れた人を思い出す品物"),
  // It has no 存分に, 持って来る and 上がる, but shorter words that these begin with.
  explains("存分", "ぞんぶん", "思いのままであること"),
  explains("持つ", "もつ", "手に取る"),
  explains("上", "うえ", "高いところ"),
  explains("一緒", "いっしょ", "一つになること"),
  explains("一緒に", "いっしょに", "ともに"),
];

const often = (word, reading, value, kana) => [[word, "freq", reading ? { reading, frequency: { value, displayValue: String(value) } } : value], ...(kana ? [[word, "freq", { reading, frequency: { value: kana, displayValue: `${kana}㋕` } }]] : [])];
const everyday = [
  often("困る", "こまる", 400), often("人", "ひと", 20), often("見る", "みる", 30), often("助ける", "たすける", 600), often("成る", "なる", 3000, 8), often("為る", "なる", 9000, 8),
  often("剣", "けん", 2500), often("俺", "おれ", 60), often("お父さん", "おとうさん", 300), often("父さん", "とうさん", 700), often("形見", "かたみ", 9000), often("御前", "おまえ", 20000, 90), often("お前", "おまえ", 80, 90),
  often("昨日", "きのう", 350), often("何処", "どこ", 8000, 100), often("行く", "いく", 40), often("言う", "いう", 10), often("事", "こと", 200, 5), often("食べる", "たべる", 250), often("魔王", "まおう", 5000),
  often("倒す", "たおす", 1500), often("国", "くに", 300), often("帰る", "かえる", 200), often("凄い", "すごい", 2000, 90), often("初めて", "はじめて", 400), often("放課後", "ほうかご", 3500), often("一寸", "ちょっと", 9000, 60),
  often("前", "まえ", 90), often("学校", "がっこう", 300), often("を", "", 3), often("は", "", 2), often("の", "", 1), often("に", "", 4), often("と", "", 5), often("この", "", 20), often("そんな", "", 90), often("こんな", "", 95),
].flat();
const accent = (word, reading, ...positions) => [word, "pitch", { reading, pitches: positions.map((position) => ({ position })) }];

const make = (id, title, banks) => ({ id, zip: zip({ "index.json": { title, format: 3, revision: "1" }, ...banks, "styles.css": "", "pictures/one.svg": "<svg/>" }) });
const half = Math.ceil(jmdict.length / 2);

export const DICTIONARIES = [
  make("JMdict", "JMdict [2026-12-24]", { "term_bank_1.json": jmdict.slice(0, half), "term_bank_2.json": jmdict.slice(half) }),
  make("見本国語辞典", "見本国語辞典　第八版 (made up)", { "term_bank_1.json": japanese }),
  make("JMnedict", "JMnedict [2026-12-24]", { "term_bank_1.json": [["涼宮", "すずみや", "surname", "", 0, ["Suzumiya"], 0, ""]] }),
  make("Everyday", "Everyday Freq", { "term_meta_bank_1.json": everyday }),
  make("Novels", "Novels", { "term_meta_bank_1.json": [often("困る", "", 512), often("人", "", 15)].flat() }),
  make("Accents", "Accents", { "term_meta_bank_1.json": [accent("困る", "こまる", 2), accent("人", "ひと", 0)] }),
  make("Accents B", "Accents B", { "term_meta_bank_1.json": [accent("困る", "こまる", 1, 2, 0)] }),
];

// ---- Other languages, made like those of Wiktionary ----

const said = (...texts) => [{ type: "structured-content", content: [{ tag: "div", data: { content: "preamble" }, content: "from somewhere" }, { tag: "ol", data: { content: "glosses" }, lang: "en", content: texts.map((text) => ({ tag: "li", content: [{ tag: "div", content: [text] }] })) }] }];
const word = (text, tags, ...texts) => [text, "", tags, /^(n|v|adj)\b/.exec(tags)?.[0] ?? "", 0, said(...texts), 0, ""];
const form = (text, of, how) => [text, "", "non-lemma", "", 0, [[of, [how]]], 0, ""];
const wiktionary = (id, of, to, rows) => ({ id, zip: zip({ "index.json": { title: `wty-${of}-${to}`, format: 3, revision: "1", sourceLanguage: of, targetLanguage: to }, "term_bank_1.json": rows }) });
export const OTHERS = [
  wiktionary("Wiktionary de-en", "de", "en", [
    word("gehen", "v", "to go, to walk", "to leave"), word("ausgehen", "v", "to go out"), word("Haus", "n neut", "house"), word("er", "pron", "he"), word("mit", "prep", "with"),
    word("Freund", "n masc", "friend"), word("aus", "prep", "out of"), word("gestern", "adv", "yesterday"), word("sehen", "v", "to see"), word("das", "artic", "the"),
    form("ging aus", "ausgehen", "first/third-person singular indicative preterite"), form("ging", "gehen", "first/third-person singular indicative preterite"), form("Häuser", "Haus", "nominative plural"), form("Freunden", "Freund", "dative plural"), form("sah", "sehen", "preterite"),
  ]),
  { id: "CC-CEDICT", zip: zip({ "index.json": { title: "CC-CEDICT [2026-12-24]", format: 3, revision: "1", sourceLanguage: "zh", targetLanguage: "en" }, "term_bank_1.json": [["我们", "wǒmen", "we", "us"], ["在", "zài", "at"], ["学习", "xuéxí", "to learn", "to study"], ["学", "xué", "to study"], ["中文", "Zhōngwén", "Chinese language"], ["了", "liǎo", "to finish"], ["了", "le", "completed action marker"]].map(([text, reading, ...texts]) => [text, reading, "", "", 0, said(...texts), 0, ""]) }) },
];
