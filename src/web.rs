//! The local server: a socket for our script in the player page, and a few addresses for the agent.
//! Only reachable from this computer, and only with the secret that is part of every address.

use crate::app::{AddonSubtitle, App};
use crate::config::Choose;
use crate::flags::{self, Flag};
use crate::paths::Paths;
use crate::player::Player;
use crate::{requests, settings};
use anyhow::{Context, Result};
use axum::Router;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as Params, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

const SCRIPT: &str = include_str!("../assets/web/study.js");
const STYLE: &str = include_str!("../assets/web/study.css");

pub async fn serve(app: Arc<App>, listener: tokio::net::TcpListener, secret: &str) -> Result<()> {
    let router = Router::new()
        .route(&format!("/{secret}/ws"), get(socket))
        .route(&format!("/{secret}/media/{{dictionary}}/{{*path}}"), get(media))
        .route(&format!("/{secret}/agent/{{what}}"), post(agent))
        .route(&format!("/{secret}/advice/{{row}}/catalog/{{kind}}/{{name}}"), get(recommended))
        .route("/anilist/{code}", get(from_anilist).post(connect_anilist))
        .with_state(app);
    axum::serve(listener, router).await.context("the local server stopped")
}

// ---- The page ----

async fn socket(State(app): State<Arc<App>>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.max_message_size(4 << 20).on_upgrade(move |socket| talk(app, socket))
}

async fn talk(app: Arc<App>, socket: WebSocket) {
    app.connection_works(&app.page_worked);
    crate::log!("the player page is connected");
    app.connected.fetch_add(1, Ordering::Relaxed);
    let (mut out, mut incoming) = socket.split();
    let (send, mut outgoing) = tokio::sync::mpsc::unbounded_channel::<Arc<str>>();
    let mut news = app.pages.subscribe();

    let mut first = vec![json!({"type": "hello", "version": env!("CARGO_PKG_VERSION"), "config": app.page_config()})];
    if let Some(player) = app.player() {
        player.keep_native_hidden(&app).await;
        player.pick_second(&app).await;
        first.extend(player.snapshot(&app));
        first.extend(app.take_waiting_messages());
    }
    for message in first {
        let _ = send.send(message.to_string().into());
    }
    let writer = tokio::spawn(async move {
        loop {
            let message = tokio::select! {
                m = outgoing.recv() => match m { Some(m) => m, None => break },
                m = news.recv() => match m {
                    Ok(m) => m,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
            };
            if out.send(Message::Text(message.as_ref().into())).await.is_err() {
                break;
            }
        }
    });
    while let Some(Ok(message)) = incoming.next().await {
        let Message::Text(text) = message else { continue };
        let Ok(request) = serde_json::from_str::<Value>(&text) else { continue };
        take(&app, &send, request);
    }
    writer.abort();
    app.connected.fetch_sub(1, Ordering::Relaxed);
    if let Some(player) = app.player() {
        player.keep_native_hidden(&app).await;
    }
}

/// Each request has a task of its own, so a slow one holds up nobody, and later ones can be done before it.
fn take(app: &Arc<App>, send: &tokio::sync::mpsc::UnboundedSender<Arc<str>>, request: Value) -> tokio::task::JoinHandle<()> {
    requests::note(app, request["cmd"].as_str().unwrap_or_default(), &request);
    let (app, send) = (app.clone(), send.clone());
    tokio::spawn(async move {
        let (id, command) = (&request["id"], request["cmd"].as_str().unwrap_or_default());
        let answer = match command {
            "search" => requests::search(&app, &request).await.map(|found| answer(id, &*found)),
            _ => requests::handle(&app, command, &request).await.map(|data| answer(id, &data)),
        };
        match answer {
            Ok(_) if id.is_null() => {}
            Ok(answer) => drop(send.send(answer.into())),
            Err(e) if id.is_null() => app.toast("error", format!("{e:#}")),
            Err(e) => drop(send.send(json!({"type": "answer", "id": id, "error": format!("{e:#}")}).to_string().into())),
        }
    })
}

fn answer(id: &Value, data: &impl Serialize) -> String {
    #[derive(Serialize)]
    struct Answer<'a, T> {
        r#type: &'a str,
        id: &'a Value,
        data: &'a T,
    }
    serde_json::to_string(&Answer { r#type: "answer", id, data }).unwrap_or_default()
}

async fn media(State(app): State<Arc<App>>, Params((dictionary, path)): Params<(String, String)>) -> Response {
    let found = tokio::task::spawn_blocking(move || {
        let data = app.library.by_key(&dictionary)?.media(&path)?;
        Some((content_type(&path), data))
    })
    .await;
    match found {
        Ok(Some((kind, data))) => ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "max-age=3600")], data).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        _ => "application/octet-stream",
    }
}

