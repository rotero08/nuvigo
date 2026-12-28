//! Tests of the settings with the whole program in a home of its own, without Nuvio.

use super::*;
use crate::config::DEFAULT;
use crate::flags::Flag;
use crate::nuvio::{Nuvio, State, Version};
use crate::paths::Paths;
use std::io::Write;
use std::ops::Deref;
use std::path::PathBuf;

/// The default file of somebody who learns Japanese. Without a language there are only a few pages.
fn learning() -> String {
    DEFAULT.replace("language = \"none\"", "language = \"ja\"")
}

/// A running program. Its folder goes when this is dropped.
struct Home {
    folder: PathBuf,
    app: Arc<App>,
}

impl Deref for Home {
    type Target = Arc<App>;

    fn deref(&self) -> &Arc<App> {
        &self.app
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.app.library.replace(Vec::new());
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// With this text in the config file, and without looking for what the computer has.
fn home(name: &str, text: &str) -> Home {
    let folder = std::env::temp_dir().join(format!("nuvigo-test-{}-{name}", std::process::id()));
    let place = |n: &str| folder.join(n);
    let paths = Paths { config: place("config"), data: place("data"), cache: place("cache"), run: place("run") };
    paths.create().unwrap();
    std::fs::write(paths.config_file(), text).unwrap();
    let app = App::new(paths, "http://127.0.0.1:1/secret".into(), Nuvio::for_tests(Version::released("0.1.45")));
    app.settings.looked_around.store(true, Ordering::Relaxed);
    app.read_config();
    Home { folder, app }
}

impl Home {
    fn text(&self) -> String {
        std::fs::read_to_string(self.paths.config_file()).unwrap()
    }

    fn write(&self, text: &str) {
        std::fs::write(self.paths.config_file(), text).unwrap();
    }

    async fn ask(&self, request: Value) -> Value {
        handle(&self.app, &request).await
    }

    /// The answer to a request that has to work.
    async fn done(&self, request: Value) -> Value {
        let answer = self.ask(request.clone()).await;
        assert_eq!(answer["error"], Value::Null, "{request}");
        answer
    }

    /// The error of a request that has to fail, after which everything has to be as before.
    async fn refused(&self, request: Value) -> String {
        let (text, config) = (self.text(), format!("{:?}", self.config()));
        let answer = self.ask(request.clone()).await;
        assert_eq!((self.text(), format!("{:?}", self.config())), (text, config), "{request}");
        assert!(answer["settings"]["pages"].is_array());
        answer["error"].as_str().unwrap_or_else(|| panic!("{request} was not refused")).into()
    }

    /// Waits until the jobs are done.
    async fn settled(&self) -> Value {
        for _ in 0..400 {
            if self.settings.jobs.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        self.done(json!({"do": "get"})).await
    }
}

fn items(answer: &Value) -> Vec<Value> {
    fn inside(value: &Value, out: &mut Vec<Value>) {
        match value {
            Value::Array(list) => list.iter().for_each(|v| inside(v, out)),
            Value::Object(map) => {
                if map.contains_key("kind") {
                    out.push(value.clone());
                }
                map.values().for_each(|v| inside(v, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    inside(&answer["settings"]["pages"], &mut out);
    out
}

fn item(answer: &Value, id: &str) -> Value {
    items(answer).into_iter().find(|i| i["id"] == id).unwrap_or_else(|| panic!("there is no {id}"))
}

fn titles(answer: &Value, records: &str) -> Vec<String> {
    item(answer, records)["records"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().into()).collect()
}

fn dictionary(folder: &std::path::Path, title: &str, frequencies: bool) -> PathBuf {
    let file = folder.join(format!("{title}.zip"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
    let (name, bank) = if frequencies {
        ("term_meta_bank_1.json", json!([["犬", "freq", 100], ["猫", "freq", 120]]))
    } else {
        ("term_bank_1.json", json!([["犬", "いぬ", "n", "", 0, ["dog"], 1, ""], ["猫", "ねこ", "n", "", 0, ["cat"], 2, ""]]))
    };
    for (name, data) in [("index.json", json!({"title": title, "format": 3, "revision": "1"})), (name, bank)] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data.to_string().as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    file
}

/// Answers like AnkiConnect, at this port or any.
async fn anki(port: u16) -> u16 {
    let answer = |body: axum::body::Bytes| async move {
        let asked: Value = serde_json::from_slice(&body).unwrap();
        let result = match asked["action"].as_str().unwrap() {
            "deckNames" => json!(["Mining", "Default"]),
            "modelNames" => json!(["Sentence cards", "Basic"]),
            "modelFieldNames" if asked["params"]["modelName"] == "Basic" => json!(["Front", "Back"]),
            "modelFieldNames" => json!(["Word", "Reading", "Sentence", "Picture", "Notes"]),
            other => panic!("nobody should ask Anki for {other} here"),
        };
        json!({"result": result, "error": null}).to_string()
    };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, axum::Router::new().fallback(axum::routing::post(answer))).await });
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_is_never_saved() {
    let home = home("preview", DEFAULT);
    let width = || home.config().popup.width;
    assert_eq!(home.ask(json!({"do": "set", "id": "popup.width", "value": 700, "preview": true})).await, json!({}));
    assert_eq!((width(), home.text().as_str()), (700, DEFAULT));
    // What is tried out is gone with the next change that is kept, and when the file is read again.
    home.done(json!({"do": "set", "id": "popup.height", "value": 444})).await;
    assert_eq!((width(), home.config().popup.height), (500, 444));
    assert_eq!(home.text(), config::set_in(DEFAULT, "popup.height", 444.into()).unwrap());
    home.ask(json!({"do": "set", "id": "popup.width", "value": 710, "preview": true})).await;
    assert_eq!(width(), 710);
    home.read_config();
    assert_eq!(width(), 500);
    // It ends with the value from before, which is no change in the file.
    home.ask(json!({"do": "set", "id": "popup.width", "value": 720, "preview": true})).await;
    home.done(json!({"do": "set", "id": "popup.width", "value": 500})).await;
    assert_eq!(width(), 500);
    let error = home.ask(json!({"do": "set", "id": "popup.width", "value": 1, "preview": true})).await["error"].to_string();
    assert!(error.contains("between 240 and 1400 px"), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_by_hand_reaches_open_pages() {
    let home = home("by-hand", &learning());
    tokio::spawn(home.app.clone().watch());
    let mut pushed = home.pages.subscribe();
    let first = home.done(json!({"do": "get"})).await["settings"]["revision"].clone();
    // An answer for an older page comes at once, one for this page when there is something new.
    assert!(home.done(json!({"do": "get", "after": 0})).await["settings"].is_object());
    let app = home.app.clone();
    let waiting = tokio::spawn(async move { handle(&app, &json!({"do": "get", "after": first})).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waiting.is_finished());
    home.write(&learning().replace("width = 500", "width = 612"));
    let answer = tokio::time::timeout(Duration::from_secs(10), waiting).await.unwrap().unwrap();
    assert_eq!((&item(&answer, "popup.width")["value"], &item(&answer, "popup.width")["changed"]), (&json!(612), &json!(true)));
    let mut kinds = Vec::new();
    while let Ok(message) = pushed.try_recv() {
        kinds.push(serde_json::from_str::<Value>(&message).unwrap()["type"].as_str().unwrap().to_string());
    }
    assert!(kinds.contains(&"config".into()) && kinds.contains(&"settings".into()), "{kinds:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_with_mistakes() {
    let own = "[popup]\nwidth = 600 # mine\ncolour = 1\n[developer]\nproject = \"/source\"\n";
    let home = home("mistakes", own);
    let notices = |answer: &Value| answer["settings"]["notices"].clone();
    let answer = home.done(json!({"do": "get"})).await;
    assert_eq!(notices(&answer), json!([{"level": "warning", "text": "config.toml: \"popup.colour\" is not a setting."}]));

    home.write(&own.replace("[popup]", "[popup"));
    home.read_config();
    let answer = home.done(json!({"do": "get"})).await;
    assert_eq!((notices(&answer)[0]["level"].as_str(), item(&answer, "popup.width")["value"].clone()), (Some("error"), json!(600)));
    assert!(notices(&answer)[0]["text"].as_str().unwrap().contains("line 1, [popup: "), "{}", notices(&answer));
    let error = home.refused(json!({"do": "set", "id": "popup.width", "value": 700})).await;
    assert!(error.contains("line 1") && error.contains("“Updates and files”"), "{error}");

    // Starting over helps out of that too, and loses nothing.
    let broken = home.text();
    let answer = home.done(json!({"do": "start-over"})).await;
    assert_eq!((home.text().as_str(), notices(&answer)), (DEFAULT, json!([])));
    assert_eq!(std::fs::read_to_string(home.paths.config.join("config.before-reset.toml")).unwrap(), broken);
    home.write(own);
    home.read_config();
    home.done(json!({"do": "start-over"})).await;
    assert!(home.text().starts_with(DEFAULT) && home.config().develops() && home.config().popup.width == 500);

    // Every time is kept, also what is no text for us.
    let latin = b"[popup]\nwidth = 600 # m\xeda\n";
    std::fs::write(home.paths.config_file(), latin).unwrap();
    let answer = home.done(json!({"do": "start-over"})).await;
    assert!(answer["message"].as_str().unwrap().ends_with("config.before-reset-3.toml"), "{answer}");
    let kept = |name: &str| std::fs::read(home.paths.config.join(name)).unwrap();
    assert_eq!((kept("config.before-reset.toml"), kept("config.before-reset-2.toml")), (broken.into_bytes(), own.as_bytes().to_vec()));
    assert_eq!(kept("config.before-reset-3.toml"), latin);
    let answer = home.done(json!({"do": "start-over"})).await;
    assert_eq!(answer["message"], "Everything is as at the start already");
    assert!(!home.paths.config.join("config.before-reset-4.toml").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn dictionaries_come_and_go() {
    let home = home("dictionaries", &learning());
    let order = "dictionaries.order";
    for (title, frequencies) in [("Words [2026-12-01]", false), ("Common", true)] {
        let file = dictionary(&home.folder, title, frequencies);
        home.done(json!({"do": "add", "id": order, "value": format!("\"{}\"", file.display())})).await;
        let answer = home.settled().await;
        let last = answer["settings"]["notices"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last, json!({"level": "info", "text": format!("{title} is ready.")}));
    }
    home.done(json!({"do": "move", "id": order, "record": "Common", "to": 0})).await;
    let answer = home.done(json!({"do": "set", "id": "dictionaries.disabled.\"Words [2026-12-01]\"", "value": true})).await;
    assert_eq!(titles(&answer, order), ["Common", "Words [2026-12-01]"]);
    assert_eq!((home.config().dictionaries.order.as_slice(), home.config().dictionaries.disabled.len()), (&["Common".to_string(), "Words".into()][..], 0));
    home.done(json!({"do": "set", "id": "dictionaries.disabled.\"Words [2026-12-01]\"", "value": false})).await;
    assert_eq!(home.config().dictionaries.disabled, ["Words"]);

    let answer = home.done(json!({"do": "remove", "id": order, "record": "Words [2026-12-01]"})).await;
    assert_eq!((titles(&answer, order), std::fs::read_dir(home.paths.dictionaries()).unwrap().count()), (vec!["Common".to_string()], 1));
    assert!(home.refused(json!({"do": "remove", "id": order, "record": "Words [2026-12-01]"})).await.contains("not there any more"));

    for (path, reason) in [("", "Type the path"), ("/not/here.zip", "There is no file at /not/here.zip"), (file!(), "is not a .zip file")] {
        assert!(home.refused(json!({"do": "add", "id": order, "value": path})).await.contains(reason));
    }
    let broken = home.folder.join("Broken.zip");
    std::fs::write(&broken, "no archive").unwrap();
    home.done(json!({"do": "add", "id": order, "value": broken.to_str().unwrap()})).await;
    let answer = home.settled().await;
    let last = answer["settings"]["notices"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last, json!({"level": "error", "text": "Broken was not added: this is not a .zip file."}));
}

#[tokio::test(flavor = "multi_thread")]
async fn anki_is_asked_in_the_background() {
    let port = anki(0).await;
    let on = |port: u16| learning().replace("enabled = false\nurl = \"http://127.0.0.1:8765\"", &format!("enabled = true\nurl = \"http://127.0.0.1:{port}\""));
    let home = home("anki", &on(port));
    let first = home.done(json!({"do": "get"})).await;
    let after = first["settings"]["revision"].clone();
    let answer = if item(&first, "anki.contact")["value"] == "Connected" {
        first
    } else {
        home.done(json!({"do": "get", "after": after})).await
    };
    let names = |answer: &Value, id: &str| item(answer, id)["choices"].as_array().unwrap().iter().map(|c| c["value"].clone()).collect::<Vec<_>>();
    assert_eq!(item(&answer, "anki.contact")["state"], "ok");
    assert_eq!(names(&answer, "anki.profiles.default.term.deck"), ["Default", "Mining"]);
    assert_eq!(names(&answer, "anki.profiles.default.term.model"), ["Basic", "Sentence cards"]);

    // Another note type brings its fields, and an offer to fill them.
    let model = "anki.profiles.default.term.model";
    let mut answer = home.done(json!({"do": "set", "id": model, "value": "Sentence cards"})).await;
    for _ in 0..100 {
        if items(&answer).iter().any(|i| i["id"] == "anki.profiles.default.term.fill") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        answer = home.done(json!({"do": "get"})).await;
    }
    assert!(item(&answer, "anki.profiles.default.term.fields.Front")["warning"].as_str().unwrap().contains("“Sentence cards” has no field"));
    home.done(json!({"do": "fill-fields", "kanji": false})).await;
    let answer = home.done(json!({"do": "drop-fields", "kanji": false})).await;
    let config = home.config();
    let fields = &config.anki_profile().unwrap().term.fields;
    assert_eq!(fields.keys().collect::<Vec<_>>(), ["Word", "Reading", "Sentence", "Picture"]);
    assert_eq!(item(&answer, "anki.profiles.default.term.fields.Notes")["value"], "");

    // Without Anki everything can still be set, and a page that is open sees when Anki is there again.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    home.write(&on(closed));
    home.read_config();
    tokio::spawn(home.app.clone().watch());
    let failed = |answer: &Value| item(answer, "anki.contact")["state"] == "error";
    let mut answer = home.done(json!({"do": "get"})).await;
    while !failed(&answer) {
        let after = answer["settings"]["revision"].clone();
        answer = home.done(json!({"do": "get", "after": after})).await;
    }
    assert!(item(&answer, "anki.contact")["note"].as_str().unwrap().contains("Is it open"));
    home.done(json!({"do": "set", "id": model, "value": "Typed by hand"})).await;
    home.done(json!({"do": "set", "id": model, "value": "Basic"})).await;
    anki(closed).await;
    while failed(&answer) {
        let after = answer["settings"]["revision"].clone();
        answer = tokio::time::timeout(Duration::from_secs(15), home.done(json!({"do": "get", "after": after}))).await.unwrap();
    }
    home.done(json!({"do": "set", "id": "anki.enabled", "value": false})).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn memento_is_taken_over() {
    let developer = "\n[developer]\nproject = \"/source\"\n";
    let home = home("memento", &format!("{}{developer}", learning().replace("width = 500", "width = 600")));
    let before = home.text();
    let folder = home.folder.join("old");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("memento.conf"), "[interface]\nsub-scale=0.04\n\n[ocr]\nenable=true\n").unwrap();
    let anki = json!({"enabled": false, "setProfile": "Mine", "profiles": [{"name": "Mine", "tags": ["a"], "term": {"deck": "D", "model": "M", "fields": [["F", "{expression}"]]}}]});
    std::fs::write(folder.join("anki_connect.json"), anki.to_string()).unwrap();
    let old = || crate::memento::find(Some(&folder)).unwrap();
    jobs::import_memento(&home.app, old(), true).unwrap();
    assert!(jobs::import_memento(&home.app, old(), true).unwrap_err().to_string().contains("under way"));
    let answer = home.settled().await;
    let config = home.config();
    assert_eq!((config.anki.profile.as_str(), config.anki_profile().unwrap().term.deck.as_str()), ("Mine", "D"));
    assert!(config.develops() && home.text().contains("\n[developer]\n"));
    assert_eq!(std::fs::read_to_string(home.paths.config.join("config.before-import.toml")).unwrap(), before);
    let notice = answer["settings"]["notices"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap().to_string();
    for part in ["The settings of Memento are here now. Your settings from before are in ", "config.before-import.toml. Reading text in the picture: "] {
        assert!(notice.contains(part), "{notice}");
    }
}

/// Everything that is written on the pages.
fn words(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(list) => list.iter().for_each(|v| words(v, out)),
        Value::Object(map) => map.iter().filter(|(key, _)| !["id", "request", "kind"].contains(&key.as_str())).for_each(|(_, v)| words(v, out)),
        _ => {}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_developer_gets_the_prompt() {
    let text = learning().replace("path = \"\"", "path = \"/not/here\"");
    let home = home("flags", &text);
    let quiet = home.done(json!({"do": "get"})).await;
    assert!(!items(&quiet).iter().any(|i| i["id"] == "updates.broken" || i["id"] == "updates.repair"));
    State::change(&home.paths, |s| {
        s.flags.insert("0.1.47".into(), vec![Flag::new("page", "only ui/player.html")]);
    });
    let answer = home.done(json!({"do": "get"})).await;
    let broken = item(&answer, "updates.broken");
    assert_eq!((broken["title"].as_str(), broken["state"].as_str()), (Some("Nuvio 0.1.47"), Some("warning")));
    assert_eq!(answer["settings"]["notices"], json!([{"level": "warning", "text": broken["note"]}]));
    let mut all = Vec::new();
    words(&answer["settings"], &mut all);
    let hidden = regex::Regex::new(r"(?i)\b(AI|agents?|prompts?|repairs?|flags?)\b").unwrap();
    for text in &all {
        assert!(!hidden.is_match(text), "{text}");
    }
    assert!(!items(&answer).iter().any(|i| i["id"] == "updates.repair"));
    assert!(home.refused(json!({"do": "repair"})).await.contains("for developers"));

    home.write(&format!("{text}\n[developer]\nproject = \"/source\"\n"));
    home.read_config();
    let answer = home.done(json!({"do": "get"})).await;
    assert_eq!(item(&answer, "updates.repair")["request"], json!({"do": "repair"}));
    assert!(item(&answer, "updates.repair")["note"].as_str().unwrap().contains("Nuvio 0.1.47: page"));
    assert!(answer["settings"]["notices"][0]["text"].as_str().unwrap().contains("prompt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_real_look_counts() {
    use crate::config::UpdateMode::Off;
    let home = home("look", &learning());
    crate::update::look(&home, Off, Off, &|_| {}).await;
    assert_eq!(item(&home.done(json!({"do": "get"})).await, "updates.check")["note"], "Last time: not yet.");
}

#[tokio::test(flavor = "multi_thread")]
async fn newer_versions_are_offered() {
    use crate::update::Outcome::{Available, Current, Ready, Waiting};
    let home = home("versions", &learning());
    let new = || "0.1.46-beta".to_string();
    let look = async |own, nuvio| {
        home.keep_found(updates::Found { own: Some(own), nuvio: Some(nuvio) });
        let answer = home.done(json!({"do": "get"})).await;
        let note = |id: &str| item(&answer, id)["note"].as_str().unwrap_or_default().to_string();
        let offer = items(&answer).into_iter().find(|i| i["id"] == "updates.fetch").map(|i| i["title"].as_str().unwrap().to_string());
        (note("updates.version.self"), note("updates.version.nuvio"), offer)
    };
    let newest = "This is the newest version.".to_string();
    // This copy of Nuvigo was not installed, so it is not replaced.
    let elsewhere = format!("0.1.9 is out. Get it from {}/releases.", env!("CARGO_PKG_REPOSITORY"));
    assert_eq!(look(Available("0.1.9".into()), Available(new())).await, (elsewhere, "0.1.46-beta is out.".into(), Some("Nuvio 0.1.46-beta".into())));
    let ready = "0.1.46-beta is ready and will be used from the next start.".to_string();
    assert_eq!(look(Current, Ready(new())).await, (newest.clone(), ready, None));
    let waits = "0.1.46-beta is out. It is used once Nuvigo has been checked with it.".to_string();
    assert_eq!(look(Current, Waiting(new())).await, (newest.clone(), waits, None));
    home.done(json!({"do": "set", "id": "nuvio.path", "value": home.folder.to_str().unwrap()})).await;
    let (_, note, offer) = look(Current, Available(new())).await;
    assert!(note.contains("while the path of your Nuvio is set") && offer.is_none(), "{note} {offer:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "writes what the program answers to the file named in SETTINGS_SAMPLE, to look at the pages without Nuvio"]
async fn sample() {
    let port = anki(0).await;
    let text = learning().replace("enabled = false\nurl = \"http://127.0.0.1:8765\"", &format!("enabled = true\nurl = \"http://127.0.0.1:{port}\""));
    let text = text.replace("path = \"\"", "path = \"/not/here\"").replace("[keys.mpv]\n", "[keys.mpv]\n\"Ctrl+Shift+S\" = \"screenshot\"\n");
    let home = home("sample", &format!("colour = 1\n{text}"));
    let fonts = [("Noto Sans CJK JP", true), ("Noto Serif CJK JP", true), ("DejaVu Sans", false), ("Liberation Serif", false)];
    let _ = home.settings.fonts.set(Arc::new(fonts.map(|(family, japanese)| fonts::Font { family: family.into(), writes: if japanese { vec![Language::Japanese] } else { Vec::new() } }).into()));
    let _ = home.settings.memento.set(true);
    for (title, frequencies) in [("JMdict [2026-12-01]", false), ("KANJIDIC", false), ("Frequencies", true)] {
        home.add_archive(&dictionary(&home.folder, title, frequencies), &|_| ()).unwrap();
    }
    home.done(json!({"do": "add", "id": "audio.sources", "value": "http://127.0.0.1:9/?term={term}&reading={reading}"})).await;
    home.done(json!({"do": "get"})).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    State::change(&home.paths, |s| {
        s.checked = crate::update::now() - 7300;
        s.flags.insert("0.1.47".into(), vec![Flag::new("page", "only ui/player.html")]);
    });
    home.keep_found(updates::Found { own: Some(crate::update::Outcome::Current), nuvio: Some(crate::update::Outcome::Available("0.1.46-beta".into())) });
    home.begin("ended", "").unwrap().end(Ok("Frequencies is ready".into()));
    let job = home.begin("sample", "").unwrap();
    job.say("Downloading JMdict_english: 40 %");
    let answer = home.done(json!({"do": "get"})).await;
    if let Some(file) = std::env::var_os("SETTINGS_SAMPLE") {
        std::fs::write(file, serde_json::to_string_pretty(&answer).unwrap()).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_way_back_from_anilist_is_open_once_and_for_who_was_asked() {
    let home = home("anilist", &learning());
    assert!(!home.asked_anilist(""));
    let page = home.anilist_page().unwrap();
    let (web, code) = page.split_once("#to=127.0.0.1:1/anilist/").unwrap();
    assert_eq!((web, code.len()), ("https://delfostdev.github.io/nuvigo/anilist/", 32));
    assert!(home.asked_anilist(code) && !home.asked_anilist("0") && !home.asked_anilist(""));
    // The next press takes the place of this one.
    let next = home.anilist_page().unwrap();
    assert!(!home.asked_anilist(code) && home.asked_anilist(next.rsplit('/').next().unwrap()));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_language_there_are_few_pages() {
    let home = home("language", "[search]\nlanguage = \"ja\"\n");
    dictionary(&home.paths.dictionaries(), "Mine", false);
    let pages = |answer: &Value| answer["settings"]["pages"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(pages(&home.done(json!({"do": "get"})).await).len() > 10);
    let answer = home.done(json!({"do": "set", "id": "search.language", "value": "none"})).await;
    assert_eq!(pages(&answer), ["lookup", "player", "anilist", "updates"]);
    assert_eq!(item(&answer, "search.language")["changed"], Value::Null);
    assert!(home.text().contains("language = \"none\"") && !home.config().learns());
    assert_eq!(home.page_config()["subtitle"]["enabled"], false);
    let answer = home.done(json!({"do": "set", "id": "search.language", "value": "ja"})).await;
    assert!(pages(&answer).len() > 10 && home.page_config()["subtitle"]["enabled"] == true);
}
