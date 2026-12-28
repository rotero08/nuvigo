//! What to watch next, how hard the Japanese of a title is, and a few numbers about the learner: rows on Nuvio's home,
//! Jiten next to the rating of IMDb, and numbers next to the title of the first row. All of it is off until somebody
//! switches it on.
//!
//! What is asked and how it is weighed stands in tv/app/advice.js, which all versions of Nuvigo share. Here it runs in a
//! small JavaScript engine, for one question at a time. Nuvio gets the rows like those of an addon (web.rs), and the
//! agent draws the rest (agent/advice/Advice.kt).

use crate::app::App;
use crate::config::{AdviceDifficulty, AdviceFrom, AdviceLevel, Config};
use crate::dict::language::Language;
use crate::tracking::services::own_place;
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
/// As many connections as a browser opens to one place.
const AT_ONCE: usize = 6;

/// What the agent knows. It asks for it with the revision that it has, and gets an answer when there is another one.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    /// 0 until the settings were looked at.
    revision: u64,
    /// With a name, an address, and how often something better has come since Nuvio could load it.
    rows: Vec<Value>,
    /// Null while they are off, and empty until some are known.
    numbers: Value,
    /// What to say about titles, and a sign for the account that this is about. Null while that is off.
    titles: Value,
    /// Which list of all titles there is. Without one it is empty.
    list: String,
}

/// What is in a row, and how often that has changed so that the home has to show it at once.
#[derive(Clone, Debug, Default)]
struct Row {
    titles: Option<Value>,
    made: u32,
    /// It is not what the settings ask for. Something new does not wait for the next start.
    other: bool,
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
    seen: Mutex<Option<Value>>,
    rows: Mutex<HashMap<String, Row>>,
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
            seen: Mutex::default(),
            rows: Mutex::default(),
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
    // The script has the addresses, for all versions. Development builds can use stand-ins.
    let stand_ins = |own: String| ["jiten", "nihongotracker", "titles", "pictures"].map(|name| (name.to_string(), format!("{own}/{name}").into()));
    let places: serde_json::Map<_, _> = own_place().into_iter().flat_map(stand_ins).collect();
    json!({
        "places": places,
        "keys": {"jiten": config.jiten.key.trim(), "nihongotracker": config.tracking.nihongotracker.key.trim()},
        "rows": {
            "on": japanese && r.enabled,
            "show": chosen(&[
                (r.rows.both, "both"),
                (r.rows.level, "level"),
                (r.rows.seen, "seen"),
                (r.rows.beginner, "beginner"),
                (r.rows.easy, "easy"),
                (r.rows.average, "average"),
                (r.rows.hard, "hard"),
                (r.rows.expert, "expert"),
            ]),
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

/// The rows that 0.8.1 has kept lead to large pictures at a place that has none.
fn kept(app: &App, name: &str) -> String {
    std::fs::read_to_string(file(app, name)).ok().filter(|text| !text.contains("https://api.ani.zip/")).unwrap_or_default()
}

fn keep(app: &App, name: &str, text: &str) {
    let file = file(app, name);
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(&app.paths.data));
    if let Err(e) = crate::config::write_atomic(&file, text.as_bytes()) {
        crate::log!("{}: {e:#}", file.display());
    }
}

/// `news` hears of everything that the script keeps, before it has answered.
fn run(app: &Arc<App>, question: &str, news: impl Fn(&str, &str) + 'static) -> Result<Value> {
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(256 << 20);
    runtime.set_max_stack_size(1 << 20);
    let end = Instant::now() + LONGEST;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > end)));
    let said = Context::full(&runtime)?.with(|js| {
        let work = || {
            let (asks, reads, writes) = (app.clone(), app.clone(), app.clone());
            js.globals().set("ask", Function::new(js.clone(), move |all: String| ask_services(&asks, &all))?)?;
            js.globals().set("kept", Function::new(js.clone(), move |name: String| kept(&reads, &name))?)?;
            js.globals().set("keep", Function::new(js.clone(), move |name: String, text: String| {
                keep(&writes, &name, &text);
                news(&name, &text);
            })?)?;
            js.eval::<(), _>(SCRIPT)?;
            js.eval::<Function, _>(ASK)?.call::<_, Promise>((question,))?.finish::<String>()
        };
        work().catch(&js).map_err(|e| anyhow!("advice.js: {e}"))
    })?;
    Ok(serde_json::from_str(&said)?)
}

