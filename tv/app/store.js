// The dictionaries on the TV. They stay when the app is updated, and Nuvio's account knows nothing about them.
//
// One record is the list, in the user's order: {key, id, title, kind, of, language, tagged, words, bytes, on}, where the words
// are of the language `of`, and those before there were several have none and are Japanese. The files of a
// dictionary are records of their own, `KEY/NAME`, and they count only when the list has their key. So a dictionary
// that did not arrive completely is never seen, and its files are cleared away at the next start.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const NAME = "nuvigo_dictionaries";
  const SPARE = 12e6; // Nuvio keeps its own things in the same space

  const done = (request) =>
    new Promise((resolve, reject) => {
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
  const complete = (transaction) =>
    new Promise((resolve, reject) => {
      transaction.oncomplete = () => resolve();
      transaction.onerror = transaction.onabort = () => reject(transaction.error ?? new Error("the TV could not save it"));
    });
  let opened;
  const open = () => {
    opened ??= (() => {
      const request = indexedDB.open(NAME, 1);
      request.onupgradeneeded = () => request.result.createObjectStore("files");
      return done(request);
    })();
    opened.catch(() => (opened = null));
    return opened;
  };
  const files = async (how) => {
    // The TV may write it when it has time. What is newer is then never there without what is older.
    const transaction = (await open()).transaction("files", how, { durability: "relaxed" });
    return [transaction.objectStore("files"), transaction];
  };
  const all = (key) => IDBKeyRange.bound(`${key}/`, `${key}/\uffff`);

  const store = {
    async list() {
      return (await done((await files("readonly"))[0].get("list"))) ?? [];
    },

    async read(key, name) {
      const data = await done((await files("readonly"))[0].get(`${key}/${name}`));
      if (!data) throw new Error(`${key} has no ${name}`);
      return data;
    },

    /** Changes the list, one change after the other. */
    change(edit) {
      const work = (store.busy ?? Promise.resolve()).then(async () => {
        const list = await store.list();
        const next = (await edit(list)) ?? list;
        const [target, transaction] = await files("readwrite");
        target.put(next, "list");
        for (const old of list) if (!next.some((d) => d.key === old.key)) target.delete(all(old.key));
        await complete(transaction);
        return next;
      });
      store.busy = work.catch(() => {});
      return work;
    },

    /** A new dictionary: `put` for each of its files, and `finish` with its index, which hears whether all could be saved. */
    async receive(bytes = 0) {
      const { quota = 0, usage = 0 } = (await navigator.storage?.estimate?.().catch(() => null)) ?? {};
      if (quota && usage + bytes > quota - SPARE) throw new Error("there is no room left on the TV. Delete another dictionary first");
      const key = `d${Date.now().toString(36)}${Math.floor(Math.random() * 1e6).toString(36)}`;
      store.coming.add(key);
      // A TV needs a moment for each time that it saves, however much it is. So what comes in the meantime goes together.
      let waiting = [];
      let saving = null;
      let problem = null;
      const save = async () => {
        while (waiting.length && !problem) {
          const now = waiting;
          waiting = [];
          const [target, transaction] = await files("readwrite");
          for (const [name, data] of now) target.put(data, `${key}/${name}`);
          await complete(transaction);
        }
      };
      return {
        key,
        put(name, data) {
          waiting.push([name, data.buffer && data.byteLength !== data.buffer.byteLength ? data.slice().buffer : (data.buffer ?? data)]);
          saving ??= save()
            .catch((error) => (problem = error))
            .then(() => (saving = null));
        },
        async finish(index) {
          while (saving) await saving;
          if (problem) throw problem;
          const [target, transaction] = await files("readwrite");
          target.put(index, `${key}/index`);
          await complete(transaction);
          const { id, title, kind, of, language = "", tagged = false, words, bytes: size } = index;
          const record = { key, id, title, kind, of, language, tagged, words, bytes: size, on: true };
          store.coming.delete(key);
          await store.change((list) => {
            // A newer edition takes the place of the one before.
            const at = list.findIndex((d) => d.id === id && d.kind === kind);
            if (at < 0) return [...list, record];
            return list.map((d, i) => (i === at ? { ...record, on: d.on } : d));
          });
          return record;
        },
        async cancel() {
          waiting = [];
          await saving;
          store.coming.delete(key);
          const [target, transaction] = await files("readwrite");
          target.delete(all(key));
          await complete(transaction);
        },
      };
    },
    coming: new Set(),

    /** Files that belong to nothing: a transfer was interrupted. */
    async tidy() {
      const known = new Set([...(await store.list()).map((d) => d.key), ...store.coming]);
      const names = await done((await files("readonly"))[0].getAllKeys());
      const lost = names.filter((name) => name !== "list" && !known.has(name.split("/")[0]));
      if (!lost.length) return;
      const [target, transaction] = await files("readwrite");
      for (const name of lost) target.delete(name);
      await complete(transaction);
    },
  };
  study.store = store;
})();
