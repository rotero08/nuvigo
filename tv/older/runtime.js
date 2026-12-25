// What the study tools use and TVs before 2024 do not have, for the page and for the worker that makes dictionaries.
// build.mjs puts it into study.js as a text, which runs only where it is needed.
import "core-js/es/array/at";
import "core-js/es/array/flat";
import "core-js/es/array/flat-map";
import "core-js/es/object/from-entries";
import "core-js/es/string/match-all";
import "core-js/es/string/replace-all";
import { deflateRaw, inflateRaw } from "pako";

globalThis.NuvigoOlder = { deflateRaw, inflateRaw };
Blob.prototype.arrayBuffer ??= function () {
  return new Response(this).arrayBuffer();
};
Blob.prototype.text ??= function () {
  return new Response(this).text();
};
