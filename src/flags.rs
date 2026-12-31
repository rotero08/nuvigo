//! What the mod needs from Nuvio. When one of these things is gone, its flag is raised.
//!
//! Nothing here works around a change in Nuvio. The mod steps aside until it is repaired. Its
//! developer is told to give an AI agent the prompt that is made from the flags. Everybody else
//! reads that an update will come.

use crate::app::App;
use crate::config::UpdateMode;
use crate::nuvio::{self, Nuvio, State, Version};
use crate::paths::Paths;
use crate::{config, desktop, install};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub struct Need {
    /// The name of its flag.
    name: &'static str,
    /// Without it the study tools cannot work.
    vital: bool,
    expects: &'static str,
    /// The code here that relies on it.
    ours: &'static str,
    /// Where it was in Nuvio's source.
    theirs: &'static str,
}

const BRIDGE: &str = "com/nuvio/app/features/player/desktop/NativePlayerBridge.class";
const SUBTITLES: &str = "com/nuvio/app/features/player/SubtitleRepository.class";
const UPDATER: &str = "com/nuvio/app/features/updater/AppUpdaterPlatform.class";
const SETTINGS: &str = "com/nuvio/app/features/settings/SettingsScreenKt";
/// The classes that BrandTransformer.java changes, and what it looks for in them.
const BRAND: &[(&str, &str)] = &[
    ("com/nuvio/app/ComposableSingletons$MainKt", "Nuvio"),
    ("com/nuvio/app/MainKt", "getResourceAsStream"),
    ("com/nuvio/app/core/window/DesktopSystemTrayIcon", "Nuvio"),
    ("com/nuvio/app/features/player/LinuxMprisPlayer", "org.mpris.MediaPlayer2.nuvio"),
    ("com/nuvio/app/features/player/LinuxScreenSaverInhibitor$Companion", "Nuvio"),
    ("com/nuvio/app/features/player/desktop/DesktopWindowChromeKt", "configureMacosWindowBeforePeer"),
    ("com/nuvio/app/features/settings/AppIconPlatform", "isSupported"),
    ("com/nuvio/app/features/settings/SentrySettingsRepository", "isSupported"),
    ("com/nuvio/app/features/settings/WindowIconsKt", "getResourceAsStream"),
];
/// The classes that StreamsTransformer.java changes and Streams.java uses, with what they look for in them.
const STREAMS: &[(&str, &str)] = &[
    ("com/nuvio/app/features/details/MetaDetailsScreenKt", "canPlay"),
    ("com/nuvio/app/features/player/PlayerScreenRuntimeTrackActionsKt", "tryAutoSelectPreferredSubtitleFromAvailableTracks"),
    ("com/nuvio/app/features/player/PlayerTrackSelectionKt", "resolveSubtitleAutoSelectionPlan"),
    ("com/nuvio/app/features/streams/StreamBehaviorHints", "bingeGroup"),
    ("com/nuvio/app/features/streams/StreamFetchSupportKt", "toStreamItem"),
    ("com/nuvio/app/features/streams/StreamItem", "behaviorHints"),
    ("com/nuvio/app/features/streams/StreamParser", "parse"),
    ("com/nuvio/app/features/streams/StreamsRepository", "load"),
    ("com/nuvio/app/features/streams/StreamsScreenKt", "StreamList"),
];
/// The class that TrackingTransformer.java changes, and the ones that Watching.java reads.
const TRACKING: &[(&str, &str)] = &[
    ("com/nuvio/app/features/player/PlayerPlaybackSnapshot", "getDurationMs"),
    ("com/nuvio/app/features/player/PlayerPlaybackSnapshot", "getPositionMs"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getContentType"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getEpisodeNumber"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getParentMetaId"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getPoster"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getSeasonNumber"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getTitle"),
    ("com/nuvio/app/features/watchprogress/WatchProgressPlaybackSession", "getVideoId"),
    ("com/nuvio/app/features/watchprogress/WatchProgressRepository", "flushPlaybackProgress"),
    ("com/nuvio/app/features/watchprogress/WatchProgressRepository", "upsertPlaybackProgress"),
];

