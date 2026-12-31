// The study tools for fingers, on Android phones and iPhones.
//
// Over the video this page is only looked at. Kotlin (Study.kt) knows where fingers are and keeps those that are ours:
// "state" says in `zones` where that is, in parts of the picture, and Nuvio gets all others. It hands ours over with
// `Nuvigo.touch(kind, x, y)`. So both kinds of phones do the same.
//
// The settings are the same page again with ?page=main, in a window of its own that takes touches as every page does.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const { settings, ios } = globalThis.NuvigoKind;
  const app = globalThis.NuvigoApp;
  // The page over the video has settings of its own, and this one waits for the next time that it is opened.
  if (settings) addEventListener("storage", ({ key }) => key === "nuvigo.study" && !study.panel?.isOpen?.() && location.reload());
  const tell = (name, value = null) => app?.tell(name, JSON.stringify(value));
  const AROUND = 34; // pixels around the line that still belong to it, as fingers are not exact
  const WIDE = 0.15; // of the width that a hidden line leaves free on each side: nobody sees where it ends

  // ---- Over the video ----

  let last = null;
  /** Where the words of the line are that can be chosen. When a hidden one has just gone, nobody knows, so it still counts. */
  function place(hidden) {
    const box = study.second?.hasWords?.() ? study.second.node : document.getElementById("playerHtmlSubtitles");
    const text = box?.querySelector(".player-html-subtitle-glyphs");
    if (!text?.textContent) return hidden && last?.box === box && last.wide === innerWidth ? last.r : null;
    const range = document.createRange();
    range.selectNodeContents(text);
    const { left, right, top, bottom } = range.getBoundingClientRect();
    if (right <= left) return null;
    const r = hidden ? { left: Math.min(left, innerWidth * WIDE), right: Math.max(right, innerWidth * (1 - WIDE)), top, bottom } : { left, right, top, bottom };
    last = { box, wide: innerWidth, r };
    return r;
  }

  /** For stage.js: everything while words are open, else the line if it can be opened. */
  study.zones = () => {
    if (study.state?.open || study.panel?.isOpen?.() || study.addOpen?.()) return [[0, 0, 1, 1]];
    if (!study.ready) return [];
    const line = study.current();
    const hidden = Boolean(line) && study.isHidden(line);
    if ((!line || (line.gone !== undefined && !hidden)) && !study.empty()) return [];
    const r = place(hidden);
    if (!r) return [];
    return [[(r.left - AROUND) / innerWidth, (r.top - AROUND) / innerHeight, (r.right + AROUND) / innerWidth, (r.bottom + AROUND) / innerHeight].map((n) => Math.round(Math.min(Math.max(n, 0), 1) * 1000) / 1000)];
  };

  const far = (r, x, y) => Math.hypot(Math.max(r.left - x, 0, x - r.right), 2 * Math.max(r.top - y, 0, y - r.bottom));
  /** The word under a finger, or the closest one. */
  function wordNear(x, y, most = Infinity) {
    let best;
    let least = most;
    (study.state.words ?? []).forEach((parts, i) => {
      for (const part of parts) for (const r of part.getClientRects()) if (far(r, x, y) < least) [best, least] = [i, far(r, x, y)];
    });
    return best;
  }

  const finger = { on: "", x: 0, y: 0, moved: false, fresh: false };
  /** `kind` is "down", "move", "up" or "lost". The place is in parts of the picture. */
  globalThis.Nuvigo.touch = (kind, partX, partY) => {
    const [x, y] = [partX * innerWidth, partY * innerHeight];
    const { state } = study;
    if (kind === "down") {
      Object.assign(finger, { on: "", x, y, moved: false, fresh: false });
      if (study.panel?.isOpen?.()) finger.on = "panel";
      else if (!state.open) {
        if (study.empty()) {
          tell("settings", "dictionaries");
          return;
        }
        const line = study.current();
        if (!line || !study.free()) return;
        finger.on = "line";
        finger.fresh = true;
        study.open(line, { at: () => wordNear(x, y) });
        globalThis.Nuvigo.state();
      } else if (study.popup.has(x, y)) {
        finger.on = "popup";
        study.popup.down(x, y);
      } else {
        const at = wordNear(x, y, AROUND);
        if (at === undefined) return void (finger.on = "away");
        finger.on = "line";
        if (at !== state.at) study.choose(at);
      }
      return;
    }
    if (!finger.on || (!state.open && finger.on !== "panel")) return;
    if (finger.on === "popup") {
      // A busy phone can leave out the last part of the way, so the place where the finger goes up counts, too.
      if (kind !== "lost" && (x !== finger.x || y !== finger.y)) study.popup.move(x, y);
      if (kind === "move") return void Object.assign(finger, { x, y });
      finger.on = "";
      return study.popup.up(kind === "lost");
    }
    const panel = document.querySelector(".nuvigo-panel");
    if (kind === "move") {
      if (Math.hypot(x - finger.x, y - finger.y) > 14) finger.moved = true;
      if (!finger.moved) return;
      if (finger.on === "line") {
        const at = wordNear(x, y);
        if (at !== undefined && at !== state.at) study.choose(at);
      } else if (finger.on === "panel") {
        panel?.scrollBy(0, finger.y - y);
        Object.assign(finger, { x, y });
      }
      return;
    }
    const { on, moved } = finger;
    finger.on = "";
    if (kind === "lost" || moved) return;
    if (on === "panel") {
      const what = document.elementFromPoint(x, y);
      if (panel?.contains(what)) what.click();
      else globalThis.Nuvigo.key(10009, true, false);
    } else if (on === "away") study.close();
  };
  study.settings.hints = 3; // they are about the remote

  // ---- The settings ----

  /** The panel has drawn itself. Lists of values get the phone's own way to choose, and steps get buttons. */
  let shown = "";
  study.panelDrawn = (node, rows, page) => {
    if (!settings && page !== "log") {
      // The window for the settings has the phone's lists and its keyboard.
      setTimeout(() => study.panel.close?.());
      return void tell("settings", page);
    }
    if (page !== shown) node.scrollTop = 0;
    shown = page;
    [...node.querySelectorAll(".nuvigo-row:not(.nuvigo-info)")].forEach((row, at) => {
      row.dataset.at = at;
      const { values, step, key, write } = rows[at];
      if (step) {
        const steps = study.make("div", "nuvigo-steps", row);
        steps.innerHTML = '<button data-step="-1">−</button><button data-step="1">+</button>';
        steps.children[0].after(row.querySelector(".nuvigo-value"));
      } else if (values && values !== study.onOff && (values.length > 2 || write)) {
        const list = study.make("select", "", row);
        for (const [value, name] of values) list.add(new Option(name, JSON.stringify(value), false, value === study.chosen({ key })));
        if (write) list.add(new Option("Write another one…", ""));
        list.onchange = () => (list.value ? study.panel.tap(at, { value: JSON.parse(list.value) }) : write());
      }
    });
  };
  // A finger over the video clicks here, too, as `touch` passes it on.
  document.addEventListener("click", (event) => {
    if (event.target.closest("h2") && event.target.closest(".nuvigo-panel")) return globalThis.Nuvigo.key(10009, true, false);
    const row = event.target.closest(".nuvigo-row[data-at]");
    if (!row || event.target.closest("select")) return;
    study.panel.tap(Number(row.dataset.at), { step: Number(event.target.dataset.step ?? 0) });
  });

  // ---- What needs a second device on a TV is done here ----

  const picker = Object.assign(document.createElement("input"), { type: "file", multiple: true, accept: ".zip,application/zip,application/x-zip-compressed,application/octet-stream", hidden: true });
  document.body.append(picker);
  study.coming = [];
  study.showAdd = () => picker.click();
  picker.onchange = async () => {
    const files = [...picker.files];
    picker.value = "";
    const items = files.map((file) => ({ id: file.name.replace(/\.zip$/i, ""), url: URL.createObjectURL(file), bytes: file.size }));
    study.coming.push(...items);
    study.redraw();
    // One after the other: each needs a lot of memory.
    for (const item of items) {
      await study.download(item);
      URL.revokeObjectURL(item.url);
      if (!item.problem) study.coming.splice(study.coming.indexOf(item), 1);
      study.redraw();
    }
  };

  // Pages of an iPhone's app cannot read other servers, so the app reads them. Its own address stands for theirs.
  const { download } = study;
  if (ios) {
    study.download = async (item) => {
      if (item.url.startsWith("blob:") || item.share !== undefined) return download(item);
      const { url } = item;
      Object.assign(item, { share: 0, problem: "" });
      study.redraw();
      try {
        const answer = await fetch(`/away?${encodeURIComponent(url)}`);
        if (!answer.ok) throw new Error(`the download failed: ${answer.status}`);
        item.url = URL.createObjectURL(await answer.blob());
        item.share = undefined;
        await download(item);
        URL.revokeObjectURL(item.url);
      } catch (error) {
        item.problem = String(error?.message ?? error);
      }
      Object.assign(item, { url, share: undefined });
      study.redraw();
    };
  }

  const ANILIST = "https://delfostdev.github.io/nuvigo/anilist/#to=app";
  const KEYS = { NihongoTracker: "https://nihongotracker.app/settings", Jiten: "https://jiten.moe/settings" };
  let form = null;
  let quiet = false; // the browser has answered already
  const close = () => {
    const { node, gone } = form ?? {};
    form = null;
    node?.remove();
    gone?.();
    study.redraw();
    globalThis.Nuvigo.state();
  };
  /** A page of its own over the settings, which is `node`. `gone` hears of its end. */
  study.showForm = (own) => {
    form = own;
    globalThis.Nuvigo.state();
    return { close: () => form === own && close() };
  };
  /** Connecting an account. AniList is a page in the browser, which comes back with the key (docs/anilist). */
  study.showCode = async ({ title, service, answer }) => {
    if (!service) return;
    const list = service === "AniList";
    if (list && !quiet) tell("open", ANILIST);
    const node = study.make("div", "nuvigo-form", document.body);
    node.innerHTML =
      `<h2>${title}</h2><p>${list ? "Allow Nuvigo in your browser. It connects by itself then." : `Make an API key in <a href="${KEYS[service]}">the settings of your account</a>, and paste it here.`}</p>` +
      `<input type="password" autocomplete="off" autocapitalize="off" spellcheck="false" aria-label="Key"${list ? " hidden" : ""}><output></output>` +
      `<button data-do="${list ? "again" : "send"}">${list ? "Open the page again" : "Connect"}</button><button class="quiet" data-do="cancel">Cancel</button>`;
    const say = (text, wrong) => {
      const output = node.querySelector("output");
      output.textContent = text;
      output.className = wrong ? "wrong" : "";
    };
    const own = (form = {
      node,
      async take(key) {
        say("One moment…");
        const said = await answer({ do: "key", key }, () => {});
        if (form !== own) return;
        if (said.error) return say(said.error, true);
        say(`Connected${said.name === "?" ? "" : ` as ${said.name}`}.`);
        setTimeout(() => form === own && close(), 1200);
      },
    });
    node.onclick = (event) => {
      const link = event.target.closest("a");
      if (link) return event.preventDefault(), tell("open", link.href);
      const what = event.target.dataset?.do;
      if (what === "cancel") close();
      else if (what === "again") tell("open", ANILIST);
      else if (what === "send") void own.take(node.querySelector("input").value);
    };
  };
  /** Asks for a line of text. */
  study.write = ({ title, about, value, take }) => {
    const node = study.make("div", "nuvigo-form", document.body);
    node.innerHTML =
      `<h2>${title}</h2><p>${study.escape(about)}</p><input type="text" autocomplete="off" autocapitalize="off" spellcheck="false" aria-label="${title}"><output></output>` +
      `<button data-do="take">Done</button><button class="quiet" data-do="cancel">Cancel</button>`;
    const input = node.querySelector("input");
    input.value = value;
    input.focus();
    form = { node };
    node.onclick = (event) => {
      const what = event.target.dataset?.do;
      if (what === "take") take(input.value);
      if (what) close();
    };
  };
  study.addOpen = () => Boolean(form);

  // Android's keyboard takes its room in steps, and the web view looks after the text only at the first one. So the line
  // that is written in would end up behind the keyboard.
  addEventListener("resize", () => {
    const own = document.activeElement;
    const page = own?.matches("input, [contenteditable]") && own.closest(".nuvigo-form");
    if (!page) return;
    const marked = own.isContentEditable && getSelection().rangeCount ? getSelection().getRangeAt(0).getClientRects()[0] : null;
    const { top, bottom } = marked ?? own.getBoundingClientRect();
    const [above, below] = ["scrollPaddingTop", "scrollPaddingBottom"].map((side) => parseFloat(getComputedStyle(page)[side]) || 20);
    page.scrollTop += Math.max(0, bottom + below - innerHeight) || Math.min(0, top - above);
  });
  study.closeCode = () => {};

  const { key } = globalThis.Nuvigo;
  Object.assign(globalThis.Nuvigo, {
    /** What AniList said, from the link that brought the user back. */
    async anilist(token) {
      quiet = true; // the app may have been ended while the browser was open, and then there is no form yet
      if (!form) study.showAccounts("AniList");
      quiet = false;
      await form.take?.(token);
    },
    key(code, down, repeat) {
      if (code === 10009 && form) return down && close();
      key(code, down, repeat);
    },
    /** How much of the top belongs to the phone's own signs, in parts of the height. */
    safe: (top) => document.documentElement.style.setProperty("--safe-top", `${top * innerHeight}px`),
  });
})();
