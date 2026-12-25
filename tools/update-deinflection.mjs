// Rebuilds the rules for word forms in assets/deinflect/ from Yomitan's (GPL-3.0-or-later), one file for each language.
// Usage: node tools/update-deinflection.mjs [yomitan tag]
//
// A rule is [kind, from, to, classes before, classes after], and some have [.., from, to] for a second place:
//   s   the end of the word         w   the whole word         p   its beginning
//   c   the end, and the beginning (gemacht: machen)           i   the end, and the first such letters before it (cuento: contar)
// `particles` are the words that a verb can have further on in the sentence (geht … aus: ausgehen, pick … up: pick up).
import {mkdtemp, mkdir, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, dirname} from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';

const LANGUAGES = {ja: 'japanese', de: 'german', en: 'english', es: 'spanish', fr: 'french'};
const get = async (url) => {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${response.status} ${url}`);
    return response;
};
const tag = process.argv[2] ??
    (await (await get('https://api.github.com/repos/yomidevs/yomitan/releases/latest')).json()).tag_name;
const folder = await mkdtemp(join(tmpdir(), 'deinflection-'));
const target = join(dirname(fileURLToPath(import.meta.url)), '../assets/deinflect');
await writeFile(join(folder, 'package.json'), '{"type":"module"}');
const load = async (file) => {
    await mkdir(join(folder, dirname(file)), {recursive: true});
    await writeFile(join(folder, file), await (await get(`https://raw.githubusercontent.com/yomidevs/yomitan/${tag}/ext/js/language/${file}`)).text());
    return pathToFileURL(join(folder, file));
};
await load('language-transforms.js');

/** Rules that are written as code are read by what they do to a word. */
function other(rule, source, extra) {
    const tail = [rule.conditionsIn, rule.conditionsOut];
    // German: ^([letters]+) .+ aus$
    const apart = /^\^\(\[[^\]]+\]\+\) \.\+ (\p{L}+)\$$/u.exec(source);
    if (apart) return extra.particles.push(apart[1]), [];
    // German: ^ge([letters]+)t$ and ^(ab|an|…)ge([letters]+)t$
    const around = /^\^(?:\(([^)]*)\))?ge\(\[[^\]]+\]\+\)t\$$/.exec(source);
    if (around) {
        return (around[1]?.split('|') ?? ['']).map((prefix) => {
            const made = rule.deinflect(`${prefix}gemacht`);
            if (!made.startsWith(`${prefix}mach`)) throw new Error(`unexpected: ${source} makes ${made}`);
            return ['c', 't', made.slice(prefix.length + 4), ...tail, `${prefix}ge`, prefix];
        });
    }
    // Spanish: ie([a-z]*)(o|as|a|an)$
    const inside = /^(\p{L}+)\(\[a-z\]\*\)\(([^()]+)\)\$$/u.exec(source);
    if (inside) {
        return inside[2].split('|').map((ending) => {
            const made = /^b(.*)x(.*)$/.exec(rule.deinflect(`b${inside[1]}x${ending}`));
            if (!made) throw new Error(`unexpected: ${source}`);
            return ['i', ending, made[2], ...tail, inside[1], made[1]];
        });
    }
    // English: phrases of a verb and a small word. The program changes the first word of every phrase by itself.
    if (/^\^\\w\*/.test(source)) {
        const between = /\(\?:\(\?!\\b\(([^)]+)\)\\b\)\.\)\+ \(\?:([^)]+)\)$/.exec(source);
        if (between) Object.assign(extra, {between: between[1].split('|'), particles: between[2].split('|')});
        return [];
    }
    // Spanish: "me lavar" is lavarse. Dictionaries have these forms themselves.
    if (source.startsWith('\\b(me|te|se|nos|os)\\s+')) return [];
    throw new Error(`a new kind of rule: ${source}`);
}

for (const [code, name] of Object.entries(LANGUAGES)) {
    const file = `${code}/${name}-transforms.js`;
    const {conditions, transforms} = (await import(await load(file)))[`${name}Transforms`];
    const extra = {particles: [], between: []};
    const rulesOf = (t) => t.rules.flatMap((rule) => {
        const {source} = rule.isInflected;
        const from = source.replace(/^\^/, '').replace(/\$$/, '');
        const kind = {suffix: 's', wholeWord: 'w', prefix: 'p'}[rule.type];
        if (!kind) return other(rule, source, extra);
        if (/[\\^$.|?*+()[\]{}]/.test(from)) throw new Error(`rule is a pattern: ${from}`);
        return [[kind, from, kind === 's' ? rule.deinflected : rule.deinflect(from), rule.conditionsIn, rule.conditionsOut]];
    });
    const out = {
        source: `Yomitan ${tag}, ext/js/language/${file}, Copyright (C) 2024-2026 Yomitan Authors, GPL-3.0-or-later`,
        conditions: Object.entries(conditions).map(([id, c]) => ({id, dictionary: c.isDictionaryForm, sub: c.subConditions ?? []})),
        transforms: Object.entries(transforms).map(([id, t]) => ({id, name: t.name, description: t.description ?? '', rules: rulesOf(t)})),
    };
    if (extra.particles.length) Object.assign(out, extra);
    await writeFile(join(target, `${name}.json`), JSON.stringify(out, null, 0).replaceAll('{"id":', '\n{"id":') + '\n');
    console.log(`${name}: ${out.transforms.length} transforms, ${out.transforms.reduce((n, t) => n + t.rules.length, 0)} rules, ${extra.particles.length} particles`);
}
console.log(`from Yomitan ${tag}`);