/// What the script says. Nothing there is important enough to disturb somebody with an error.
async fn answer(app: &Arc<App>, question: &Value) -> Value {
    listen(app, question, |_, _| {}).await
}

async fn listen(app: &Arc<App>, question: &Value, news: impl Fn(&str, &str) + Send + 'static) -> Value {
    let (worker, question) = (app.clone(), question.to_string());
    let said = tokio::task::spawn_blocking(move || run(&worker, &question, news)).await.unwrap_or_else(|e| Err(e.into()));
    said.unwrap_or_else(|e| {
        crate::log!("{e:#}");
        json!({})
    })
}

/// A new answer, for whoever was told that the kept one is old.
async fn fresh(app: &Arc<App>, mut question: Value) -> Value {
    let _one = alone(app, &question).lock_owned().await;
    // Somebody else may have done it in the meantime.
    let said = answer(app, &question).await;
    if said["old"] != true {
        return said;
    }
    question["fresh"] = true.into();
    answer(app, &question).await
}

/// The same question is asked once at a time.
fn alone(app: &App, question: &Value) -> Arc<tokio::sync::Mutex<()>> {
    let mut asking = app.advice.asking.lock().unwrap();
    asking.retain(|_, lock| Arc::strong_count(lock) > 1);
    asking.entry(json!([question["do"], question["title"], question["own"]]).to_string()).or_default().clone()
}

/// What was watched. The agent says it a moment after the start. Until then it is what it was the last time.
fn seen(app: &App) -> Value {
    if let Some(told) = app.advice.seen.lock().unwrap().clone() {
        return told;
    }
    std::fs::read_to_string(file(app, "seen")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(json!([]))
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
    let (rows, titles) = (own["rows"]["on"] == true, own["title"]["on"] == true);
    app.advice.tell(|state| {
        state.titles = if titles { json!({"show": own["title"]["show"], "posters": own["title"]["posters"], "of": sign(&own["keys"])}) } else { Value::Null };
        if own["numbers"]["on"] != true {
            state.numbers = Value::Null;
        } else if state.numbers.is_null() {
            state.numbers = json!([]);
        }
    });
    *app.advice.numbers_asked.lock().unwrap() = None;
    let numbers = async { numbers(app).await };
    let rest = async {
        // Nothing can be said without the list of all titles, so the very first time that comes before the rows.
        if rows || titles {
            list(app, &own).await;
        }
        if rows { recommend(app, &own).await } else { app.advice.tell(|state| state.rows.clear()) }
    };
    tokio::join!(numbers, rest);
}

/// A short sign for something that nobody else should read.
fn sign(value: &Value) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(value.to_string()))[..12].to_string()
}

/// Loads the list of all titles, if there is none or a newer one.
async fn list(app: &Arc<App>, own: &Value) {
    let question = json!({"do": "list", "own": own});
    let tell = |app: &Arc<App>, said: &Value| {
        if said["count"].as_u64().unwrap_or_default() > 0 {
            app.advice.tell(|state| state.list = said["made"].as_str().unwrap_or_default().into());
        }
    };
    let said = now_and_later(app, question.clone(), move |app, _, new| tell(app, new)).await;
    tell(app, &said);
    if said["count"] == 0 {
        // The same question waits for the one that is on its way.
        tell(app, &fresh(app, question).await);
    }
}