/// The classes that AdviceTransformer.java changes, and what it looks for in them.
const ADVICE: &[(&str, &str)] = &[
    ("com/nuvio/app/core/ui/ShelfComponentsKt", "NuvioViewAllPill"),
    ("com/nuvio/app/features/catalog/CatalogScreenKt", "getReleaseInfo"),
    ("com/nuvio/app/features/details/components/DesktopDetailHeroKt", "DesktopHeroMetaRow"),
    ("com/nuvio/app/features/details/components/DetailMetaInfoKt", "AnimatedVisibility"),
    ("com/nuvio/app/features/home/components/HomeHeroMetaRowsKt", "HeroImdbRating"),
    ("com/nuvio/app/features/home/components/PosterGridKt", "getReleaseInfo"),
    ("com/nuvio/app/features/home/HomeCatalogDefinitionsKt", "buildHomeCatalogDefinitions"),
    ("com/nuvio/app/features/home/HomeScreenKt", "com/nuvio/app/core/ui/ComponentsKt"),
    ("com/nuvio/app/features/home/components/HomePosterCardKt", "getReleaseInfo"),
    ("com/nuvio/app/features/home/components/HomePosterHoverPreviewKt", "previewMetadataLine"),
];

/// What the quick start of the home needs from Nuvio's own code. Rows are swapped in place through the names in the second class.
const HOME: &[(&str, &str)] = &[
    ("com/nuvio/app/features/addons/AddonHttpClientKt", "httpGetText"),
    ("com/nuvio/app/features/addons/AddonHttpClientKt", "httpGetTextWithHeaders"),
    ("com/nuvio/app/features/home/HomeRepository", "cachedSections"),
    ("com/nuvio/app/features/home/HomeRepository", "currentDefinitions"),
    ("com/nuvio/app/features/home/HomeRepository", "loadedRequestKey"),
    ("com/nuvio/app/features/home/HomeRepository", "publishCurrentState"),
];

/// What the page of a title needs, to be there before an addon has answered.
const TITLE: &[(&str, &str)] =
    &[("com/nuvio/app/features/details/MetaDetailsScreenKt", "MetaDetailsScreen"), ("com/nuvio/app/features/home/MetaPreview", "getBanner")];

const BRIDGE_SOURCE: &str = "composeApp/src/desktopMain/kotlin/com/nuvio/app/features/player/desktop/NativePlayerBridge.kt";
const PAGE_SOURCE: &str = "composeApp/src/desktopMain/resources/player-ui/ (controls.html, controls.js)";
const NATIVE_SOURCE: &str = "composeApp/src/desktopMain/native/*/player_bridge.*";
const WRAPPER: &str = "agent/src/study/agent/BridgeTransformer.java, Hooks.java";

