//! What to watch next, and a few numbers about the learner: rows on Nuvio's home, numbers next to the title of its
//! first row, and a line on the page of a title. All of it is off until somebody switches it on.
//!
//! What is asked and how it is weighed stands in tv/app/advice.js, which all versions of Nuvigo share. Here it runs in a
//! small JavaScript engine, for one question at a time. Nuvio gets the rows like those of an addon (web.rs), and the
//! agent draws the rest (agent/advice/Advice.kt).

use crate::app::App;
use crate::config::{AdviceBy, AdviceDifficulty, AdviceFrom, AdviceLevel, Config};
use crate::dict::language::Language;
use crate::tracking::services::place;
use anyhow::{Result, anyhow};
use futures_util::{StreamExt, stream};
use rquickjs::{CatchResultExt, Context, Function, Promise, Runtime};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub const KEY_PAGE: &str = "https://jiten.moe/settings";

const SCRIPT: &str = include_str!("../tv/app/advice.js");
/// Questions and answers are JSON.
const ASK: &str = "(question) => NuvigoAdvice({ ask: (all) => JSON.parse(ask(JSON.stringify(all))), kept, keep }).answer(JSON.parse(question)).then((answer) => JSON.stringify(answer))";
/// For one thing that is asked of a service, and for a whole question, which may need many of them.
const PATIENCE: Duration = Duration::from_secs(20);
const LONGEST: Duration = Duration::from_secs(180);
/// How long the first row waits until the agent has said what was watched.
const HISTORY: Duration = Duration::from_secs(20);
/// As many connections as a browser opens to one place.
const AT_ONCE: usize = 6;

/// What the agent knows. It asks for it with the revision that it has, and gets an answer when there is another one.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    /// 0 until the settings were looked at.
    revision: u64,
    /// With a name, and a mark that changes when Nuvio has to load the row anew.
    rows: Vec<Value>,
    /// Null while they are off, and empty until some are known.
    numbers: Value,
    titles: bool,
}

/// What the settings pages show besides the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    /// Whose key it is, or why it does not work.
    pub jiten: Option<Result<String, String>>,
    /// What the services know about the level.
    pub level: String,
}

pub struct Advice {
    state: watch::Sender<State>,
    /// What was watched with Nuvio, the newest first, as soon as the agent has said it.
    seen: watch::Sender<Option<Value>>,
    /// How often a row had something that the home should show at once.
    news: Mutex<HashMap<String, u32>>,
    /// The same question is asked once at a time.
    asking: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    jiten: Mutex<Option<(String, Result<String, String>)>>,
    level: Mutex<(Value, String)>,
    numbers_asked: Mutex<Option<Instant>>,
}

impl Default for Advice {
    fn default() -> Self {
        Self {
            state: watch::channel(State::default()).0,
            seen: watch::channel(None).0,
            news: Mutex::default(),
            asking: Mutex::default(),
            jiten: Mutex::default(),
            level: Mutex::default(),
            numbers_asked: Mutex::default(),
        }
    }
}

/// The settings in the words of advice.js. Without Japanese everything is off there, because the services know nothing else.
fn own(config: &Config) -> Value {
    let japanese = config.search.language == Language::Japanese;
    let (r, home, titles) = (&config.recommendations, &config.stats.home, &config.stats.titles);
    let chosen = |all: &[(bool, &str)]| all.iter().filter(|one| one.0).map(|one| one.1.to_string()).collect::<Vec<_>>();
    json!({
        "places": {"jiten": place("jiten"), "nihongotracker": place("nihongotracker"), "arm": place("arm")},
        "keys": {"jiten": config.jiten.key.trim(), "nihongotracker": config.tracking.nihongotracker.key.trim()},
        "rows": {
            "on": japanese && r.enabled,
            "by": match r.by { AdviceBy::Both => "both", AdviceBy::Each => "each", AdviceBy::Level => "level", AdviceBy::Seen => "seen" },
            "level": match r.level {
                AdviceLevel::Auto => json!("auto"),
                AdviceLevel::Beginner => json!(0),
                AdviceLevel::Easy => json!(1),
                AdviceLevel::Average => json!(2),
                AdviceLevel::Hard => json!(3),
                AdviceLevel::Expert => json!(4),
            },
            "harder": match r.difficulty { AdviceDifficulty::Easier => -1, AdviceDifficulty::Level => 0, AdviceDifficulty::Harder => 1 },
            "from": match r.from { AdviceFrom::Jiten => "jiten", AdviceFrom::Nihongotracker => "nihongotracker" },
            "kinds": chosen(&[(r.anime, "anime"), (r.dramas, "drama"), (r.films, "film")]),
        },
        "numbers": {
            "on": japanese && home.enabled,
            "show": chosen(&[(home.level, "level"), (home.streak, "streak"), (home.week, "week"), (home.total, "total"), (home.words, "words")]),
        },
        "title": {
            "on": japanese && titles.enabled,
            "show": chosen(&[(titles.difficulty, "difficulty"), (titles.known, "known"), (titles.words, "words"), (titles.speed, "speed"), (titles.time, "time")]),
            "posters": titles.posters,
        },
    })
}

