// Starts the parts as soon as Nuvio is there. One that fails must not take the others or the player with it.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  study.folder = document.currentScript.src.replace(/\/[^/]*$/, "");

  // An update that Nuvio has fetched itself brings no dictionary, so that is read from the installed package.
  const installed = globalThis.NuvioUpdateLoader?.packageBase;
  study.dictionaryFolder = `${installed ? `${installed}study` : study.folder}/dict`;

  study.report = (name, error) => {
    (study.problems ??= []).push(`${name}: ${error?.message ?? error}`);
    console.warn("[Nuvigo]", name, error);
  };
  const part = async (name, work) => {
    try {
      await work();
    } catch (error) {
      study.report(name, error);
    }
  };
  const wait = setInterval(() => {
    if (typeof globalThis.NuvioRouteChunks?.register !== "function") return;
    clearInterval(wait);
    part("settings", study.startSettings);
    part("pointer", study.startPointer);
    part("words", () => study.startWords());
  }, 60);
})();