const NEEDS: &[Need] = &[
    Need {
        name: "bridge",
        vital: true,
        expects: "the class com.nuvio.app.features.player.desktop.NativePlayerBridge, which starts and controls players",
        ours: WRAPPER,
        theirs: BRIDGE_SOURCE,
    },
    Need {
        name: "create",
        vital: true,
        expects: "a native method `create` in that class, which starts a player and returns its handle as a long",
        ours: WRAPPER,
        theirs: BRIDGE_SOURCE,
    },
    Need {
        name: "page",
        vital: true,
        expects: "the page with the player's controls, controls.html, with the element #playerRoot",
        ours: "src/web.rs (prepare_page), assets/web/study.js",
        theirs: PAGE_SOURCE,
    },
    Need {
        name: "page-address",
        vital: true,
        expects: "the address of controls.html as a file: URL among the arguments of `create`, so that a copy with our script can take its place",
        ours: "agent/src/study/agent/Hooks.java (withOurPage)",
        theirs: "NativePlayerController.kt next to NativePlayerBridge.kt",
    },
    Need {
        name: "script",
        vital: true,
        expects: "that a script added at the end of the page runs and may open a WebSocket to 127.0.0.1",
        ours: "src/web.rs (with_script, socket), assets/web/study.js (connect)",
        theirs: PAGE_SOURCE,
    },
    Need {
        name: "mpv",
        vital: true,
        expects: "libmpv loaded in Nuvio's process, and a pointer to its handle in the player object behind the result of `create`",
        ours: "agent/src/study/agent/Mpv.java (openIpc)",
        theirs: NATIVE_SOURCE,
    },
    Need {
        name: "start",
        vital: true,
        expects: "that Nuvio brings Java 24 or newer, and starts with -javaagent in JAVA_TOOL_OPTIONS",
        ours: "src/launch.rs (run), agent/src/study/agent/Agent.java",
        theirs: "composeApp/build.gradle.kts, for the bundled Java version and its options",
    },
    Need {
        name: "dispose",
        vital: false,
        expects: "a native method `dispose(handle)` in the bridge, to know when a player is closed",
        ours: WRAPPER,
        theirs: BRIDGE_SOURCE,
    },
    Need {
        name: "tracks",
        vital: false,
        expects: "a native method `subtitleTracksJson(handle)` in the bridge, to keep the second subtitle out of Nuvio's own list",
        ours: WRAPPER,
        theirs: BRIDGE_SOURCE,
    },
    Need {
        name: "visible",
        vital: false,
        expects: "a native method `setSubtitleVisible(handle, visible)` in the bridge, for Nuvio's key that hides subtitles",
        ours: WRAPPER,
        theirs: BRIDGE_SOURCE,
    },
    Need {
        name: "controls",
        vital: false,
        expects: "the parts of the page that ours are placed around: .action-pill with [data-command=\"subtitles\"], .bottom-gradient, #seek, and the class chrome-hidden",
        ours: "assets/web/study.js (placeButton, layout, controlsShown)",
        theirs: PAGE_SOURCE,
    },
    Need {
        name: "addon-subtitles",
        vital: false,
        expects: "SubtitleRepository.getAddonSubtitles(), to offer the subtitles of addons as the second one",
        ours: "agent/src/study/agent/AddonSubtitles.java",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/features/player/SubtitleRepository.kt",
    },
    Need {
        name: "updater",
        vital: false,
        expects: "AppUpdaterPlatform.isSupported(), to keep Nuvio's own update dialog away while updates come from Nuvigo",
        ours: "agent/src/study/agent/UpdaterTransformer.java",
        theirs: "composeApp/src/desktopMain/kotlin/com/nuvio/app/features/updater/AppUpdaterPlatform.desktop.kt",
    },
    Need {
        name: "settings",
        vital: false,
        expects: "Nuvio's settings screen with the calls that ours take the place of, and everything that our pages there use from Nuvio, Compose and Kotlin. \
            `agent/build.sh --version TAG` compiles them against another Nuvio and says what does not fit",
        ours: "agent/src/study/agent/SettingsTransformer.java, agent/door/, agent/page/",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/features/settings/ (SettingsScreen.kt, SettingsComponents.kt, TrackingSettingsPage.kt) and core/ui/",
    },
    Need {
        name: "brand",
        vital: false,
        expects: "the places where Nuvio says its name and reads its icons, its wordmark and the animation at the start, to be an app of our own next to Nuvio",
        ours: "agent/src/study/agent/BrandTransformer.java, Brand.java, assets/brand/",
        theirs: "composeApp/src/desktopMain/kotlin/com/nuvio/app/ (Main.kt, core/window/, features/player/Linux*.kt, features/settings/WindowIcons.kt)",
    },
    Need {
        name: "streams",
        vital: false,
        expects: "the list of streams with its place for the stream of a watch party, the search that fills it, the functions that make a stream out of what an addon \
            or a plugin says, the play button of a details page, the cards of Continue watching, the player's search for the streams of an episode, and its choice of a \
            subtitle, to show the last stream on top, to search ahead and to turn on a subtitle in the language that is learned",
        ours: "agent/src/study/agent/StreamsTransformer.java, Streams.java, agent/streams/, mobile/kotlin/common/StudyLast.kt, android/tv/kotlin/StudyChoice.kt",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/features/ (streams/StreamsScreen.kt, StreamsRepository.kt, player/PlayerScreenRuntimeTrackActions.kt, PlayerTrackSelection.kt, PlayerStreamsRepository.kt)",
    },
    Need {
        name: "tracking",
        vital: false,
        expects: "the functions upsertPlaybackProgress and flushPlaybackProgress of WatchProgressRepository, with what plays, how far it is, and where the credits start \
            in percent as a Double, to log what was watched in trackers",
        ours: "agent/src/study/agent/TrackingTransformer.java, Watching.java, src/tracking/",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/features/watchprogress/WatchProgressRepository.kt, features/player/PlayerScreenRuntimePlaybackActions.kt",
    },
    Need {
        name: "advice",
        vital: false,
        expects: "the function that lists the rows the home can have, the calls that draw the home, the title of a row and the facts on the page of a title, \
            the year that is drawn below a poster, and the settings for the home, to show recommendations, numbers and a line about the Japanese of a title",
        ours: "agent/src/study/agent/AdviceTransformer.java, Advice.java, agent/advice/Advice.kt, src/advice.rs",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/ (features/home/HomeCatalogDefinitions.kt, HomeCatalogSettingsRepository.kt, HomeScreen.kt, \
            core/ui/ShelfComponents.kt, features/details/components/DesktopDetailHero.kt, DetailMetaInfo.kt, features/home/components/HomePosterCard.kt, \
            HomePosterHoverPreview.kt, HomeHeroMetaRows.kt, PosterGrid.kt, features/catalog/CatalogScreen.kt, features/collection/FolderDetailScreen.kt)",
    },
    Need {
        name: "home",
        vital: false,
        expects: "the function that asks an addon for something, and the fields in which the home keeps the rows that it has loaded, to start with the rows \
            of the last time and to swap in place what has changed",
        ours: "agent/src/study/agent/HomeTransformer.java, agent/home/Home.kt, mobile/kotlin/common/StudyStart.kt",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/ (features/addons/AddonHttpClient.kt, features/home/HomeRepository.kt, features/catalog/CatalogData.kt)",
    },
    Need {
        name: "title",
        vital: false,
        expects: "what is known of a title from its poster, and the sign that turns on its page while an addon is asked, to draw Nuvio's own header there",
        ours: "agent/src/study/agent/TitleTransformer.java, agent/title/Title.kt, mobile/kotlin/common/StudySeen.kt",
        theirs: "composeApp/src/commonMain/kotlin/com/nuvio/app/ (features/details/MetaDetailsScreen.kt, features/details/components/DesktopDetailHero.kt, \
            DetailHero.kt, DetailMetaInfo.kt, features/home/HomeModels.kt)",
    },
];