// ---- The script ----

#[derive(Deserialize)]
struct Question {
    url: String,
    method: String,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    body: String,
}

/// Asks services several things at once. Status 0 is no answer.
fn ask_services(app: &App, all: &str) -> String {
    let all: Vec<Question> = serde_json::from_str(all).unwrap_or_default();
    let one = |question: Question| async move {
        let method = if question.method == "POST" { reqwest::Method::POST } else { reqwest::Method::GET };
        let mut request = app.http.request(method, &question.url).timeout(PATIENCE);
        for (name, value) in &question.headers {
            request = request.header(name, value);
        }
        if !question.body.is_empty() {
            request = request.body(question.body);
        }
        let answer = async {
            let answer = request.send().await?;
            Ok::<_, reqwest::Error>(json!({"status": answer.status().as_u16(), "text": answer.text().await?}))
        };
        answer.await.unwrap_or_else(|_| json!({"status": 0, "text": ""}))
    };
    let answers: Vec<Value> = tokio::runtime::Handle::current().block_on(stream::iter(all.into_iter().map(one)).buffered(AT_ONCE).collect());
    Value::from(answers).to_string()
}

/// Where a text of the script is kept. The names come from it.
fn file(app: &App, name: &str) -> PathBuf {
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || ".-".contains(*c)).collect();
    app.paths.data.join("advice").join(format!("{name}.json"))
}

fn keep(app: &App, name: &str, text: &str) {
    let file = file(app, name);
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(&app.paths.data));
    if let Err(e) = crate::config::write_atomic(&file, text.as_bytes()) {
        crate::log!("{}: {e:#}", file.display());
    }
}

fn run(app: &Arc<App>, question: &str) -> Result<Value> {
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(256 << 20);
    runtime.set_max_stack_size(1 << 20);
    let end = Instant::now() + LONGEST;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > end)));
    let said = Context::full(&runtime)?.with(|js| {
        let work = || {
            let (asks, reads, writes) = (app.clone(), app.clone(), app.clone());
            js.globals().set("ask", Function::new(js.clone(), move |all: String| ask_services(&asks, &all))?)?;
            js.globals().set("kept", Function::new(js.clone(), move |name: String| std::fs::read_to_string(file(&reads, &name)).unwrap_or_default())?)?;
            js.globals().set("keep", Function::new(js.clone(), move |name: String, text: String| keep(&writes, &name, &text))?)?;
            js.eval::<(), _>(SCRIPT)?;
            js.eval::<Function, _>(ASK)?.call::<_, Promise>((question,))?.finish::<String>()
        };
        work().catch(&js).map_err(|e| anyhow!("advice.js: {e}"))
    })?;
    Ok(serde_json::from_str(&said)?)
}

/// What the script says. Nothing there is important enough to disturb somebody with an error.
async fn answer(app: &Arc<App>, question: &Value) -> Value {
    let (worker, question) = (app.clone(), question.to_string());
    let said = tokio::task::spawn_blocking(move || run(&worker, &question)).await.unwrap_or_else(|e| Err(e.into()));
    said.unwrap_or_else(|e| {
        crate::log!("{e:#}");
        json!({})
    })
}

