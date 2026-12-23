// Rebuilds assets/deinflect/japanese.json from Yomitan's rules (GPL-3.0-or-later).
// Usage: node tools/update-deinflection.mjs [yomitan tag]
import {mkdtemp, mkdir, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, dirname} from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';

const get = async (url) => {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${response.status} ${url}`);
    return response;
};
const tag = process.argv[2] ??
    (await (await get('https://api.github.com/repos/yomidevs/yomitan/releases/latest')).json()).tag_name;
const folder = await mkdtemp(join(tmpdir(), 'deinflection-'));
await writeFile(join(folder, 'package.json'), '{"type":"module"}');
for (const file of ['ext/js/language/ja/japanese-transforms.js', 'ext/js/language/language-transforms.js']) {
    await mkdir(join(folder, dirname(file)), {recursive: true});
    await writeFile(join(folder, file), await (await get(`https://raw.githubusercontent.com/yomidevs/yomitan/${tag}/${file}`)).text());
}
const {japaneseTransforms: {conditions, transforms}} =
    await import(pathToFileURL(join(folder, 'ext/js/language/ja/japanese-transforms.js')));

const out = {
    source: `Yomitan ${tag}, ext/js/language/ja/japanese-transforms.js, Copyright (C) 2024-2026 Yomitan Authors, GPL-3.0-or-later`,
    conditions: Object.entries(conditions).map(([id, c]) => ({id, dictionary: c.isDictionaryForm, sub: c.subConditions ?? []})),
    transforms: Object.entries(transforms).map(([id, t]) => ({
        id,
        name: t.name,
        description: t.description ?? '',
        rules: t.rules.map((rule) => {
            const from = rule.isInflected.source.replace(/^\^/, '').replace(/\$$/, '');
            if (!['suffix', 'wholeWord'].includes(rule.type)) throw new Error(`new rule type ${rule.type}`);
            if (/[\\^$.|?*+()[\]{}]/.test(from)) throw new Error(`rule is a pattern: ${from}`);
            return [rule.type === 'suffix' ? 's' : 'w', from, rule.type === 'suffix' ? rule.deinflected : rule.deinflect(from),
                rule.conditionsIn, rule.conditionsOut];
        }),
    })),
};
const target = join(dirname(fileURLToPath(import.meta.url)), '../assets/deinflect/japanese.json');
await writeFile(target, JSON.stringify(out, null, 0).replaceAll('{"id":', '\n{"id":') + '\n');
console.log(`${out.transforms.length} transforms, ${out.transforms.reduce((n, t) => n + t.rules.length, 0)} rules from Yomitan ${tag}`);