/// Something the mod needs and did not find.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flag {
    pub name: String,
    pub found: String,
}

impl Flag {
    pub fn new(name: &str, found: impl Into<String>) -> Self {
        debug_assert!(NEEDS.iter().any(|n| n.name == name), "{name} is not in the list");
        Self { name: name.into(), found: found.into() }
    }

    fn need(&self) -> Option<&'static Need> {
        NEEDS.iter().find(|n| n.name == self.name)
    }

    pub fn vital(&self) -> bool {
        self.need().is_none_or(|n| n.vital)
    }
}

pub fn names(flags: &[Flag]) -> String {
    flags.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")
}

// ---- Looking ----

/// The flags that show without starting Nuvio. `jars` is the folder with its program files.
pub fn look(jars: &Path) -> Result<Vec<Flag>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(jars)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jar")).collect();
    // Nuvio's own code is most likely in this one.
    files.sort_by_key(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("composeApp")));
    for file in &files {
        let mut jar = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(file)?))?;
        if jar.index_for_name(BRIDGE).is_some() {
            return Ok(look_into(&mut jar, ["needs.txt", "needs-streams.txt", "needs-advice.txt", "needs-home.txt", "needs-title.txt"].map(used_by)));
        }
    }
    let similar = files.iter().take(1).filter_map(|f| zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(f).ok()?)).ok());
    let similar: Vec<String> =
        similar.flat_map(|jar| jar.file_names().filter(|n| n.contains("PlayerBridge")).take(6).map(String::from).collect::<Vec<_>>()).collect();
    Ok(vec![Flag::new(
        "bridge",
        if similar.is_empty() {
            "no class with a similar name".into()
        } else {
            format!("only {}", similar.join(", "))
        },
    )])
}

/// What a part of our Kotlin uses, as the build of the agent found it. Needs.java describes the lines.
fn used_by(part: &str) -> String {
    let mut text = String::new();
    let agent = zip::ZipArchive::new(std::io::Cursor::new(crate::launch::AGENT));
    let _ = agent.map(|mut jar| jar.by_name(&format!("study/{part}")).map(|mut f| f.read_to_string(&mut text)));
    text
}