/// A new answer, for whoever was told that the kept one is old.
async fn fresh(app: &Arc<App>, mut question: Value) -> Value {
    let one = {
        let mut asking = app.advice.asking.lock().unwrap();
        asking.retain(|_, lock| Arc::strong_count(lock) > 1);
        let name = json!([question["do"], question["id"], question["title"], question["own"]]).to_string();
        asking.entry(name).or_default().clone()
    };
    let _one = one.lock().await;
    // Somebody else may have done it in the meantime.
    let said = answer(app, &question).await;
    if said["old"] != true {
        return said;
    }
    question["fresh"] = true.into();
    if question["do"] == "row" {
        question["seen"] = seen(app, HISTORY).await;
    }
    answer(app, &question).await
}

/// What was watched. The agent says it a moment after the start. Until then it is what it was the last time, and the very first time it is worth waiting for.
async fn seen(app: &App, patience: Duration) -> Value {
    if let Some(told) = app.advice.seen.borrow().clone() {
        return told;
    }
    if let Some(kept) = std::fs::read_to_string(file(app, "seen")).ok().and_then(|text| serde_json::from_str(&text).ok()) {
        return kept;
    }
    let mut news = app.advice.seen.subscribe();
    let told = tokio::time::timeout(patience, news.wait_for(Option::is_some)).await;
    told.ok().and_then(|told| told.ok()?.clone()).unwrap_or(json!([]))
}

/// What is kept, at once. If that is old, `later` gets it and the new answer when there is one.
async fn now_and_later(app: &Arc<App>, question: Value, later: impl FnOnce(&Arc<App>, &Value, &Value) + Send + 'static) -> Value {
    let said = answer(app, &question).await;
    if said["old"] == true {
        let (app, before) = (app.clone(), said.clone());
        tokio::spawn(async move {
            let new = fresh(&app, question).await;
            later(&app, &before, &new);
        });
    }
    said
}

// ---- For the agent ----

impl Advice {
    fn tell(&self, change: impl FnOnce(&mut State)) {
        self.state.send_if_modified(|state| {
            let before = state.clone();
            change(state);
            // The first look counts as news, also when everything is off.
            let news = *state != before || state.revision == 0;
            state.revision += news as u64;
            news
        });
    }
}

/// Follows the settings while Nuvio runs.
pub async fn follow(app: Arc<App>) {
    let mut changes = app.settings.changes();
    let mut before = Value::Null;
    loop {
        let own = own(&app.config());
        if own != before {
            before = own;
            look(&app).await;
        }
        if changes.changed().await.is_err() {
            return;
        }
    }
}

/// Works out what the agent has to know.
async fn look(app: &Arc<App>) {
    let own = own(&app.config());
    let mut rows = Vec::new();
    if own["rows"]["on"] == true {
        use sha2::Digest;
        let sign = hex::encode(sha2::Sha256::digest(json!([own["rows"], own["keys"], own["title"]]).to_string()));
        for mut row in answer(app, &json!({"do": "rows", "own": own})).await["rows"].as_array().cloned().unwrap_or_default() {
            let id = row["id"].as_str().unwrap_or_default().to_string();
            row["mark"] = format!("{}-{}", &sign[..12], app.advice.news.lock().unwrap().get(&id).copied().unwrap_or_default()).into();
            row["address"] = format!("{}/advice/{id}/manifest.json", app.base).into();
            rows.push(row);
        }
    }
    app.advice.tell(|state| {
        state.rows = rows;
        state.titles = own["title"]["on"] == true;
        if own["numbers"]["on"] != true {
            state.numbers = Value::Null;
        } else if state.numbers.is_null() {
            state.numbers = json!([]);
        }
    });
    *app.advice.numbers_asked.lock().unwrap() = None;
    numbers(app).await;
}

/// The numbers next to the title of the first row. They are asked for whenever somebody comes to the home.
async fn numbers(app: &Arc<App>) {
    let own = own(&app.config());
    if own["numbers"]["on"] != true || app.advice.numbers_asked.lock().unwrap().replace(Instant::now()).is_some_and(|at| at.elapsed() < PATIENCE) {
        return;
    }
    let show = |app: &Arc<App>, said: &Value| {
        if said["parts"].is_array() {
            app.advice.tell(|state| state.numbers = said["parts"].clone());
        }
    };
    let said = now_and_later(app, json!({"do": "numbers", "own": own}), move |app, _, new| show(app, new)).await;
    show(app, &said);
}

