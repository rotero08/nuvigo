// A real Samsung TV in developer mode: starts an app there for debugging, so that look.mjs --js and --keys reach it.
//   node tests/tv/device.mjs IP [APP]
// The TV only talks to the computer that its developer mode names as "Host PC IP".
import { mkdirSync, writeFileSync } from "node:fs";
import { connect } from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { PICTURES } from "./video.mjs";

const word = (text) => Buffer.from(text).readUInt32LE(0);
const NAME = { CNXN: word("CNXN"), OPEN: word("OPEN"), OKAY: word("OKAY"), WRTE: word("WRTE"), CLSE: word("CLSE") };

function packet(command, a, b, text = "") {
  const data = Buffer.from(text);
  const head = Buffer.alloc(24);
  [NAME[command], a, b, data.length, data.reduce((sum, byte) => sum + byte, 0), (NAME[command] ^ 0xffffffff) >>> 0].forEach((n, i) => head.writeUInt32LE(n >>> 0, i * 4));
  return Buffer.concat([head, data]);
}

/** Runs one command of the TV's shell, until its answer matches `enough` or it ends. */
export function shell(ip, command, enough = null, seconds = 20) {
  return new Promise((done, fail) => {
    const socket = connect(26101, ip);
    let kept = Buffer.alloc(0);
    let said = "";
    const end = (error) => {
      clearTimeout(timer);
      socket.destroy();
      if (error) fail(error);
      else done(said);
    };
    const timer = setTimeout(() => end(said ? null : new Error(`the TV does not answer to: ${command}`)), seconds * 1000);
    socket.on("error", (error) => end(new Error(`no connection to the TV: ${error.message}`)));
    socket.on("connect", () => socket.write(packet("CNXN", 0x01000000, 4096, "host::\0")));
    socket.on("data", (more) => {
      kept = Buffer.concat([kept, more]);
      while (kept.length >= 24) {
        const size = kept.readUInt32LE(12);
        if (kept.length < 24 + size) return;
        const [kind, from] = [kept.readUInt32LE(0), kept.readUInt32LE(4)];
        const data = kept.subarray(24, 24 + size).toString();
        kept = kept.subarray(24 + size);
        if (kind === NAME.CNXN) socket.write(packet("OPEN", 1, 0, `shell:${command}\0`));
        if (kind === NAME.WRTE) {
          said += data;
          socket.write(packet("OKAY", 1, from));
          if (enough?.test(said)) return end();
        }
        if (kind === NAME.CLSE) return end();
      }
    });
  });
}

/** Starts the app on the TV and finds its page. It is closed first if it runs. */
export async function debug(ip, app) {
  const said = await shell(ip, `0 debug ${app}`, /debug[^]*:\s*\d{2,5}/i, 30);
  const port = said.match(/debug[^]*?:\s*(\d{2,5})/i)?.[1];
  if (!port) throw new Error(`the TV opened nothing to look into ${app}: ${said.trim().slice(0, 200) || "no answer"}`);
  for (let tries = 0; tries < 20; tries++) {
    try {
      const pages = await (await fetch(`http://${ip}:${port}/json`, { signal: AbortSignal.timeout(2000) })).json();
      const page = pages.find((p) => p.webSocketDebuggerUrl);
      if (page) return `ws://${ip}:${port}${new URL(page.webSocketDebuggerUrl).pathname}`;
    } catch (_) {}
    await new Promise((go) => setTimeout(go, 500));
  }
  throw new Error(`the page of ${app} cannot be reached on port ${port}`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [ip, app = "NuvioTV001.NuvioTV"] = process.argv.slice(2);
  if (!ip) throw new Error("which TV? node tests/tv/device.mjs IP [APP]");
  mkdirSync(PICTURES, { recursive: true });
  writeFileSync(path.join(PICTURES, "open"), await debug(ip, app));
  console.log("open");
  process.exit(0);
}
