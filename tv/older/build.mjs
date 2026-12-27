// Makes study.js run on older TVs: node tv/older/build.mjs NUVIO STUDY, with the esbuild and core-js of Nuvio.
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
const file = path.join(folder, "study.js");
const all = `if (![].at) {\n${outputFiles[0].text}}\n${readFileSync(file, "utf8")}`;
const lower = (code) => transformSync(code, { target, charset: "utf8" }).code;
// The workers get convert.js alone, so nothing that esbuild adds in front of a script may be missing there.
if (!lower(readFileSync(new URL("../app/convert.js", import.meta.url), "utf8")).startsWith("(function converter()")) throw new Error("convert.js has something that needs help on older TVs");
writeFileSync(file, `${SELF}${lower(`(() => {\n${all}\n})();`)}`);
const css = path.join(folder, "study.css");
const styles = transformSync(readFileSync(css, "utf8"), { loader: "css", target, charset: "utf8" }).code;
// esbuild takes it apart only when it has a single value.
if (/\binset:/.test(styles)) throw new Error("study.css: older TVs know top, right, bottom and left, but not inset");
writeFileSync(css, styles);