/// A row of recommendations, for Nuvio, which takes it for one of an addon.
async fn recommended(State(app): State<Arc<App>>, Params((row, _, _)): Params<(String, String, String)>) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")];
    (headers, crate::advice::row(&app, &row).await.to_string()).into_response()
}

// ---- The way back from AniList ----

const BACK_FROM_ANILIST: &str = include_str!("../assets/web/anilist.html");

/// Only the browser that Nuvigo has opened knows the code, and only for a while.
async fn from_anilist(State(app): State<Arc<App>>, Params(code): Params<String>) -> Response {
    if !app.asked_anilist(&code) {
        return (StatusCode::NOT_FOUND, "Press \"Connect AniList\" in Nuvigo again.").into_response();
    }
    let policy = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'";
    let headers = [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store"), (header::CONTENT_SECURITY_POLICY, policy)];
    (headers, BACK_FROM_ANILIST).into_response()
}

async fn connect_anilist(State(app): State<Arc<App>>, Params(code): Params<String>, token: String) -> Response {
    if !app.asked_anilist(&code) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !(8..4000).contains(&token.len()) || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let answer = settings::handle(&app, &json!({"do": "set", "id": "tracking.anilist.token", "value": token})).await;
    if let Some(error) = answer["error"].as_str() {
        return (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response();
    }
    *app.anilist_code.lock().unwrap() = None;
    StatusCode::NO_CONTENT.into_response()
}

// ---- The agent inside Nuvio ----

async fn agent(State(app): State<Arc<App>>, Params(what): Params<String>, body: Bytes) -> Response {
    let text = String::from_utf8_lossy(&body).into_owned();
    let value = || serde_json::from_str::<Value>(&text).unwrap_or_default();
    match what.as_str() {
        "flag" => {
            let v = value();
            flags::raise(&app, Flag::new(v["name"].as_str().unwrap_or_default(), v["found"].as_str().unwrap_or_default()));
        }
        "page" => {
            return match prepare_page(&text, &page_folder(&app.paths), &app.base) {
                Ok(url) => url.into_response(),
                Err(e) => {
                    flags::raise(&app, Flag::new("page", format!("{e:#}")));
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            };
        }
        "settings" => {
            let answer = settings::handle(&app, &value()).await;
            return ([(header::CONTENT_TYPE, "application/json")], answer.to_string()).into_response();
        }
        "advice" => {
            let answer = crate::advice::request(&app, &value()).await;
            return ([(header::CONTENT_TYPE, "application/json")], answer.to_string()).into_response();
        }
        "closing" => app.closing.notify_one(),
        "watching" => crate::tracking::report(&app, &value()),
        "search-ahead" => return if app.config().streams.search_ahead { "on" } else { "off" }.into_response(),
        "subtitle-choice" => {
            let config = app.config();
            return format!("{} {}", config.search.language.code(), match config.subtitle.choose { Choose::Original => "original", Choose::Always => "always", Choose::Never => "never" }).into_response();
        }
        "created" => {
            let v = value();
            let (Some(id), Some(ipc)) = (v["player"].as_u64(), v["ipc"].as_str()) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            let (app, ipc) = (app.clone(), ipc.to_string());
            let library = v["libmpv"].as_str().unwrap_or("libmpv.so.2").to_string();
            let watched = app.clone();
            tokio::spawn(async move {
                if let Err(e) = Player::follow(app.clone(), id as u32, ipc, library).await {
                    flags::raise(&app, Flag::new("mpv", format!("its connection for other programs did not open: {e:#}")));
                }
            });
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                let open = watched.player().is_some_and(|p| u64::from(p.id) == id);
                if open && !watched.page_worked.load(Ordering::Relaxed) {
                    flags::raise(&watched, Flag::new("script", "a video plays, but the script in the page did not connect within 30 seconds"));
                }
            });
        }
        "disposed" => {
            let mut player = app.player.write().unwrap();
            if player.as_ref().is_some_and(|p| Some(p.id as u64) == value()["player"].as_u64()) {
                *player = None;
            }
        }
        "visible" => {
            let visible = value()["visible"].as_bool().unwrap_or(true);
            if let Some(player) = app.player()
                && player.set_visible(&app, visible).await
            {
                return "handled".into_response();
            }
        }
        "addon-subtitles" => {
            *app.addons.lock().unwrap() = serde_json::from_str::<Vec<AddonSubtitle>>(&text).unwrap_or_default();
            if let Some(player) = app.player() {
                player.announce(&app);
                player.pick_second(&app).await;
            }
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    }
    "ok".into_response()
}

pub fn page_folder(paths: &Paths) -> PathBuf {
    paths.cache.join(format!("page-{}", std::process::id()))
}

/// Copies Nuvio's player page and adds our script to the copy.
pub fn prepare_page(url: &str, folder: &Path, base: &str) -> Result<String> {
    let (script, style) = (asset("study.js", SCRIPT), asset("study.css", STYLE));
    let source = path_of(url).context("not a file address")?;
    let from = source.parent().context("the page has no folder")?;
    let to = folder.join(from.file_name().unwrap_or_default());
    copy_folder(from, &to)?;
    let name = source.file_name().context("the page has no name")?;
    let html = std::fs::read_to_string(&source)?;
    if !html.contains("id=\"playerRoot\"") {
        anyhow::bail!("controls.html is there, #playerRoot is not");
    }
    std::fs::write(to.join(name), with_script(&html, base, &style))?;
    std::fs::write(to.join("study.js"), &*script)?;
    Ok(url_of(&to.join(name)))
}

/// Development builds read the page's files from a folder, to try changes without building.
fn asset(name: &str, built_in: &'static str) -> std::borrow::Cow<'static, str> {
    let folder = std::env::var_os("STUDY_TOOLS_WEB").filter(|_| cfg!(debug_assertions));
    folder.and_then(|f| std::fs::read_to_string(Path::new(&f).join(name)).ok()).map_or(built_in.into(), Into::into)
}

fn with_script(html: &str, base: &str, style: &str) -> String {
    let settings = json!({"base": base, "platform": std::env::consts::OS});
    let tags = format!(
        "<script>window.studyTools = {settings}; window.studyTools.css = {css};</script>\n<script src=\"study.js\"></script>\n",
        css = Value::from(style).to_string().replace("</", "<\\/"),
    );
    match html.rfind("</body>") {
        Some(at) => format!("{}{tags}{}", &html[..at], &html[at..]),
        None => format!("{html}{tags}"),
    }
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn path_of(url: &str) -> Option<PathBuf> {
    let rest = url.trim().strip_prefix("file:")?;
    let rest = rest.strip_prefix("//").map_or(rest, |r| r.strip_prefix("localhost").unwrap_or(r));
    let path = percent_encoding::percent_decode_str(rest).decode_utf8().ok()?.into_owned();
    // file:///C:/Users is C:/Users
    let bytes = path.as_bytes();
    let drive = bytes.len() > 2 && bytes[0] == b'/' && bytes[2] == b':';
    Some(PathBuf::from(if drive { &path[1..] } else { &path }))
}

fn url_of(path: &Path) -> String {
    const SET: &percent_encoding::AsciiSet =
        &percent_encoding::CONTROLS.add(b' ').add(b'"').add(b'#').add(b'%').add(b'<').add(b'>').add(b'?').add(b'`').add(b'{').add(b'}');
    let path = path.to_string_lossy().replace('\\', "/");
    let slash = if path.starts_with('/') { "" } else { "/" };
    format!("file://{slash}{}", percent_encoding::utf8_percent_encode(&path, SET))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(path_of("file:/home/a%20b/controls.html").unwrap(), Path::new("/home/a b/controls.html"));
        assert_eq!(path_of("file:///home/x").unwrap(), Path::new("/home/x"));
        assert_eq!(path_of("file:///C:/Users/x").unwrap(), Path::new("C:/Users/x"));
        assert!(path_of("http://x").is_none());
        assert_eq!(url_of(Path::new("/a b/ñ#.html")), "file:///a%20b/%C3%B1%23.html");
    }

    #[test]
    fn the_script_goes_last() {
        let page = with_script("<body><script src=\"controls.js\"></script></body></html>", "http://127.0.0.1:1/s", "");
        assert!(page.find("controls.js").unwrap() < page.find("study.js").unwrap());
        assert!(page.trim_end().ends_with("</body></html>"));
    }

    /// The list closes and the settings open at once: "no room" and "room". Whichever of them the player answers late,
    /// the second one counts.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_last_word_on_the_room_counts() {
        for late in 0..4 {
            let said = room_with_a_late_answer(late).await;
            assert_eq!(said.last(), Some(&0.39), "answer {late} was late: {said:?}");
        }
    }

    /// What a player hears about its right side when one of its answers takes longer.
    #[cfg(unix)]
    async fn room_with_a_late_answer(late: usize) -> Vec<f64> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let folder = std::env::temp_dir().join(format!("nuvigo-test-{}-room-{late}", std::process::id()));
        let place = |n: &str| folder.join(n);
        let paths = crate::paths::Paths { config: place("config"), data: place("data"), cache: place("cache"), run: place("run") };
        paths.create().unwrap();
        let socket = place("mpv");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let right = Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = right.clone();
        tokio::spawn(async move {
            let (read, write) = listener.accept().await.unwrap().0.into_split();
            let write = Arc::new(tokio::sync::Mutex::new(write));
            let (mut lines, mut count) = (BufReader::new(read).lines(), 0);
            while let Ok(Some(line)) = lines.next_line().await {
                let asked: Value = serde_json::from_str(&line).unwrap();
                let name = asked["command"][1].as_str().unwrap_or_default();
                if name == "video-margin-ratio-right" {
                    heard.lock().unwrap().push(asked["command"][2].as_f64().unwrap());
                }
                let about_room = name.starts_with("video-margin");
                let wait = if about_room && count == late { 200 } else { 0 };
                count += usize::from(about_room);
                let (write, id) = (write.clone(), asked["request_id"].clone());
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                    let answer = format!("{}\n", json!({"request_id": id, "error": "success", "data": null}));
                    let _ = write.lock().await.write_all(answer.as_bytes()).await;
                });
            }
        });
        let nuvio = crate::nuvio::Nuvio::for_tests(crate::nuvio::Version::released("0.1.45"));
        let app = App::new(paths, "http://127.0.0.1:1/secret".into(), nuvio);
        tokio::spawn(crate::player::Player::follow(app.clone(), 1, socket.display().to_string(), String::new()));
        while app.player().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let (send, _answers) = tokio::sync::mpsc::unbounded_channel();
        let first = take(&app, &send, json!({"id": 1, "cmd": "dock", "side": "right", "size": 0}));
        let second = take(&app, &send, json!({"id": 2, "cmd": "dock", "side": "right", "size": 0.39}));
        first.await.unwrap();
        second.await.unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        right.lock().unwrap().clone()
    }
}