fn look_into<R: Read + std::io::Seek>(jar: &mut zip::ZipArchive<R>, [by_settings, by_streams, by_advice, by_home, by_title]: [String; 5]) -> Vec<Flag> {
    let mut flags = Vec::new();
    let mut read = |name: &str| {
        let mut bytes = Vec::new();
        jar.by_name(name).ok()?.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    // A class file keeps names as their length and their letters.
    let has = |class: &[u8], name: &str| {
        let wanted = [&(name.len() as u16).to_be_bytes(), name.as_bytes()].concat();
        class.windows(wanted.len()).any(|w| w == wanted)
    };
    let bridge = read(BRIDGE).unwrap_or_default();
    for (flag, method) in [("create", "create"), ("dispose", "dispose"), ("tracks", "subtitleTracksJson"), ("visible", "setSubtitleVisible")] {
        if !has(&bridge, method) {
            flags.push(Flag::new(flag, "no method with this name"));
        }
    }
    for (flag, class, method) in [("addon-subtitles", SUBTITLES, "getAddonSubtitles"), ("updater", UPDATER, "isSupported")] {
        match read(class) {
            Some(bytes) if has(&bytes, method) => {}
            Some(_) => flags.push(Flag::new(flag, "the class is there, the method is not")),
            None => flags.push(Flag::new(flag, "the class is not there")),
        }
    }
    let screen = read(&format!("{SETTINGS}.class")).unwrap_or_default();
    let calls = ["SaveableStateProvider", "SettingsSidebarItem", "settingsRootContent", "settingsSearchRootContent", "trackingSettingsContent"];
    let mut gone: Vec<String> = calls.iter().filter(|call| !has(&screen, call)).map(|call| format!("the call of {call} in {SETTINGS}")).collect();
    // Only Nuvio's own part is looked at here. The agent compares all of it when Nuvio runs.
    let mut unlike = |used: &str| {
        let mut gone = Vec::new();
        let mut class = (String::new(), None);
        for line in used.lines() {
            match line.split(' ').collect::<Vec<_>>()[..] {
                [name] => {
                    class = (name.into(), read(&format!("{name}.class")).filter(|_| name.starts_with("com/nuvio/")));
                    if class.1.is_none() && name.starts_with("com/nuvio/") {
                        gone.push(name.into());
                    }
                }
                ["", _, name, shape] if class.1.as_ref().is_some_and(|bytes| !has(bytes, name) || !has(bytes, shape)) => {
                    gone.push(format!("{}.{name}", class.0));
                }
                _ => {}
            }
        }
        gone
    };
    gone.extend(unlike(&by_settings));
    if !gone.is_empty() {
        flags.push(Flag::new("settings", format!("missing: {}", gone.join(", "))));
    }
    let mut streams = unlike(&by_streams);
    let mut advice = unlike(&by_advice);
    let mut home = unlike(&by_home);
    let mut title = unlike(&by_title);
    let mut without = |parts: &[(&str, &str)]| -> Vec<String> {
        let gone = parts.iter().filter(|(class, part)| !read(&format!("{class}.class")).is_some_and(|bytes| has(&bytes, part)));
        gone.map(|(class, part)| format!("{part} in {class}")).collect()
    };
    let gone = without(BRAND);
    if !gone.is_empty() {
        flags.push(Flag::new("brand", format!("missing: {}", gone.join(", "))));
    }
    streams.extend(without(STREAMS));
    if !streams.is_empty() {
        flags.push(Flag::new("streams", format!("missing: {}", streams.join(", "))));
    }
    advice.extend(without(ADVICE));
    if !advice.is_empty() {
        flags.push(Flag::new("advice", format!("missing: {}", advice.join(", "))));
    }
    home.extend(without(HOME));
    if !home.is_empty() {
        flags.push(Flag::new("home", format!("missing: {}", home.join(", "))));
    }
    title.extend(without(TITLE));
    if !title.is_empty() {
        flags.push(Flag::new("title", format!("missing: {}", title.join(", "))));
    }
    let gone = without(TRACKING);
    if !gone.is_empty() {
        flags.push(Flag::new("tracking", format!("missing: {}", gone.join(", "))));
    }
    let pages: Vec<String> = jar.file_names().filter(|n| n.ends_with(".html")).map(String::from).collect();
    let Some(page) = pages.iter().find(|n| n.rsplit('/').next() == Some("controls.html")) else {
        flags.push(Flag::new("page", if pages.is_empty() { "no page at all".into() } else { format!("only {}", pages.join(", ")) }));
        return flags;
    };
    let mut text = |name: &str| {
        let mut text = String::new();
        let _ = jar.by_name(name).map(|mut f| f.read_to_string(&mut text));
        text
    };
    let html = text(page);
    let script = text(&page.replace("controls.html", "controls.js"));
    if !html.contains("id=\"playerRoot\"") {
        flags.push(Flag::new("page", "controls.html is there, #playerRoot is not"));
    }
    let gone: Vec<&str> = [
        (".action-pill", html.contains("action-pill")),
        ("[data-command=\"subtitles\"]", html.contains("data-command=\"subtitles\"")),
        (".bottom-gradient", html.contains("bottom-gradient")),
        ("#seek", html.contains("id=\"seek\"")),
        ("chrome-hidden", script.contains("chrome-hidden")),
    ]
    .into_iter()
    .filter(|part| !part.1)
    .map(|part| part.0)
    .collect();
    if !gone.is_empty() {
        flags.push(Flag::new("controls", format!("missing: {}", gone.join(", "))));
    }
    flags
}

// ---- Raising ----

/// Keeps the flags of a Nuvio version. True if this version has just become one that needs a repair.
pub fn keep(paths: &Paths, version: &Version, flags: &[Flag]) -> bool {
    let mut news = false;
    if flags.is_empty() {
        return false;
    }
    State::change(paths, |state| {
        let kept = state.flags.entry(version.to_string()).or_default();
        news = !kept.iter().any(Flag::vital) && flags.iter().any(Flag::vital);
        if news {
            // Another version may be the better choice now.
            state.checked = 0;
        }
        for flag in flags {
            crate::log!("flag {} in Nuvio {version}: {}", flag.name, flag.found);
            kept.retain(|k| k.name != flag.name);
            kept.push(flag.clone());
        }
    });
    news
}

/// Something in the Nuvio that is running is not as the mod needs it.
pub fn raise(app: &Arc<App>, flag: Flag) {
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        if keep(&app.paths, &app.nuvio.version, &[flag]) {
            tell(&app.paths, &app.nuvio.version, Some(&app));
        }
    });
}

