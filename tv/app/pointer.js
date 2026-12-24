// Choosing words with a pointer: a mouse, or a phone that shows the words and moves a pointer on the TV.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const inside = (r, x, y, by = 0) => x >= r.left - by && x <= r.right + by && y >= r.top - by && y <= r.bottom + by;
  let leaving = 0;

  function wordAt(x, y) {
    const at = (study.state.words ?? []).findIndex((parts) => parts.some((p) => [...p.getClientRects()].some((r) => inside(r, x, y, 3))));
    return at < 0 ? undefined : at;
  }

  /** The pointer is here now. Over a word the video waits, and it goes on when the pointer has left. */
  function point(x, y) {
    const { state } = study;
    if (!state.open) {
      const line = study.free() && study.current();
      if (!line || line.gone !== undefined) return;
      const over = [...line.box.querySelectorAll(".player-html-subtitle-line, .ASS-dialogue")].some((n) => inside(n.getBoundingClientRect(), x, y));
      if (over) study.open(line, { at: () => wordAt(x, y) });
      return;
    }
    const at = wordAt(x, y);
    if (at !== undefined && at !== state.at) study.choose(at);
    const near = at !== undefined || inside(state.popup.getBoundingClientRect(), x, y, 30) || inside(state.copy.firstElementChild?.getBoundingClientRect() ?? { left: 0, right: -1 }, x, y, 24);
    clearTimeout(leaving);
    if (!near) leaving = setTimeout(() => study.close(), 450);
  }

  function mouse(event) {
    if (study.settings.pointer !== "mouse" || !study.inPlayer()) return;
    if (event.type === "mousemove") point(event.clientX, event.clientY);
    if (!study.state.open) return;
    event.stopImmediatePropagation();
    if (event.type === "wheel") study.scroll(Math.sign(event.deltaY));
  }

  // ---- The phone ----

  const PORT = 2711; // Nuvio's own service on the TV, which can show a page to a phone
  const phone = { timer: 0, quick: 0, address: "", dot: null, x: 960, y: 700, seen: 0 };

  function token() {
    if (!study.settings.phoneKey) {
      const bytes = crypto.getRandomValues(new Uint8Array(32));
      study.set("phoneKey", [...bytes].map((b) => b.toString(16).padStart(2, "0")).join(""));
    }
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

  async function connect() {
    await study.shared("platform/pluginServiceClient")?.PluginServiceClient?.ensureReady?.();
    const { port, address } = await service("start", { html: study.phonePage });
    let host = address;
    try {
      host ||= globalThis.webapis?.network?.getIp?.();
    } catch (_) {}
    phone.address = `http://${host}:${port}/${token()}/`;
    clearTimeout(phone.timer);
    phone.timer = setTimeout(poll, 50);
  }

  async function poll() {
    if (study.settings.pointer !== "phone") return void service("stop").catch(() => {});
    let wait = 900;
    try {
      const { requests = [] } = await service("read");
      for (const request of requests) {
        phone.seen = Date.now();
        const body = request.body ? JSON.parse(request.body) : {};
        await service("respond", { id: request.id, status: 200, body: JSON.stringify(take(body)) });
        if (body.dx || body.dy || body.tap) phone.quick = Date.now();
      }
      const now = Date.now();
      if (now - phone.seen < 4000) wait = now - phone.quick < 3000 ? 40 : 200;
      if (requests.length && phone.shown) hideCode();
    } catch (_) {
      // The service was restarted, or another page of Nuvio took its place.
      phone.address = "";
    }
    if (phone.address) phone.timer = setTimeout(poll, wait);
    else if (study.inPlayer()) phone.timer = setTimeout(() => connect().catch(() => {}), 5000);
  }

  /** One message from the phone, and what it shows next. */
  function take(input) {
    const { state } = study;
    if (study.inPlayer()) {
      if (input.choose !== undefined) {
        if (state.open) study.choose(input.choose);
        else if (study.free()) study.open(study.current() ?? undefined, { at: () => input.choose });
      } else if (input.close) study.close({ resume: true });
      else if (input.scroll && state.open) study.scroll(input.scroll);
      else if (input.dx || input.dy) {
        phone.x = Math.min(Math.max(phone.x + input.dx, 0), innerWidth);
        phone.y = Math.min(Math.max(phone.y + input.dy, 0), innerHeight);
        phone.dot ??= study.make("div", "nuvigo-dot", document.body);
        phone.dot.style.transform = `translate(${phone.x}px, ${phone.y}px)`;
        clearTimeout(phone.fade);
        phone.fade = setTimeout(() => (phone.dot.remove(), (phone.dot = null)), 4000);
        point(phone.x, phone.y);
      }
    }
    const line = state.line ?? (study.inPlayer() ? study.current() : null);
    if (!line) return { words: [] };
    const words = [];
    let done = 0;
    (line.tokens ?? []).forEach((token, i) => {
      if (token.start > done) words.push({ text: line.text.slice(done, token.start) });
      words.push({ text: token.text, at: i });
      done = token.end;
    });
    words.push({ text: line.text.slice(done) });
    return { words, at: state.open ? state.at : -1, open: state.open };
  }

  function hideCode() {
    phone.shown?.remove();
    phone.shown = null;
    removeEventListener("keydown", codeKey, true);
  }

  function codeKey(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
    hideCode();
  }

  study.showPhone = async () => {
    hideCode();
    phone.shown = study.make("div", "nuvigo-code", document.body);
    addEventListener("keydown", codeKey, true);
    phone.shown.innerHTML = "<div><p>One moment…</p></div>";
    try {
      if (!phone.address) await connect();
      if (!phone.shown) return;
      phone.shown.innerHTML = `<div><canvas></canvas><p>Scan this with your phone. It has to be in the same network as the TV.</p><small>${phone.address}</small></div>`;
      await study.shared("core/qr/qrCodeGenerator").QrCodeGenerator.generate(phone.shown.querySelector("canvas"), phone.address, 460);
    } catch (error) {
      if (phone.shown) phone.shown.innerHTML = `<div><p>The TV cannot show a page to the phone right now.</p><small>${study.escape(error?.message)}</small></div>`;
    }
  };

  study.pointerChanged = () => {
    clearTimeout(phone.timer);
    phone.address = "";
    if (study.settings.pointer === "phone") connect().catch(() => {});
    else if (study.settings.phoneKey) service("stop").catch(() => {});
  };

  study.startPointer = () => {
    for (const type of ["mousemove", "mousedown", "mouseup", "click", "wheel", "pointermove", "pointerdown", "pointerup"]) addEventListener(type, mouse, true);
    study.whenLoaded("player", () => study.settings.pointer === "phone" && study.pointerChanged());
  };
})();
