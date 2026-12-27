// What the study tools use and TVs before 2023 do not have. build.mjs puts it in front of study.js, where it runs only
// if it is needed. Each looks itself whether it is there already.
import "core-js/es/array/at";
import "core-js/es/array/flat";
import "core-js/es/array/flat-map";
import "core-js/es/object/from-entries";
import "core-js/es/string/match-all";
import "core-js/es/string/replace-all";
