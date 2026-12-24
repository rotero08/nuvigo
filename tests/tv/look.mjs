// Opens the TV version in a stand-in for the TV and leaves it open, to look around.
//   node tests/tv/look.mjs [FOLDER]            opens it, with a video that has Japanese subtitles
//   node tests/tv/look.mjs --js 'EXPRESSION'   in a second terminal: runs code in it
//   node tests/tv/look.mjs --keys 'up right ok' --picture NAME
// After device.mjs these two go to the real TV instead.
import { Tv, sleep } from "./tv.mjs";
import { CHROMIUM, PICTURES, files, play, unpacked } from "./video.mjs";

const given = process.argv.slice(2);
const after = (name) => given[given.indexOf(name) + 1];
if (given.some((g) => g.startsWith("--"))) {
  const tv = await Tv.join(PICTURES);
  for (const key of given.includes("--keys") ? after("--keys").split(" ") : []) {
    const [name, held] = key.split("*");
    await tv.key(name, Number(held ?? 0));
    await sleep(120);
  }
  if (given.includes("--js")) console.log(JSON.stringify(await tv.js(after("--js")), null, 1));
  if (given.includes("--picture")) console.log(await tv.picture(after("--picture")));
  process.exit(0);
}
const tv = await Tv.open({ folder: given[0] ?? (await unpacked()), chromium: CHROMIUM, files, pictures: PICTURES });
process.on("SIGTERM", () => tv.close().then(() => process.exit(0)));
process.on("SIGINT", () => tv.close().then(() => process.exit(0)));
await play(tv, { subtitles: process.env.SUBTITLES }).catch((error) => console.log(error.message));
console.log("open");
for (let seen = 0; ; await sleep(500)) for (; seen < tv.problems.length; seen++) console.log(tv.problems[seen].slice(0, 400));
