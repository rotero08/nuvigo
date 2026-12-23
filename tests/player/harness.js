// Added to the end of the page script for the checks, so it sees everything in there.
const middle = r => [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)];
/** The middle of an element of ours or of Nuvio. */
const spot = selector => {
  const node = above.root.querySelector(selector) || document.querySelector(selector);
  return node && middle(node.getBoundingClientRect());
};
/** The middle of a character of a subtitle, once it is there. */
const letter = (i, slot = "primary") => subs[slot].chars[i] ? middle(subs[slot].chars[i].getBoundingClientRect()) : null;
/** What the first subtitle showed, one after the other. Some of it is too short for a question from outside. */
const shown = [];
new MutationObserver(() => shown.at(-1) === subs.primary.text || shown.push(subs.primary.text))
  .observe(subs.primary.node, { attributes: true, childList: true, subtree: true });
/** The middle of the first letter of a text in the popup. */
const where = text => {
  const walker = document.createTreeWalker(popup.node, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const at = walker.currentNode.data.indexOf(text);
    if (at < 0) continue;
    const range = document.createRange();
    range.setStart(walker.currentNode, at);
    range.setEnd(walker.currentNode, at + 1);
    if (range.getBoundingClientRect().width) return middle(range.getBoundingClientRect());
  }
  return null;
};

/** Input for systems where the checks cannot use a real mouse and keyboard. */
const input = {
  x: 0, y: 0, held: {},
  target() {
    let node = document.elementFromPoint(this.x, this.y) || document.documentElement;
    while (node.shadowRoot) {
      const inner = node.shadowRoot.elementFromPoint(this.x, this.y);
      if (!inner || inner === node) break;
      node = inner;
    }
    return node;
  },
  fire(Type, type, more = {}) {
    const init = { bubbles: true, cancelable: true, composed: true, clientX: this.x, clientY: this.y, view: window, pointerType: "mouse", isPrimary: true, ...this.held, ...more };
    return this.target().dispatchEvent(new Type(type, init));
  },
  move(x, y) {
    Object.assign(this, { x, y });
    this.fire(PointerEvent, "pointermove");
    this.fire(MouseEvent, "mousemove");
  },
  button(button, down, detail = 1) {
    const buttons = down ? [1, 4, 2][button] : 0;
    this.fire(PointerEvent, down ? "pointerdown" : "pointerup", { button, buttons });
    this.fire(MouseEvent, down ? "mousedown" : "mouseup", { button, buttons, detail });
  },
  click(button = 0, detail = 1) {
    this.button(button, true, detail);
    this.button(button, false, detail);
    this.fire(MouseEvent, button === 0 ? "click" : "auxclick", { button, detail });
    if (button === 2) this.fire(MouseEvent, "contextmenu", { button });
    if (detail === 2) this.fire(MouseEvent, "dblclick", { button, detail });
  },
  key(key, code, held = {}) {
    const target = document.activeElement?.shadowRoot?.activeElement || document.activeElement || document.body;
    for (const type of ["keydown", "keyup"]) target.dispatchEvent(new KeyboardEvent(type, { key, code, bubbles: true, cancelable: true, composed: true, ...held }));
  },
  type(text) {
    const field = document.activeElement?.shadowRoot?.activeElement || document.activeElement;
    field.value += text;
    field.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: text }));
  },
};

(async () => {
  for (;;) {
    // Nuvio keeps a second, hidden copy of the page.
    if (innerWidth < 300 || innerHeight < 200) { await new Promise(done => setTimeout(done, 400)); continue; }
    try {
      const [number, code] = await (await fetch(`http://127.0.0.1:${HARNESS}/next`)).json();
      let answer;
      try { answer = { value: await eval(code) }; } catch (error) { answer = { error: String(error) }; }
      let text;
      try { text = JSON.stringify(answer); } catch { text = '{"value":"(not a plain value)"}'; }
      await fetch(`http://127.0.0.1:${HARNESS}/result`, { method: "POST", body: JSON.stringify([number, text]) });
    } catch {
      await new Promise(done => setTimeout(done, 600));
    }
  }
})();