/// Has the rows made: at once with what is known, and then new ones for those that are old.
async fn recommend(app: &Arc<App>, own: &Value) {
    let mut question = json!({"do": "rows", "own": own, "seen": seen(app)});
    let said = answer(app, &question).await;
    let rows = said["rows"].as_array().cloned().unwrap_or_default();
    for row in &rows {
        show(app, row["id"].as_str().unwrap_or_default(), &row["metas"], Some(row["other"] == true));
    }
    tell_rows(app, &rows);
    if said["old"] != true {
        return;
    }
    let app = app.clone();
    let own = own.clone();
    tokio::spawn(async move {
        let _one = alone(&app, &json!({"do": "rows"})).lock_owned().await;
        if self::own(&app.config()) != own {
            return;
        }
        question["fresh"] = true.into();
        let (worker, before) = (app.clone(), own.clone());
        listen(&app, &question, move |name, text| {
            // Each row is there as soon as it is made. Those for settings from before are of no use any more.
            if let (Some(id), Ok(kept)) = (name.strip_prefix("row."), serde_json::from_str::<Value>(text))
                && self::own(&worker.config()) == before
            {
                show(&worker, id, &kept["metas"], None);
                tell_rows(&worker, &rows);
            }
        })
        .await;
        // From now on something new waits for the next start.
        for row in app.advice.rows.lock().unwrap().values_mut() {
            row.other = false;
        }
    });
}

/// Keeps what is in a row, for Nuvio and for the agent. With `other` it is the first answer for these settings.
fn show(app: &App, id: &str, titles: &Value, other: Option<bool>) {
    let mut rows = app.advice.rows.lock().unwrap();
    let row = rows.entry(id.into()).or_default();
    let new = row.titles.as_ref() != Some(titles);
    if new && row.titles.is_some() && (row.other || other == Some(true)) {
        row.made += 1;
    }
    row.other = other.unwrap_or(row.other);
    if new {
        row.titles = Some(titles.clone());
    }
}

/// Tells the agent which rows there are, and which of them have something better.
fn tell_rows(app: &App, rows: &[Value]) {
    let known = app.advice.rows.lock().unwrap();
    let rows = rows.iter().map(|row| {
        let id = row["id"].as_str().unwrap_or_default();
        json!({"id": id, "name": row["name"], "address": format!("{}/advice/{id}/manifest.json", app.base), "made": known.get(id).map_or(0, |row| row.made)})
    });
    let rows = rows.collect();
    drop(known);
    app.advice.tell(|state| state.rows = rows);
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
            json!({"revision": state.revision, "rows": state.rows, "numbers": state.numbers, "titles": state.titles, "list": state.list})
        }
        "home" => {
            numbers(app).await;
            json!({})
        }
        "seen" => {
            keep(app, "seen", &r["titles"].to_string());
            let before = app.advice.seen.lock().unwrap().replace(r["titles"].clone());
            let own = own(&app.config());
            // Until now the rows may have been made without knowing it.
            if own["rows"]["on"] == true && before.as_ref() != Some(&r["titles"]) {
                recommend(app, &own).await;
            }
            json!({})
        }
        // The list of all titles, and how much of some of them somebody knows. Without a question it is what is kept of that.
        "list" => std::fs::read_to_string(file(app, "list")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(json!({})),
        "known" => answer(app, &json!({"do": "known", "own": own(&app.config()), "decks": r["decks"], "fresh": r["decks"].is_array()})).await,
        "row" => row(app, r["id"].as_str().unwrap_or_default()).await,
        // A title at Jiten, after a click on its line.
        "open" => {
            let link = r["link"].as_str().unwrap_or_default();
            if link.starts_with("https://jiten.moe/") {
                let _ = crate::requests::open_file(link);
            }
            json!({})
        }
        // What else to say on its page. With `wait` it is a new one, which can take a moment.
        "title" => {
            let question = json!({"do": "title", "own": own(&app.config()), "title": r["title"]});
            if r["wait"] == true { fresh(app, question).await } else { answer(app, &question).await }
        }
        _ => json!({}),
    }
}