/// Tells the user about the flags: in the player if a video is open, or else on the desktop.
pub fn tell(paths: &Paths, version: &Version, app: Option<&App>) {
    State::change(paths, |s| s.told = crate::update::now());
    let text = notice(paths, version);
    crate::log!("{text}");
    let develops = config::load(&paths.config_file()).is_ok_and(|l| l.config.develops());
    match app.filter(|a| a.player().is_some() && a.connected.load(Ordering::Relaxed) > 0) {
        Some(app) if develops => app.send(&json!({"type": "toast", "level": "warning", "text": text, "button": {"label": "Copy the prompt", "do": "repair"}})),
        Some(app) => app.send(&json!({"type": "toast", "level": "warning", "text": text})),
        None if develops => desktop::offer(version),
        None => desktop::show(&text),
    }
}

/// What changed, what helps, and what is used until then.
pub fn notice(paths: &Paths, version: &Version) -> String {
    let state = State::load(paths);
    let settings = config::load(&paths.config_file()).map(|l| l.config).unwrap_or_default();
    let other = nuvio::find(paths, &settings.nuvio.path).into_iter().map(|n| n.version).find(|v| !state.is_broken(v));
    let renews = settings.updates.app == UpdateMode::Auto && install::is_installed_copy();
    words(version, other.as_ref(), settings.develops(), renews)
}

fn words(version: &Version, other: Option<&Version>, develops: bool, renews: bool) -> String {
    let meanwhile = other.map_or("Nuvio runs without them".into(), |v| format!("Nuvio {v} is used"));
    let rest = if develops {
        format!("An AI agent like Claude Code or Codex can repair them with a prompt that is ready for it. Until then {meanwhile}")
    } else if renews {
        format!("Until Nuvigo has an update for it, {meanwhile}. The update installs itself")
    } else {
        format!("Until Nuvigo has an update for it, {meanwhile}. Updates are on {}/releases", env!("CARGO_PKG_REPOSITORY"))
    };
    format!("Nuvio {version} changed something the study tools need. {rest}")
}

// ---- The prompt ----

/// What an AI agent has to know to repair the mod.
pub struct Repair {
    pub version: Version,
    pub flags: Vec<Flag>,
    copy: Option<Nuvio>,
    works: Option<Version>,
    problem: String,
    /// The folder with the source, from the settings.
    project: String,
}

/// The newest Nuvio version with raised flags, vital ones first. `chosen` looks at one copy only.
/// A problem in the user's own words needs no flag.
pub fn repair(paths: &Paths, chosen: &str, only_this: bool, problem: &str) -> Result<Option<Repair>> {
    let state = State::load(paths);
    let copies = nuvio::find(paths, chosen);
    if only_this && copies.is_empty() {
        anyhow::bail!("there is no Nuvio at {chosen}");
    }
    let mut all: BTreeMap<Version, Vec<Flag>> = state.flags.iter().map(|(v, f)| (Version::released(v), f.clone())).collect();
    for copy in &copies {
        let kept = all.entry(copy.version.clone()).or_default();
        for flag in copy.look(paths) {
            kept.retain(|k| k.name != flag.name);
            kept.push(flag);
        }
    }
    all.retain(|version, _| !only_this || copies.iter().any(|c| c.version == *version));
    let newest = |vital: bool| all.iter().rev().find(|(_, flags)| flags.iter().any(|f| f.vital() || !vital)).map(|(v, _)| v.clone());
    let in_use = || copies.first().map(|c| c.version.clone()).filter(|_| !problem.trim().is_empty());
    let Some(version) = newest(true).or_else(|| newest(false)).or_else(in_use) else { return Ok(None) };
    let mut flags = all.remove(&version).unwrap_or_default();
    flags.sort_by_key(|f| NEEDS.iter().position(|n| n.name == f.name));
    let project = config::load(&paths.config_file()).map(|l| l.config.developer.project).unwrap_or_default();
    Ok(Some(Repair { copy: copies.into_iter().find(|c| c.version == version), works: state.works, problem: problem.trim().into(), project, version, flags }))
}