/// NihongoTracker has a new log, so its numbers are others now.
pub fn logged(app: &Arc<App>) {
    let question = json!({"do": "numbers", "own": own(&app.config()), "fresh": true});
    if question["own"]["numbers"]["on"] == true {
        let app = app.clone();
        tokio::spawn(async move {
            let said = answer(&app, &question).await;
            if said["parts"].is_array() {
                app.advice.tell(|state| state.numbers = said["parts"].clone());
            }
        });
    }
}

/// What the agent asks for.
pub async fn request(app: &Arc<App>, r: &Value) -> Value {
    match r["do"].as_str().unwrap_or_default() {
        // The first question is answered as soon as the settings were looked at.
        "get" => {
            let known = r["after"].as_u64().unwrap_or_default();
            let mut news = app.advice.state.subscribe();
            let state = match tokio::time::timeout(PATIENCE, news.wait_for(|state| state.revision != known)).await {
                Ok(Ok(state)) => state.clone(),
                _ => return json!({}),
            };
            json!({"revision": state.revision, "rows": state.rows, "numbers": state.numbers, "titles": state.titles})
        }
        "home" => {
            numbers(app).await;
            json!({})
        }
        "seen" => {
            keep(app, "seen", &r["titles"].to_string());
            app.advice.seen.send_replace(Some(r["titles"].clone()));
            json!({})
        }
        // A title at Jiten, after a click on its line.
        "open" => {
            let link = r["link"].as_str().unwrap_or_default();
            if link.starts_with("https://jiten.moe/") {
                let _ = crate::requests::open_file(link);
            }
            json!({})
        }
        // The line on its page. With `wait` it is a new one, which can take a moment.
        "title" => {
            let question = json!({"do": "title", "own": own(&app.config()), "title": r["title"]});
            if r["wait"] == true { fresh(app, question).await } else { answer(app, &question).await }
        }
        _ => json!({}),
    }
}

/// A row, the way an addon answers.
pub async fn row(app: &Arc<App>, id: &str) -> Value {
    let has = |said: &Value| said["metas"].as_array().is_some_and(|all| !all.is_empty());
    let name = id.to_string();
    let question = json!({"do": "row", "id": id, "own": own(&app.config()), "seen": seen(app, Duration::ZERO).await});
    let said = now_and_later(app, question, move |app, before, new| {
        // The first time it takes a moment, and the home is there before. Later, a new order can wait for the next start.
        if !has(before) && has(new) {
            *app.advice.news.lock().unwrap().entry(name).or_default() += 1;
            let app = app.clone();
            tokio::spawn(async move { look(&app).await });
        }
    })
    .await;
    json!({"metas": if has(&said) { said["metas"].clone() } else { json!([]) }})
}

// ---- For the settings ----

impl App {
    pub fn advice_known(&self) -> Known {
        let key = self.config().jiten.key.trim().to_string();
        let jiten = self.advice.jiten.lock().unwrap().as_ref().filter(|(of, _)| *of == key).map(|(_, said)| said.clone());
        Known { jiten, level: self.advice.level.lock().unwrap().1.clone() }
    }

