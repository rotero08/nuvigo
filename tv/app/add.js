// Adding dictionaries: Yomitan files from a phone or a computer, and the free ones that the TV downloads itself.
// Either way convert.js makes them small first. A TV has no way to choose a file.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const JMDICT = "https://github.com/yomidevs/jmdict-yomitan/releases/latest/download/";
  const CEDICT = "https://github.com/MarvNC/cc-cedict-yomitan/releases/latest/download/CC-CEDICT.zip";
  const WIKTIONARY = "https://huggingface.co/datasets/daxida/wty-release/resolve/main/latest/dict/";
  // Files of 55 and 77 MB are more than a TV can work with. A computer can, and sends the result.
  const TOO_LARGE = new Set(["de-de", "fr-fr"]);
  const fits = (of, to) => !TOO_LARGE.has(`${of}-${to}`);

  const offered = new Map(); // by its id, as a download goes on while another language is shown
  const offer = (id, about, url, bytes) => offered.get(id) ?? offered.set(id, { id, about, url, bytes }).get(id);
  const nameOf = (code) => study.offers.explained.find((e) => e[0] === code)?.[1] ?? code;
  const wiktionary = (of, to) =>
    of === "en" && to === "en"
      ? offer("Wiktionary simple English", "English explained in easy English", `${WIKTIONARY}simple/simple/wty-simple-simple.zip`, 4e6)
      : offer(`Wiktionary ${of}-${to}`, `${nameOf(of)} explained in ${nameOf(to)}`, `${WIKTIONARY}${of}/${to}/wty-${of}-${to}.zip`, 15e6);

  /** The languages that the learned one can be explained in: [[code, name]]. */
  study.explainedIn = (language = study.learned()) => study.offers.explained.filter(([code, , file]) => (language === "ja" ? file : study.offers.wiktionary[language].includes(code) && fits(language, code))).map(([code, name]) => [code, name]);

  /** What the TV can download for the learned language: one that translates, and one that explains it in itself. */
  study.freeDictionaries = () => {
    const of = study.learned();
    const all = study.explainedIn(of);
    const to = all.some(([code]) => code === study.settings.explainedIn) ? study.settings.explainedIn : "en";
    if (of === "ja") {
      const file = study.offers.explained.find(([code]) => code === to)[2];
      return [
        to === "en" ? offer("JMdict", "Japanese to English", `${JMDICT}JMdict_english_without_proper_names.zip`, 18e6) : offer(`JMdict ${nameOf(to)}`, `Japanese to ${nameOf(to)}`, `${JMDICT}JMdict_${file}.zip`, 8e6),
        offer("JMnedict", "Names of people and places", `${JMDICT}JMnedict.zip`, 9e6),
      ];
    }
    const list = [];
    if (of === "zh" && to === "en") list.push(offer("CC-CEDICT", "Chinese to English", CEDICT, 9e6));
    for (const code of new Set([to, of])) if (study.offers.wiktionary[of].includes(code) && fits(of, code)) list.push(wiktionary(of, code));
    return list;
  };
  /** The one that a computer has to make smaller, if there is one for this language. */
  study.largeDictionary = () => (fits(study.learned(), study.learned()) ? null : wiktionary(study.learned(), study.learned()));
  study.dictionaries = [];

  const changed = async (list) => {
    study.dictionaries = list;
    await study.dictionary?.use(list);
    study.again?.();
    study.redraw?.();
    return list;
  };
  /** Changes the list of dictionaries, and everything that shows or uses it. */
  study.changeDictionaries = (edit) => study.store.change(edit).then(changed);
  study.readDictionaries = () => study.store.list().then(changed);

  // ---- The TV downloads one ----

  /** Downloads and converts next to the page, so that the picture does not stop. */
  study.download = async (item) => {
    if (item.share !== undefined) return;
    Object.assign(item, { share: 0, problem: "" });
    let own;
    let worker;
    try {
      own = await study.store.receive(item.bytes);
      const work = `${study.converter}
        onmessage = async ({ data }) => {
          try {
            const answer = await fetch(data);
            if (!answer.ok) throw new Error("the download failed: " + answer.status);
            postMessage({ share: 0.05 });
            const index = await NuvigoConvert.convert(await answer.blob(), (name, bytes) => postMessage({ name, bytes }), (share) => postMessage({ share: 0.05 + share * 0.9 }));
            postMessage({ index });
          } catch (error) {
            postMessage({ problem: String(error?.message ?? error) });
          }
        };`;
      const address = URL.createObjectURL(new Blob([work], { type: "text/javascript" }));
      worker = new Worker(address);
      URL.revokeObjectURL(address);
      let saving = Promise.resolve();
      const index = await new Promise((done, fail) => {
        worker.onerror = (event) => fail(new Error(event.message || "the TV stopped it"));
        worker.onmessage = ({ data }) => {
          if (data.problem) fail(new Error(data.problem));
          else if (data.index) saving.then(() => done(data.index), fail);
          else if (data.name) (saving = saving.then(() => own.put(data.name, data.bytes))).catch(fail);
          else if (Math.round(data.share * 100) !== Math.round(item.share * 100)) {
            item.share = data.share;
            study.redraw?.();
          }
        };
        worker.postMessage(item.url);
      });
      await own.finish(index);
    } catch (error) {
      item.problem = String(error?.message ?? error);
      await own?.cancel().catch(() => {});
    }
    worker?.terminate();
    item.share = undefined;
    await study.readDictionaries().catch((error) => study.report("dictionaries", error));
  };

  // ---- A phone or a computer sends them ----

  const coming = new Map(); // what is being sent, by its key
  const screen = { node: null, last: 0, said: "", addresses: null };
  const decode = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

  const say = (text) => {
    screen.said = text;
    const node = screen.node?.querySelector(".nuvigo-said");
    if (node) node.textContent = text;
  };
  const known = () => study.dictionaries.map(({ id, kind, language }) => ({ id, kind, language }));

  async function answer(body, path) {
    // The page for the pointer is still open on the phone.
    if (!path.endsWith("/add")) return { words: [] };
    screen.last = Date.now();
    const own = coming.get(body.key);
    if (body.do === "hello") {
      if (!screen.said) say("Connected. Choose the files there.");
      const free = [...study.freeDictionaries(), study.largeDictionary()].filter(Boolean);
      return { ok: true, list: known(), free: free.map(({ id, about, url }) => ({ id, about, url })) };
    }
    if (body.do === "say") return say(`${body.title}: ${body.share} %`), { ok: true };
    if (body.do === "begin") {
      const made = await study.store.receive(body.bytes);
      coming.set(made.key, { made, title: body.title, bytes: body.bytes, parts: new Map(), saved: new Map() });
      return { ok: true, key: made.key };
    }
    if (!own) return { error: "the TV has forgotten this file. Send it again" };
    if (body.do === "files") {
      for (const [name, at, size, text] of body.files) {
        if (own.saved.has(name)) continue; // sent twice, as the answer was lost
        const parts = own.parts.get(name) ?? own.parts.set(name, new Map()).get(name);
        parts.set(at, decode(text));
        if ([...parts.values()].reduce((sum, part) => sum + part.length, 0) < size) continue;
        const whole = new Uint8Array(size);
        for (const [from, part] of parts) whole.set(part, from);
        await own.made.put(name, whole);
        own.saved.set(name, size);
        own.parts.delete(name);
      }
      const have = [...own.saved.values()].reduce((sum, size) => sum + size, 0);
      say(`${own.title}: ${Math.min(99, Math.round((have / own.bytes) * 100))} % sent`);
      return { ok: true };
    }
    coming.delete(body.key);
    if (body.do === "finish") {
      const { id } = await own.made.finish(body.index);
      await study.readDictionaries();
      say(`${id} was added.`);
      return { ok: true, list: known() };
    }
    await own.made.cancel();
    say("");
    return { ok: true };
  }

  const busy = () => coming.size > 0 && Date.now() - screen.last < 30000;
  study.addOpen = () => Boolean(screen.node);
  study.adding = () => Boolean(screen.node) || busy();

  function close() {
    screen.node?.remove();
    screen.node = null;
    removeEventListener("keydown", key, true);
    if (study.settings.pointer === "phone" && !busy()) study.pointerChanged();
    study.redraw?.();
    const { after } = screen;
    screen.after = null;
    after?.();
  }

  function key(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
    if ([13, 10009, 461, 27, 8].includes(event.keyCode) && !event.repeat) close();
  }

  async function serve() {
    const { long, short } = await study.showPage({
      html: study.addPage,
      answer,
      wait: () => (study.adding() ? (Date.now() - screen.last < 3000 ? 15 : 250) : null),
      lost: () => setTimeout(() => study.adding() && serve().catch(() => {}), 1000),
    });
    if (!screen.node) return;
    screen.node.querySelector(".nuvigo-address").textContent = short;
    await study.drawCode(screen.node.querySelector("canvas"), long);
  }

  /** The instructions, with the address of the page. `after` runs when they are closed. */
  study.showAdd = async (after) => {
    if (screen.node) return;
    Object.assign(screen, { said: "", after });
    screen.node = study.make("div", "nuvigo-code nuvigo-add", document.body);
    addEventListener("keydown", key, true);
    screen.node.innerHTML = `<div>
      <canvas width="460" height="460"></canvas>
      <div>
        <h2>Add dictionaries</h2>
        <ol>
          <li>On a phone or a computer, download dictionaries for Yomitan. They are .zip files, and there is a list at <b>yomitan.wiki/dictionaries</b></li>
          <li>Scan this code with the phone, or open <b class="nuvigo-address">…</b> in a browser on the computer. It has to be in the same network as the TV.</li>
          <li>Choose the .zip files on that page. They are made smaller there and sent to the TV.</li>
        </ol>
        <p class="nuvigo-said"></p>
        <small>${study.learned() === "ja" ? "Useful are one that explains words, one for frequency and one for pitch accent." : `Useful are one that explains the words of ${study.language().name}, and one for frequency.`} Press OK when you are done.</small>
      </div></div>`;
    try {
      await serve();
    } catch (error) {
      say(`The TV cannot show the page right now: ${error?.message ?? error}`);
    }
  };
})();
