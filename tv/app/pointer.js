// Choosing words with a pointer: a mouse, or a phone that shows the words and moves a pointer on the TV.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const wanted = () => (study.learns() ? study.settings.pointer : "off");
  const inside = (r, x, y, by = 0) => x >= r.left - by && x <= r.right + by && y >= r.top - by && y <= r.bottom + by;
  let leaving = 0;

  function wordAt(x, y) {
    const at = (study.state.words ?? []).findIndex((parts) => parts.some((p) => [...p.getClientRects()].some((r) => inside(r, x, y, 3))));
    return at < 0 ? undefined : at;
  }

  study.wordAt = wordAt;

  /** The pointer is here now. Over a word the video waits, and it goes on when the pointer has left. */
  function point(x, y) {
    const { state } = study;
    if (!state.open) {
      const line = study.free() && study.current();
      if (!line || line.gone !== undefined) return;
      // Nobody sees where a hidden line is, so the pointer only has to come near.
      const by = study.isHidden(line) ? 60 : 0;
      const over = [...line.box.querySelectorAll(".player-html-subtitle-line, .ASS-dialogue")].some((n) => inside(n.getBoundingClientRect(), x, y, by));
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
    if (wanted() !== "mouse" || !study.inPlayer()) return;
    if (event.type === "mousemove") point(event.clientX, event.clientY);
    if (!study.state.open) return;
    event.stopImmediatePropagation();
    if (event.type === "wheel") study.scroll(Math.sign(event.deltaY));
  }

  // ---- The phone ----

  const phone = { timer: 0, quick: 0, address: "", dot: null, x: 960, y: 700, seen: 0 };

  async function connect() {
    if (study.adding?.()) return; // that page has the phone for now
    const { long } = await study.showPage({
      html: study.phonePage,
      answer(body) {
        phone.seen = Date.now();
        if (body.dx || body.dy || body.tap) phone.quick = Date.now();
        hideCode();
        return take(body);
      },
      wait() {
        if (wanted() !== "phone") return null;
        const now = Date.now();
        return now - phone.seen < 4000 ? (now - phone.quick < 3000 ? 40 : 200) : 900;
      },
      lost() {
        phone.address = "";
        retry();
      },
    });
    phone.address = long;
  }

  function retry() {
    clearTimeout(phone.timer);
    phone.timer = setTimeout(() => {
      if (wanted() !== "phone" || phone.address) return;
      if (study.inPlayer()) connect().catch(() => {}).then(retry);
      else retry();
    }, 5000);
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
    return { lang: study.language().tag, words, at: state.open ? state.at : -1, open: state.open };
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
      await study.drawCode(phone.shown.querySelector("canvas"), phone.address);
    } catch (error) {
      if (phone.shown) phone.shown.innerHTML = `<div><p>The TV cannot show a page to the phone right now.</p><small>${study.escape(error?.message)}</small></div>`;
    }
  };

  study.pointerChanged = () => {
    clearTimeout(phone.timer);
    phone.address = "";
    if (wanted() === "phone") connect().catch(() => {}).then(retry);
    else study.endPage();
  };

  study.startPointer = () => {
    for (const type of ["mousemove", "mousedown", "mouseup", "click", "wheel", "pointermove", "pointerdown", "pointerup"]) addEventListener(type, mouse, true);
    study.whenLoaded("player", () => wanted() === "phone" && study.pointerChanged());
  };
})();
