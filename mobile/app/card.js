// The card before it is made, on phones: every text that it would get, to change or to take away. The pencil in the
// popup (popup.js) opens it in the window of the settings (StudyWindow.kt), as nobody can type over the video.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  const { escape } = study;
  const tell = (name, value) => globalThis.NuvigoApp.tell(name, JSON.stringify(value));
  const WRITE = 'contenteditable="plaintext-only" autocapitalize="off" spellcheck="false"';

  /** What the field has now. Without the buttons beside its meanings, and without a list that has none left. */
  function read(node) {
    const copy = node.cloneNode(true);
    for (const button of copy.querySelectorAll("button")) button.remove();
    for (const text of copy.querySelectorAll("[contenteditable]")) text.replaceWith(...text.childNodes);
    for (const list of copy.querySelectorAll("ul")) if (!list.children.length) list.remove();
    return copy.innerHTML.replace(/(&nbsp;|<br>|\s)+$/, "");
  }

  /** Two texts that need one line are beside each other. One that is left over has the whole width. */
  const ONE = 50; // pixels, less than two lines
  function arrange(node) {
    let alone = null;
    for (const section of node.querySelectorAll("section:not([hidden])")) {
      section.classList.remove("wide");
      const long = section.querySelector("li, input") || section.querySelector("[data-field]")?.offsetHeight > ONE;
      if (long) for (const wide of [section, alone]) wide?.classList.add("wide");
      alone = long || alone ? null : section;
    }
    alone?.classList.add("wide");
  }

  globalThis.Nuvigo.card = (card) => {
    let said = null; // what has become of it, for the page over the video
    const node = study.make("div", "nuvigo-form nuvigo-draft", document.body);
    const field = (name) => {
      const html = card.fields[name] ?? "";
      const list = /<li>/.test(html);
      return `<section${html ? "" : ' class="empty" hidden'}><h4>${escape(name)}</h4><div data-field="${escape(name)}" ${list ? "" : WRITE}>${html}</div></section>`;
    };
    const sound = card.sound && `<section><h4>${escape(card.sound.field)}</h4><div class="sound"><button data-do="hear">${study.icon("hear")}Recording</button><button data-do="off" aria-label="Without">${study.icon("off")}</button></div></section>`;
    const fields = card.all.map((name) => (name === card.sound?.field ? sound : field(name)));
    node.innerHTML =
      `<header><button class="back" data-do="cancel" aria-label="Back"></button><h2>New card</h2><button data-do="add">Add to Anki</button></header>` +
      `<output class="wrong"></output><div class="texts">${fields.join("")}<section><h4>Tag</h4><input type="text" autocomplete="off" autocapitalize="off" spellcheck="false" aria-label="Tag"></section></div>` +
      `<p>${escape(card.deck)} · ${escape(card.note)}</p><button class="quiet" data-do="more">Show the empty fields</button>`;
    // Meanings go with one tap, as marking text with a finger is slow.
    for (const one of node.querySelectorAll("li")) one.innerHTML = `<span ${WRITE}>${one.innerHTML}</span><button data-do="off" aria-label="Without">${study.icon("off")}</button>`;
    const [output, tag, more, add] = ["output", "input", "[data-do=more]", "[data-do=add]"].map((name) => node.querySelector(name));
    tag.value = card.tag;
    more.hidden = !node.querySelector(".empty");
    arrange(node);
    const turned = () => arrange(node);
    const turn = globalThis.matchMedia("(orientation: landscape)");
    turn.addEventListener("change", turned);

    const form = study.showForm({
      node,
      gone() {
        turn.removeEventListener("change", turned);
        tell("made", said);
      },
    });
    const actions = {
      cancel: () => form.close(),
      more() {
        for (const empty of node.querySelectorAll(".empty")) empty.hidden = false;
        more.hidden = true;
        arrange(node);
      },
      hear: () => tell("hear", card.sound.data),
      off(button) {
        if (button.closest(".sound")) Object.assign(card, { sound: null, silent: false });
        button.closest("li, section").remove();
        arrange(node);
      },
      async add() {
        const texts = Object.fromEntries([...node.querySelectorAll("[data-field]")].map((one) => [one.dataset.field, read(one)]));
        const [first] = card.all;
        if (!texts[first]) return void (output.textContent = `${first} is what Anki knows a card by, so it needs a text.`);
        output.textContent = "";
        add.disabled = true;
        const answer = await study.addCard({ ...card, fields: texts, tag: tag.value.trim().replace(/\s+/g, "_") });
        add.disabled = false;
        if (answer.wrong) return void (output.textContent = answer.text);
        said = answer;
        form.close();
      },
    };
    node.onclick = ({ target }) => {
      const button = target.closest("[data-do]");
      if (button) void actions[button.dataset.do](button);
    };
  };
})();
