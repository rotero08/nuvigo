// Starts the parts as soon as Nuvio is there. One that fails must not take the others or the player with it.
(() => {
  "use strict";
  const study = globalThis.NuvigoTV;
  study.folder = document.currentScript.src.replace(/\/[^/]*$/, "");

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
    part("hiding", study.startHiding);
    part("tracking", study.startTracking);
    if (!study.android) {
      part("second", study.startSecond);
      part("menu", study.startMenu);
      part("home", study.startHome);
    }
  }, 60);
})();
