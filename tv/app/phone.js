// A page for a phone or a computer in the same network. Nuvio has a service on the TV that shows one page at a
// time and keeps what it sends until we ask for it.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const PORT = 2711;
  const LETTERS = "abcdefghjkmnpqrstuvwxyz";
  const random = (count) => [...crypto.getRandomValues(new Uint8Array(count))];

  function token() {
    if (!study.settings.phoneKey) study.set("phoneKey", random(32).map((b) => b.toString(16).padStart(2, "0")).join(""));
    return study.settings.phoneKey; // the same one every time, so the page can stay open on the phone
  }

  async function service(action, more = {}) {
    const answer = await fetch(`http://127.0.0.1:${PORT}/phone-config`, {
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
    await study.shared("platform/pluginServiceClient")?.PluginServiceClient?.ensureReady?.();
    // The token is far too long to type, so there is a short address for a computer.
    const code = random(5).map((b) => LETTERS[b % LETTERS.length]).join("");
    const { port, address } = await service("start", { html, code });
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
    return { long: `http://${host}:${port}/${token()}/`, short: `${host}:${port}/${code}` };
  };
  study.endPage = () => {
    clearTimeout(current?.timer);
    current = null;
    if (study.settings.phoneKey) service("stop").catch(() => {});
  };

  study.drawCode = (canvas, address) => study.shared("core/qr/qrCodeGenerator").QrCodeGenerator.generate(canvas, address, 460);
})();