impl Repair {
    pub fn prompt(&self) -> String {
        let mut raised = String::new();
        for flag in &self.flags {
            raised.push_str(&format!("- `{}`{}\n", flag.name, if flag.vital() { ", vital" } else { "" }));
            if let Some(need) = flag.need() {
                raised.push_str(&format!("  - Needs {}\n", need.expects));
            }
            raised.push_str(&format!("  - Found: {}\n", flag.found));
            if let Some(need) = flag.need() {
                raised.push_str(&format!("  - Used in {}\n  - In Nuvio's source: {}\n", need.ours, need.theirs));
            }
        }
        if self.flags.is_empty() {
            raised.push_str("None. Everything that is checked automatically is there.\n");
        }
        if !self.problem.is_empty() {
            raised.push_str(&format!("\nWhat I see: {}\n", self.problem));
        }
        let version = self.version.to_string();
        let place = self.copy.as_ref().map_or_else(|| "not on this computer".into(), |c| crate::log::without_home(&c.place()));
        let works = self.works.as_ref().filter(|w| **w != self.version).map_or("none on this computer".into(), Version::to_string);
        let project = crate::app::expand(&self.project);
        let source = if project.join("AGENTS.md").exists() {
            format!("Work in {}", project.display())
        } else {
            format!("Clone {}", env!("CARGO_PKG_REPOSITORY"))
        };
        include_str!("../assets/repair-prompt.md")
            .replace("{flags}", raised.trim_end())
            .replace("{version}", &version)
            .replace("{place}", &place)
            .replace("{works}", &works)
            .replace("{own}", env!("CARGO_PKG_VERSION"))
            .replace("{system}", &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH))
            .replace("{source}", &source)
    }

    /// Writes the prompt to a file and puts it in the clipboard.
    pub fn hand_over(&self, paths: &Paths) -> Result<PathBuf> {
        let file = paths.data.join("repair-prompt.md");
        config::write_atomic(&file, self.prompt().as_bytes())?;
        desktop::copy(&file);
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(files: &[(&str, &[u8])]) -> zip::ZipArchive<std::io::Cursor<Vec<u8>>> {
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, content) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(content).unwrap();
        }
        zip::ZipArchive::new(out.finish().unwrap()).unwrap()
    }

    const HTML: &[u8] =
        b"<div id=\"playerRoot\"><i class=\"bottom-gradient\"></i><input id=\"seek\"><div class=\"action-pill\"><button data-command=\"subtitles\">";

    #[test]
    fn what_is_missing_raises_its_flag() {
        let bridge = b"\x01\x00\x06create\x01\x00\x07dispose\x01\x00\x12subtitleTracksJson\x01\x00\x12setSubtitleVisible";
        let screen = b"\x01\x00\x15SaveableStateProvider\x01\x00\x13SettingsSidebarItem\x01\x00\x13settingsRootContent\x01\x00\x19settingsSearchRootContent\x01\x00\x17trackingSettingsContent";
        let whole: &[(&str, &[u8])] = &[
            (BRIDGE, bridge),
            ("com/nuvio/app/features/settings/SettingsScreenKt.class", screen),
            ("com/nuvio/Rows.class", b"\x01\x00\x03row\x01\x00\x04(I)V"),
            (SUBTITLES, b"\x01\x00\x11getAddonSubtitles"),
            (UPDATER, b"\x01\x00\x0bisSupported"),
            ("player-ui/controls.html", HTML),
            ("player-ui/controls.js", b"chrome-hidden"),
        ];
        let mut changed_ones: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (class, part) in BRAND.iter().chain(STREAMS).chain(TRACKING).chain(ADVICE).chain(HOME).chain(TITLE) {
            changed_ones.entry(format!("{class}.class")).or_default().extend([&(part.len() as u16).to_be_bytes(), part.as_bytes()].concat());
        }
        let ours = || changed_ones.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice()));
        let used = "com/nuvio/Rows\n class\n static row (I)V\n method name ()V from java/lang/Enum\nkotlin/Unit\n static-field INSTANCE Lkotlin/Unit;\n";
        let parts = |settings: &str| [settings.to_string(), used.to_string(), used.to_string(), used.to_string(), used.to_string()];
        assert_eq!(look_into(&mut jar(&whole.iter().copied().chain(ours()).collect::<Vec<_>>()), parts(used)), []);
        let changed: &[(&str, &[u8])] = &[
            (BRIDGE, b"\x01\x00\x0acreateView\x01\x00\x07dispose\x01\x00\x12subtitleTracksJson"),
            ("com/nuvio/app/features/settings/SettingsScreenKt.class", screen),
            ("com/nuvio/Rows.class", b"\x01\x00\x03row\x01\x00\x05(IZ)V"),
            ("ui/player.html", HTML),
        ];
        let rest = ours().filter(|(name, _)| !name.contains("ComposableSingletons") && !name.ends_with("StreamParser.class") && !name.ends_with("WatchProgressRepository.class") && !name.ends_with("ShelfComponentsKt.class") && !name.ends_with("AddonHttpClientKt.class"));
        let flags = look_into(&mut jar(&changed.iter().copied().chain(rest).collect::<Vec<_>>()), parts(&format!("{used}com/nuvio/Slider\n class\n")));
        assert_eq!(names(&flags), "create, visible, addon-subtitles, updater, settings, brand, streams, advice, home, title, tracking, page");
        assert_eq!(flags.iter().filter(|f| f.vital()).count(), 2);
        assert_eq!(flags[4].found, "missing: com/nuvio/Rows.row, com/nuvio/Slider");
        assert_eq!(flags[5].found, "missing: Nuvio in com/nuvio/app/ComposableSingletons$MainKt");
        assert_eq!(flags[6].found, "missing: com/nuvio/Rows.row, parse in com/nuvio/app/features/streams/StreamParser");
        assert_eq!(flags[7].found, "missing: com/nuvio/Rows.row, NuvioViewAllPill in com/nuvio/app/core/ui/ShelfComponentsKt");
        assert!(flags[8].found.ends_with("httpGetTextWithHeaders in com/nuvio/app/features/addons/AddonHttpClientKt"));
        assert_eq!(flags[9].found, "missing: com/nuvio/Rows.row");
        assert!(flags[10].found.starts_with("missing: flushPlaybackProgress in com/nuvio/app/features/watchprogress/WatchProgressRepository"));
        assert_eq!(flags[11].found, "only ui/player.html");
    }

    #[test]
    fn the_agent_brings_the_list_of_what_its_pages_use() {
        let used = used_by("needs.txt");
        assert!(used.lines().any(|l| l == "com/nuvio/app/features/settings/SettingsComponentsKt"));
        assert!(used.lines().any(|l| l.starts_with(" static SettingsSidebarItem (Ljava/lang/String;")));
        assert!(used_by("needs-streams.txt").lines().any(|l| l.starts_with(" method loadEpisodeStreams (Ljava/lang/String;")));
        assert!(used_by("needs-advice.txt").lines().any(|l| l.starts_with(" static buildHomeCatalogDefinitions (Ljava/util/List;)")));
        assert!(used_by("needs-home.txt").lines().any(|l| l.starts_with(" static httpGetText (Ljava/lang/String;")));
        assert!(used_by("needs-title.txt").lines().any(|l| l.starts_with(" static DesktopDetailHero (Lcom/nuvio/app/features/details/MetaDetails;")));
    }

    #[test]
    fn only_a_developer_reads_about_prompts() {
        let (new, old) = (Version::installed("1.1.47"), Version::installed("1.1.46"));
        let prompt = words(&new, Some(&old), true, true);
        assert!(prompt.contains("Nuvio 0.1.47 changed") && prompt.contains("a prompt") && prompt.ends_with("Until then Nuvio 0.1.46 is used"), "{prompt}");
        for text in [words(&new, Some(&old), false, true), words(&new, None, false, true), words(&new, None, false, false)] {
            assert!(text.contains("Until Nuvigo has an update for it, Nuvio "), "{text}");
            for word in ["AI", "agent", "prompt", "repair", "flag"] {
                assert!(!text.contains(word), "{word} is in: {text}");
            }
        }
    }

    #[test]
    fn the_prompt_says_everything() {
        let flags = vec![Flag::new("page", "only ui/player.html")];
        let (version, works) = (Version::installed("1.1.47"), Some(Version::installed("1.1.46")));
        let mut repair = Repair { version, flags, copy: None, works, problem: "no popup".into(), project: "/not/here".into() };
        let prompt = repair.prompt();
        for part in
            ["`page`, vital", "only ui/player.html", "0.1.47", "0.1.46", "src/web.rs", "controls.html", "What I see: no popup", env!("CARGO_PKG_REPOSITORY")]
        {
            assert!(prompt.contains(part), "{part} is missing in:\n{prompt}");
        }
        assert!(!prompt.contains(['{', '}']), "{prompt}");
        repair.project = env!("CARGO_MANIFEST_DIR").into();
        assert!(repair.prompt().contains(concat!("Work in ", env!("CARGO_MANIFEST_DIR"))), "{}", repair.prompt());
    }
}
