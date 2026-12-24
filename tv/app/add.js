// Adding dictionaries: Yomitan files from a phone or a computer, and the free ones that the TV downloads itself.
// Either way convert.js makes them small first. A TV has no way to choose a file.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const FROM = "https://github.com/yomidevs/jmdict-yomitan/releases/latest/download/";
  const free = [
    { id: "JMdict", about: "Japanese to English", url: `${FROM}JMdict_english_without_proper_names.zip`, bytes: 18e6 },
    { id: "JMnedict", about: "Names of people and places", url: `${FROM}JMnedict.zip`, bytes: 9e6 },
  ];
  study.freeDictionaries = free;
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
      return { ok: true, list: known() };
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
        <small>Useful are one that explains words, one for frequency and one for pitch accent. Press OK when you are done.</small>
      </div></div>`;
    try {
      await serve();
    } catch (error) {
      say(`The TV cannot show the page right now: ${error?.message ?? error}`);
    }
  };
})();