    /// Asks whose key it is and what the level is, if somebody looks at the settings and that is not known.
    pub fn ask_advice(self: &Arc<Self>) {
        let own = own(&self.config());
        let key = own["keys"]["jiten"].as_str().unwrap_or_default().to_string();
        let new = !key.is_empty() && self.advice.jiten.lock().unwrap().as_ref().is_none_or(|(of, _)| *of != key);
        if new {
            // Until there is an answer it is the last one that counts, and nobody asks again.
            *self.advice.jiten.lock().unwrap() = Some((key.clone(), Err("One moment".into())));
            let (app, question) = (self.clone(), json!({"do": "account", "service": "jiten", "key": key, "own": own}));
            tokio::spawn(async move {
                let said = answer(&app, &question).await;
                let said = match (said["name"].as_str(), said["problem"].as_str()) {
                    // Not everybody has a name there.
                    (Some("?"), _) => Ok("Connected".into()),
                    (Some(name), _) => Ok(name.to_string()),
                    (_, Some("key")) => Err("Jiten does not accept it".into()),
                    (_, problem) => Err(problem.unwrap_or("Jiten cannot be reached").to_string()),
                };
                *app.advice.jiten.lock().unwrap() = Some((key, said));
                app.settings_changed();
            });
        }
        let asked = json!([own["keys"], own["rows"]["level"]]);
        if own["rows"]["on"] == true && own["rows"]["level"] == "auto" && self.advice.level.lock().unwrap().0 != asked {
            *self.advice.level.lock().unwrap() = (asked.clone(), String::new());
            let app = self.clone();
            tokio::spawn(async move {
                let say = move |app: &Arc<App>, said: &Value| {
                    let text = said["text"].as_str().unwrap_or_default();
                    let mut level = app.advice.level.lock().unwrap();
                    if level.0 == asked && !text.is_empty() && level.1 != text {
                        level.1 = text.into();
                        drop(level);
                        app.settings_changed();
                    }
                };
                let later = say.clone();
                let said = now_and_later(&app, json!({"do": "level", "own": own}), move |app, _, new| later(app, new)).await;
                say(&app, &said);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    #[test]
    fn everything_is_off_by_default() {
        let on = |text: &str| {
            let own = own(&parse(text).unwrap().config);
            [own["rows"]["on"].clone(), own["numbers"]["on"].clone(), own["title"]["on"].clone()]
        };
        assert_eq!(on(""), [false, false, false]);
        // The accounts alone switch nothing on.
        assert_eq!(on("[jiten]\nkey = \"a\"\n[tracking.nihongotracker]\nkey = \"b\""), [false, false, false]);
        let all = "[recommendations]\nenabled = true\n[stats.home]\nenabled = true\n[stats.titles]\nenabled = true\n";
        assert_eq!(on(all), [true, true, true]);
        assert_eq!(on(&format!("[search]\nlanguage = \"zh\"\n{all}")), [false, false, false]);
    }

    #[test]
    fn settings_for_the_script() {
        let own = own(&parse("[recommendations]\nenabled = true\nlevel = \"hard\"\ndifficulty = \"easier\"\ndramas = false\n[stats.home]\ntotal = true").unwrap().config);
        assert_eq!(own["rows"], json!({"on": true, "by": "both", "level": 3, "harder": -1, "from": "jiten", "kinds": ["anime", "film"]}));
        assert_eq!(own["numbers"]["show"], json!(["level", "streak", "week", "total"]));
        assert_eq!(own["title"], json!({"on": false, "show": ["difficulty", "known"], "posters": true}));
    }

    #[test]
    fn the_script_runs() {
        let folder = std::env::temp_dir().join(format!("nuvigo-advice-{}", std::process::id()));
        let paths = crate::paths::Paths { config: folder.clone(), data: folder.clone(), cache: folder.clone(), run: folder.clone() };
        let app = App::new(paths, "http://127.0.0.1:1/x".into(), crate::nuvio::Nuvio::for_tests(crate::nuvio::Version::released("0.1.45")));
        let mut own = own(&parse("[recommendations]\nenabled = true\nby = \"each\"").unwrap().config);
        assert_eq!(run(&app, &json!({"do": "rows", "own": own}).to_string()).unwrap(), json!({"rows": [{"id": "level", "name": "At your level"}, {"id": "seen", "name": "Like what you have watched"}]}));
        // Without a service it says so, and what it keeps is there the next time.
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        own["places"] = json!({"jiten": "http://127.0.0.1:9/a", "nihongotracker": "http://127.0.0.1:9/b", "arm": "http://127.0.0.1:9/c"});
        let row = |fresh: bool| json!({"do": "row", "id": "level", "own": own, "seen": [], "fresh": fresh});
        runtime.block_on(async {
            assert_eq!(answer(&app, &row(false)).await, json!({"metas": [], "old": true}));
            assert_eq!(answer(&app, &row(true)).await["trouble"], json!(["jiten"]));
            assert_eq!(answer(&app, &row(false)).await, json!({"metas": [], "old": false}));
        });
        let _ = std::fs::remove_dir_all(folder);
    }
}
