// Subtitles that are out of sight while the video plays, until it waits or until somebody opens their words.
//
// A hidden line is still drawn where it belongs, so its words are known, and the button for them brings it up like any
// other line, with the popup over it. In a video whose words cannot be opened nothing is hidden: there is no subtitle in
// the language that is learned, or no dictionary for it, and the lines would be gone for good.
(() => {
  "use strict";
  const study = (globalThis.NuvigoTV ??= {});
  const { classList } = document.documentElement;
  const STEP = 200;
  const PATIENCE = 60000; // of the video without a line: a track of pictures, which has no words
  // Nobody can choose how a subtitle looks, or when it comes, without seeing it.
  const MENUS = ["subtitleDialogVisible", "subtitleDelayOverlayVisible", "subtitleTimingDialogVisible", "subtitleSyncPanelVisible"];
  study.whenShown = [["always", "Always"], ["paused", "While paused"], ["words", "Only with the words"]];

  let track = "";
  let quiet = 0; // for how long this track has said nothing

  /** Whether words can be opened in this video, with the remote, a pointer or a finger, and in either subtitle. */
  function canOpen() {
    const { settings, second } = study;
    if (!study.dictionary?.using.main) return false;
    if (!study.phone && settings.button === "off" && settings.pointer === "off") return false;
    if (second?.hasWords?.()) return true;
    // Not every track says which language it is in. Then its lines have to show it.
    const own = study.inLearned(second?.main?.());
    return own !== false && (study.lines.length > 0 || Boolean(own && quiet < PATIENCE));
  }

  /** Whether the "main" or the "second" subtitle is out of sight now. */
  study.hides = (which) => {
    const when = study.settings[which === "main" ? "showMain" : "showSecond"];
    if (when === "always" || study.state.open || !study.inPlayer() || study.panel?.isOpen?.()) return false;
    if (MENUS.some((name) => study.player()[name]) || (when === "paused" && study.paused())) return false;
    return canOpen();
  };
  /** Whether this line is where nobody sees it. */
  study.isHidden = (line) => study.hides(line.box === study.second?.node ? "second" : "main");

  study.hide = () => {
    classList.toggle("nuvigo-no-main", study.hides("main"));
    classList.toggle("nuvigo-no-second", study.hides("second"));
  };

  study.startHiding = () =>
    setInterval(() => {
      const now = study.inPlayer() ? String(study.player().getActiveSubtitleSelectionKey?.() ?? "") : "";
      if (now !== track) [track, quiet] = [now, 0];
      else if (now && !study.paused()) quiet += STEP;
      study.hide();
    }, STEP);
})();
