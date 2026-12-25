// Nuvio's service on the TV, out of the package: it shows pages to a phone and reads files for the app.
import Module, { createRequire } from "node:module";
import path from "node:path";
import { LG } from "./tv.mjs";

/** True in the page once the service answers. */
export const SERVICE = `fetch("http://127.0.0.1:${LG ? 2721 : 2711}/health").then((r) => r.ok)`;

export function tvService(folder) {
  const require = createRequire(import.meta.url);
  if (!LG) {
    const service = require(path.join(folder, "services/tizen/plugin-service.js"));
    service.onStart();
    return service;
  }
  // An LG starts it with a module of its own, and each request over the bridge is a call of what it registers.
  const does = {};
  const load = Module._load;
  Module._load = function (name, ...more) {
    if (name !== "webos-service") return load.call(this, name, ...more);
    return class {
      constructor() {
        this.activityManager = { create() {}, complete() {} };
      }
      register(method, work) {
        does[method] = work;
      }
    };
  };
  const servers = [];
  const { createServer } = require("node:http");
  require("node:http").createServer = (...given) => (servers.push(createServer(...given)), servers.at(-1));
  try {
    const file = require.resolve(path.join(folder, "services/space.nuvigo.webos.plugin.service/src/index.js"));
    delete require.cache[file];
    require(file);
  } finally {
    Module._load = load;
    require("node:http").createServer = createServer;
  }
  does.ping({ payload: {}, respond() {} });
  return { onStop: () => servers.forEach((server) => (server.closeAllConnections(), server.close())) };
}
