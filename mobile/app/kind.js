// The first script of the page in the apps for phones. It says what kind of app this is, before anything else runs.
(() => {
  "use strict";
  // An iPhone has another way to talk to the app than Android, so it gets the same one here.
  const ios = globalThis.webkit?.messageHandlers?.nuvigo;
  if (ios) globalThis.NuvigoApp = Object.fromEntries(["tell", "ask", "anki"].map((name) => [name, (...about) => ios.postMessage([name, ...about.map(String)])]));
  // "settings" is a page of its own that is touched. Otherwise this lies over the video, and Kotlin says where a finger is.
  const settings = new URLSearchParams(location.search).get("page");
  globalThis.NuvigoKind = { phone: true, ios: Boolean(ios), settings };

  // The page is as wide as it needs to be for texts of the size that they have on a phone.
  const view = document.querySelector("meta[name=viewport]");
  const turn = () => {
    // Over the keyboard an upright page can be wider than high.
    if (document.activeElement?.matches("input, [contenteditable]")) return;
    const { width, height } = globalThis.screen;
    const wide = globalThis.matchMedia("(orientation: landscape)").matches;
    const own = wide ? Math.max(width, height) : Math.min(width, height);
    const least = settings ? (wide ? 1240 : 620) : wide ? 1500 : 800;
    const wanted = `width=${Math.round(Math.max(least, own * (settings ? 1.45 : 1.5)))}`;
    if (view.content !== wanted) view.content = wanted;
  };
  turn();
  globalThis.matchMedia("(orientation: landscape)").addEventListener("change", turn);
  addEventListener("focusout", () => setTimeout(turn, 500));
  if (settings) document.documentElement.classList.add("nuvigo-sheet");
  document.documentElement.classList.add("nuvigo-phone");
})();