/// A row, the way an addon answers.
pub async fn row(app: &Arc<App>, id: &str) -> Value {
    let titles = || app.advice.rows.lock().unwrap().get(id).and_then(|row| row.titles.clone());
    if own(&app.config())["rows"]["on"] == true {
        // Nuvio can be there before the settings were looked at.
        let mut news = app.advice.state.subscribe();
        let _ = tokio::time::timeout(PATIENCE, news.wait_for(|_| titles().is_some())).await;
    }
    json!({"metas": titles().unwrap_or(json!([]))})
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
        assert_eq!(own["rows"], json!({"on": true, "show": ["both", "level"], "level": 3, "harder": -1, "from": "jiten", "kinds": ["anime", "film"]}));
        assert_eq!(own["numbers"]["show"], json!(["level", "streak", "week", "total"]));
        assert_eq!(own["title"], json!({"on": false, "show": ["difficulty", "known"], "posters": true}));
        // An address that is not its own would be a second one to look after.
        assert_eq!(own["places"], json!({}));
    }

    #[test]
    fn the_script_runs() {
        let folder = std::env::temp_dir().join(format!("nuvigo-advice-{}", std::process::id()));
        let paths = crate::paths::Paths { config: folder.clone(), data: folder.clone(), cache: folder.clone(), run: folder.clone() };
        let app = App::new(paths, "http://127.0.0.1:1/x".into(), crate::nuvio::Nuvio::for_tests(crate::nuvio::Version::released("0.1.45")));
        let mut own = own(&parse("[recommendations]\nenabled = true\n[recommendations.rows]\nboth = false\neasy = true").unwrap().config);
        own["places"] = json!({"jiten": "http://127.0.0.1:9/a", "nihongotracker": "http://127.0.0.1:9/b", "titles": "http://127.0.0.1:9/c"});
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let rows = |fresh: bool| json!({"do": "rows", "own": own, "seen": [], "fresh": fresh});
        runtime.block_on(async {
            // Without the list there is nothing to recommend.
            let said = answer(&app, &rows(false)).await;
            assert_eq!(said["rows"][0], json!({"id": "level", "name": "For your level", "metas": [], "old": true, "other": true}));
            assert_eq!(said["rows"][1]["name"], "Easy Japanese");
            // With it a row for a difficulty needs nobody, and it is there before the answer.
            let deck = |i: u32| (i % 5 * 100 + 20).to_string();
            let all = |what: &dyn Fn(u32) -> String| (1..=40).map(what).collect::<Vec<_>>().join(",");
            let same = |value: &'static str| all(&move |_| value.to_string());
            keep(&app, "list", &format!(
                r#"{{"made":"today","deck":[{}],"kind":[{one}],"film":[{zero}],"hard":[{}],"words":[{one}],"speed":[{zero}],"year":[{zero}],"rating":[{one}],"lists":[{one}],"imdb":[{}],"tmdb":[{zero}],"anilist":[{zero}],"mal":[{zero}],"kitsu":[{zero}],"anidb":[{zero}],"names":[{}],"cover":[{none}],"later":[{zero}],"art":[{both}]}}"#,
                all(&|i| i.to_string()), all(&deck), all(&|i| (1000 + i).to_string()), all(&|i| format!(r#""Title {i}""#)), one = same("1"), zero = same("0"), both = same("3"), none = same(r#""""#),
            ));
            let (told, heard) = std::sync::mpsc::channel();
            let said = listen(&app, &rows(true), move |name, _| drop(told.send(name.to_string()))).await;
            assert_eq!(said["rows"][1]["metas"].as_array().unwrap().len(), 8);
            // Each brings its large picture and its logo along, from where titles/build.py has found them.
            let first = &said["rows"][1]["metas"][0];
            let at = |what: &str| json!(format!("https://images.metahub.space/{what}/medium/{}/img", first["id"].as_str().unwrap()));
            assert_eq!([&first["background"], &first["logo"]], [&at("background"), &at("logo")]);
            // What 0.8.1 has kept is made anew.
            let row = std::fs::read_to_string(file(&app, "row.easy")).unwrap();
            keep(&app, "row.easy", &row.replace("images.metahub.space", "api.ani.zip"));
            assert_eq!(answer(&app, &rows(false)).await["rows"][1]["metas"][0]["background"], at("background"));
            assert!(heard.try_iter().any(|name| name == "row.easy"));
        });
        let _ = std::fs::remove_dir_all(folder);
    }
}
