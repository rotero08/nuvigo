// Makes study.js run on older TVs: node tv/older/build.mjs NUVIO STUDY, with the esbuild, pako and core-js of Nuvio.
// Its words need Chromium 64, for what they look for in texts, so sets with webOS 5 or Tizen 5.5, from 2020 on.
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const [nuvio, folder] = process.argv.slice(2).map((p) => path.resolve(p));
const { buildSync, transformSync } = createRequire(path.join(nuvio, "package.json"))("esbuild");
const target = "chrome64";
const SELF = "self.globalThis || (self.globalThis = self);\n";

const { outputFiles } = buildSync({
  stdin: { contents: readFileSync(new URL("runtime.js", import.meta.url), "utf8"), resolveDir: nuvio },
  bundle: true, minify: true, write: false, format: "iife", target, legalComments: "none",
});
const older = `(globalThis.NuvigoTV ??= {}).older = (() => {
  try {
    new DecompressionStream("deflate-raw");
    return "";
  } catch (_) {
    return ${JSON.stringify(SELF + outputFiles[0].text)};
  }
})();
if (NuvigoTV.older) (0, eval)(NuvigoTV.older);
`;
const file = path.join(folder, "study.js");
const all = older + readFileSync(file, "utf8");
// The worker gets its script as a text, which has to be made older, too.
const lower = (code) => transformSync(code, { target, charset: "utf8" }).code;
const CONVERTER = /"converter": ("(?:[^"\\]|\\.)*")/;
if (!CONVERTER.test(all)) throw new Error("study.js has no converter");
const whole = all.replace(CONVERTER, (_, text) => `"converter": ${JSON.stringify(lower(JSON.parse(text)))}`);
writeFileSync(file, `${SELF}${lower(`(() => {\n${whole}\n})();`)}`);
const css = path.join(folder, "study.css");
const styles = transformSync(readFileSync(css, "utf8"), { loader: "css", target, charset: "utf8" }).code;
// esbuild takes it apart only when it has a single value.
if (/\binset:/.test(styles)) throw new Error("study.css: older TVs know top, right, bottom and left, but not inset");
writeFileSync(css, styles);
