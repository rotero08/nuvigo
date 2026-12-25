// A page for a phone or a computer in the same network. Nuvio has a service on the TV that shows one page at a
// time and keeps what it sends until we ask for it.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  let port = 2711; // on Samsung TVs. The service says it itself where it is another one
  const LETTERS = "abcdefghjkmnpqrstuvwxyz";
  const random = (count) => [...crypto.getRandomValues(new Uint8Array(count))];

  function token() {
    if (!study.settings.phoneKey) study.set("phoneKey", random(32).map((b) => b.toString(16).padStart(2, "0")).join(""));
    return study.settings.phoneKey; // the same one every time, so the page can stay open on the phone
  }

  async function service(action, more = {}) {
    const answer = await fetch(`http://127.0.0.1:${port}/phone-config`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ action, token: token(), ...more }),
    });
    if (!answer.ok) throw new Error(`the TV's service answers ${answer.status}`);
    return answer.json();
  }

  /**
   * Shows `html` to phones. `answer(body, path)` gets each message and returns what the page hears back. `wait()` says
   * in how many milliseconds to look for the next message, or null when it is over. `lost()` hears that another page
   * took its place or that the service was restarted.
   */
  let current = null;
  study.showPage = async ({ html, answer, wait, lost = () => {} }) => {
    clearTimeout(current?.timer);
    const own = (current = { timer: 0 });
    port = Number((await study.shared("platform/pluginServiceClient")?.PluginServiceClient?.ensureReady?.())?.port) || port;
    // The token is far too long to type, so there is a short address for a computer.
    const code = random(5).map((b) => LETTERS[b % LETTERS.length]).join("");
    const { port: outside, address } = await service("start", { html, code });
    let host = address;
    try {
      host ||= globalThis.webapis?.network?.getIp?.();
    } catch (_) {}
    const look = async () => {
      if (current !== own) return;
      const next = wait();
      if (next === null) {
        current = null;
        return void service("stop").catch(() => {});
      }
      try {
        const { requests = [] } = await service("read");
        for (const request of requests) {
          let body;
          try {
            body = await answer(request.body ? JSON.parse(request.body) : {}, request.path);
          } catch (error) {
            body = { error: String(error?.message ?? error) };
          }
          await service("respond", { id: request.id, status: 200, body: JSON.stringify(body) });
        }
      } catch (_) {
        if (current === own) current = null;
        return lost();
      }
      if (current === own) own.timer = setTimeout(look, wait() ?? 0);
    };
    own.timer = setTimeout(look, 50);
    return { long: `http://${host}:${outside}/${token()}/`, short: `${host}:${outside}/${code}` };
  };
  study.endPage = () => {
    clearTimeout(current?.timer);
    current = null;
    if (study.settings.phoneKey) service("stop").catch(() => {});
  };

  // ---- The code for such a page, and what to do with it ----

  let screen = null;
  study.addOpen = () => Boolean(screen);

  function close() {
    const own = screen;
    screen = null;
    own.node.remove();
    removeEventListener("keydown", key, true);
    if (study.settings.pointer === "phone" && !own.busy()) study.pointerChanged();
    study.redraw?.();
    own.after?.();
  }

  /** Closes it when it has done its work, with a moment to read what it says. */
  study.closeCode = (ms) => {
    const own = screen;
    setTimeout(() => own && screen === own && close(), ms);
  };

  function key(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
    if ([13, 10009, 461, 27, 8].includes(event.keyCode) && !event.repeat) close();
  }

  async function serve(own) {
    const wanted = () => screen === own || own.busy();
    const { long, short } = await study.showPage({
      html: own.html,
      async answer(body, path) {
        // The page for the pointer is still open on the phone.
        if (!path.endsWith("/add")) return { words: [] };
        own.last = Date.now();
        return own.answer(body, own.say);
      },
      wait: () => (wanted() ? (Date.now() - own.last < 3000 ? 15 : 250) : null),
      lost: () => setTimeout(() => wanted() && serve(own).catch(() => {}), 1000),
    });
    if (screen !== own) return;
    own.node.querySelector(".nuvigo-address").textContent = short;
    await study.drawCode(own.node.querySelector("canvas"), long);
  }

  /**
   * Shows the code of `html`, with a title, steps and a small text. One of them has the class `nuvigo-address`.
   * `answer(message, say)` gets what the page sends, and `say` writes on the TV. `busy()` keeps the page when this is
   * closed, and `after` runs then.
   */
  study.showCode = async ({ title, steps, small = "", html, answer, busy = () => false, after }) => {
    if (screen) return;
    const node = study.make("div", "nuvigo-code nuvigo-add", document.body);
    const say = (text) => (node.querySelector(".nuvigo-said").textContent = text);
    const own = (screen = { node, html, answer, busy, after, say, last: 0 });
    addEventListener("keydown", key, true);
    node.innerHTML = `<div>
      <canvas width="460" height="460"></canvas>
      <div>
        <h2>${title}</h2>
        <ol>${steps.map((step) => `<li>${step}</li>`).join("")}</ol>
        <p class="nuvigo-said"></p>
        <small>${small}</small>
      </div></div>`;
    try {
      await serve(own);
    } catch (error) {
      say(`The TV cannot show the page right now: ${error?.message ?? error}`);
    }
  };

  study.drawCode = (canvas, address) => study.shared("core/qr/qrCodeGenerator").QrCodeGenerator.generate(canvas, address, 460);
})();
