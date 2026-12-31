//! What the script in the player can ask for.

use crate::anki::{self, Connection};
use crate::app::{App, Lookup, Playing};
use crate::audio::Recording;
use crate::cards::{Builder, Capture, Draft, Moment, Subject, placeholder};
use crate::config::{AnkiProfile, CardModel, KeyValue};
use crate::dict::language::Language;
use crate::dict::search::Definition;
use crate::media::{Clip, Temporary, temporary};
use crate::player::{Player, Slot};
use anyhow::{Context, Result, bail};
use md5::Digest;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What has to happen in the order of the requests, before `handle`, which can overtake itself.
pub fn note(app: &App, command: &str, r: &Value) {
    if command == "dock"
        && let Some(player) = app.player()
    {
        let size = r["size"].as_f64().unwrap_or(0.0).clamp(0.0, 0.8);
        let (left, right) = if r["side"] == "left" { (size, 0.0) } else { (0.0, size) };
        player.want_room(left, right);
    }
}

pub async fn handle(app: &Arc<App>, command: &str, r: &Value) -> Result<Value> {
    let text = |key: &str| r[key].as_str().unwrap_or_default();
    let player = || app.player().context("nothing is playing");
    match command {
        "settings" => return Ok(crate::settings::handle(app, &r["request"]).await),
        "shown" => drop(app.lookup(r["lookup"].as_u64().unwrap_or(0))),
        "check" => return check(app, r).await,
        "add" => return add(app, r).await,
        "browse" => return browse(app, r).await,
        "recordings" => {
            let (config, term, reading) = (app.config(), text("term"), text("reading"));
            let page = config.website().map(|website| crate::audio::fill(&website, config.search.language, term, reading));
            return Ok(json!({"recordings": app.audio.list(&config.sources(), config.search.language, term, reading).await, "website": page}));
        }
        "play" => return play(app, r).await,
        "pause" => player()?.mpv.set("pause", r["value"].as_bool().unwrap_or(true)).await?,
        "seek" => {
            let to = r["to"].as_f64().context("no position")?;
            player()?.mpv.command(json!(["seek", to.max(0.0), "absolute+exact"])).await?;
        }
        "step" => {
            player()?.step(&app.config(), r["by"].as_i64().unwrap_or(1)).await?;
        }
        "replay" => player()?.replay(&app.config()).await?,
        "second" => player()?.choose_second(app, r).await?,
        "first" => player()?.mpv.set("sid", r["track"].as_i64().map_or(json!("no"), |t| json!(t))).await?,
        "swap" => player()?.swap().await?,
        "lines" => {
            let config = app.config();
            return Ok(json!(player()?.lines(app, slot(app, r), &config).await));
        }
        "context" => {
            let lines: Vec<(f64, f64, String)> = serde_json::from_value(r["lines"].clone())?;
            player()?.set_context(slot(app, r), lines);
        }
        "copy" => {
            let (app, text) = (app.clone(), text("text").to_string());
            tokio::task::spawn_blocking(move || app.copy(&text)).await??;
        }
        "set" => set(app, text("setting"), &r["value"])?,
        "key" => {
            let config = app.config();
            let Some(KeyValue::Commands(commands)) = config.keys.get("mpv") else { bail!("no such key") };
            player()?.mpv.raw(commands.get(text("key")).context("no such key")?)?;
        }
        "now" => *app.playing.lock().unwrap() = Playing { show: text("show").into(), episode: text("episode").into() },
        "profile" => return next_profile(app),
        "hide" => {
            {
                let mut hidden = app.hidden.lock().unwrap();
                let slot = slot(app, r) as usize;
                hidden[slot] = !hidden[slot];
            }
            app.send(&json!({"type": "hidden", "hidden": *app.hidden.lock().unwrap()}));
        }
        // Makes room for the subtitle list or the settings next to the video.
        "dock" => player()?.make_room().await?,
        "link" => {
            let url = text("url");
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                bail!("not a web address");
            }
            open_file(url)?;
        }
        "tracking" => return Ok(crate::tracking::describe(app)),
        "track" => crate::tracking::by_hand(app, r["whole"] == true)?,
        "folder" => open_file(app.paths.inbox())?,
        "starter" => starter(app)?,
        "ocr" => return ocr(app, r).await,
        "open-config" => open_file(app.paths.config_file())?,
        "repair" => {
            let app = app.clone();
            tokio::task::spawn_blocking(move || crate::settings::updates::copy_prompt(&app)).await??;
        }
        "log" => crate::log!("page: {}", text("text")),
        other => bail!("unknown request \"{other}\""),
    }
    Ok(Value::Null)
}

/// The subtitle that the page means. When it does not say it, that is the one in the language that is learned.
fn slot(app: &App, r: &Value) -> Slot {
    match r["slot"].as_str() {
        Some("primary") => Slot::Primary,
        Some("secondary") => Slot::Secondary,
        _ => app.player().map_or(Slot::Primary, |p| p.learned(&app.config())),
    }
}

// ---- Lookups ----

/// `{text, index, slot}` for a point in a subtitle, `{query}` for a typed or nested word. The pointer is resting there, so
/// nothing else is done first.
pub async fn search(app: &Arc<App>, r: &Value) -> Result<Arc<Lookup>> {
    let config = app.config();
    let typed = r["query"].as_str();
    let (sentence, at) = match typed {
        Some(_) => (String::new(), 0),
        None => (r["text"].as_str().context("no text")?.to_string(), r["index"].as_u64().unwrap_or(0) as usize),
    };
    let wanted: String = match typed {
        // Written in letters: read as romaji.
        Some(q) if r["typed"] == true && config.search.language == Language::Japanese => crate::dict::text::from_romaji(q.trim()),
        Some(q) => q.trim().to_string(),
        None => sentence.clone(),
    };
    let (worker, config2) = (app.clone(), config.clone());
    let nested = typed.is_some();
    let found = tokio::task::spawn_blocking(move || {
        if nested { worker.library.search(&wanted, &config2, &worker.base) } else { worker.library.search_at(&wanted, at, &config2, &worker.base) }
    })
    .await??;

    let mut moment = moment(app, slot(app, r));
    match typed {
        None => {
            if moment.sentence != sentence {
                moment.time = None;
                moment.sentence = sentence;
            }
            moment.at = at;
        }
        Some(q) => {
            // The word may still be somewhere in the line that is showing.
            let place = moment.sentence.find(q.trim()).filter(|_| !q.trim().is_empty());
            moment.at = place.map_or(usize::MAX, |b| moment.sentence[..b].chars().count());
            moment.from = moment.at;
        }
    }
    Ok(app.remember(found, moment))
}

fn moment(app: &App, slot: Slot) -> Moment {
    let playing = app.playing.lock().unwrap().clone();
    let mut out = Moment { show: playing.show, episode: playing.episode, slot, ..Moment::default() };
    if let Some(player) = app.player() {
        let line = player.line(slot);
        out.sentence = line.text;
        out.time = line.time;
        out.sentence2 = player.line(slot.other()).text;
    }
    out
}

/// Added when the card is made: lines can be selected after the lookup.
fn with_context(player: Option<&Arc<Player>>, moment: &mut Moment) {
    let Some(player) = player else { return };
    let join = |lines: &[(f64, f64, String)]| lines.iter().map(|l| l.2.as_str()).collect::<Vec<_>>().join("\n");
    let first = player.context(moment.slot);
    moment.context = join(&first);
    let start = first.iter().map(|l| l.0).reduce(f64::min);
    let end = first.iter().map(|l| l.1).reduce(f64::max);
    moment.context_time = start.zip(end);
    let mut second = player.context(moment.slot.other());
    if second.is_empty() {
        // Nothing chosen there: the translation of the chosen lines is what plays at the same time.
        if let Some((start, end)) = moment.context_time {
            second = player.context_overlap(moment.slot.other(), start, end);
        }
    }
    moment.context2 = join(&second);
}

// ---- Cards ----

fn profile(app: &App) -> Result<(AnkiProfile, crate::config::Anki)> {
    let config = app.config();
    if !config.anki.enabled {
        bail!("cards are off. Set anki.enabled = true in config.toml");
    }
    let profile = config.anki_profile().cloned().with_context(|| format!("there is no Anki profile called \"{}\"", config.anki.profile))?;
    Ok((profile, config.anki.clone()))
}

struct Request<'a> {
    lookup: &'a Lookup,
    term: Option<usize>,
    kana: bool,
    /// Ids of the ticked definitions, None for the defaults.
    definitions: Option<Vec<(String, u32)>>,
    selection: Vec<String>,
}

impl Request<'_> {
    fn draft(&self, app: &App, profile: &AnkiProfile, moment: &Moment) -> Result<(Draft, CardModel)> {
        let config = app.config();
        let mut moment = moment.clone();
        let model = if self.term.is_some() { &profile.term } else { &profile.kanji };
        if model.deck.is_empty() || model.model.is_empty() {
            bail!("the Anki profile \"{}\" has no deck or note type for this kind of card", config.anki.profile);
        }
        if moment.at == usize::MAX {
            // Not in the sentence: all of it goes before the word.
            moment.at = moment.sentence.chars().count();
        } else {
            let term = self.term.and_then(|t| self.lookup.found.terms.get(t));
            if let Some(term) = term {
                moment.at = moment.from + term.start;
            }
            moment.length = span(&moment.sentence, moment.at, term.map_or(1, |t| t.length));
        }
        let builder = Builder { library: &app.library, profile, media: &config.media, moment: &moment };
        let draft = match self.term {
            Some(index) => {
                let term = self.lookup.found.terms.get(index).context("this word is gone")?;
                let ticked = |d: &&Definition| match &self.definitions {
                    Some(ids) => ids.iter().any(|(dictionary, id)| *dictionary == d.dictionary && *id == d.id),
                    None => d.on_card,
                };
                let definitions = term.definitions.iter().filter(ticked).collect();
                builder.build(model, &Subject::Term { term, definitions, kana: self.kana, selection: &self.selection })
            }
            None => builder.build(model, &Subject::Kanji(self.lookup.found.kanji.as_ref().context("this kanji is gone")?)),
        };
        Ok((draft, model.clone()))
    }
}

/// How far `length` characters reach in the sentence, whose line breaks were not part of the search.
fn span(sentence: &str, at: usize, length: usize) -> usize {
    let mut left = length;
    sentence
        .chars()
        .skip(at)
        .take_while(|c| {
            left > 0 && {
                left -= (*c != '\n') as usize;
                true
            }
        })
        .count()
}

fn without_captures(draft: &Draft) -> std::collections::BTreeMap<String, String> {
    let clean = |text: &str| (0..draft.captures.len()).fold(text.to_string(), |t, i| t.replace(&placeholder(i), ""));
    draft.fields.iter().map(|(k, v)| (k.clone(), clean(v))).collect()
}

/// Which words of a lookup are not in Anki yet, each written normally and in kana. Nothing while Anki is closed.
async fn check(app: &Arc<App>, r: &Value) -> Result<Value> {
    let (profile, settings) = profile(app)?;
    let lookup = app.lookup(r["lookup"].as_u64().unwrap_or(0)).context("this search is gone")?;
    let moment = lookup.moment();
    if let Some(player) = app.player() {
        // A card can follow, and by then the video may be somewhere else.
        let (app, lookup) = (app.clone(), lookup.clone());
        tokio::spawn(async move {
            player.time_line(&app.config(), moment.slot).await;
            lookup.say_when(&player.line(moment.slot));
        });
    }
    let connection = Connection { http: &app.http, settings: &settings };
    let mut notes = Vec::new();
    let mut kinds: Vec<(Option<usize>, bool)> = Vec::new();
    for (i, term) in lookup.found.terms.iter().enumerate() {
        kinds.push((Some(i), false));
        if !term.reading.is_empty() {
            kinds.push((Some(i), true));
        }
    }
    if lookup.found.kanji.is_some() && !profile.kanji.fields.is_empty() {
        kinds.push((None, false));
    }
    for &(term, kana) in &kinds {
        let request = Request { lookup: &lookup, term, kana, definitions: None, selection: Vec::new() };
        let (draft, model) = request.draft(app, &profile, &moment)?;
        let mut fields = without_captures(&draft);
        // Long definitions are not needed to find duplicates.
        for value in fields.values_mut().filter(|v| v.len() > 20_000) {
            *value = "…".into();
        }
        notes.push(anki::note(&profile, &model, &fields, &[]));
    }
    let (can, tags) = tokio::join!(connection.can_add(notes), connection.tags(&profile, &moment.show, &moment.episode));
    let can = match can {
        Err(e) if e.is::<anki::Closed>() => return Ok(Value::Null),
        can => can?,
    };
    // Where the user gives this show a name of its own.
    let show = moment.show.trim();
    let naming = (!show.is_empty() && crate::tags::depend(&profile.tags)).then(|| crate::edit::name(&["anki", "shows", show]));
    let mut terms = vec![json!({"word": false, "kana": false}); lookup.found.terms.len()];
    let mut kanji = Value::Null;
    for ((term, kana), ok) in kinds.into_iter().zip(can) {
        match term {
            Some(i) => terms[i][if kana { "kana" } else { "word" }] = ok.into(),
            None => kanji = ok.into(),
        }
    }
    Ok(json!({"terms": terms, "kanji": kanji, "tags": tags, "naming": naming}))
}

async fn add(app: &Arc<App>, r: &Value) -> Result<Value> {
    let (profile, settings) = profile(app)?;
    let lookup = app.lookup(r["lookup"].as_u64().unwrap_or(0)).context("this search is gone")?;
    let player = app.player();
    let term = r["term"].as_u64().map(|t| t as usize);
    let request = Request {
        lookup: &lookup,
        term,
        kana: r["kana"] == true,
        definitions: serde_json::from_value(r["definitions"].clone()).ok(),
        selection: serde_json::from_value(r["selection"].clone()).unwrap_or_default(),
    };
    let mut moment = lookup.moment();
    with_context(player.as_ref(), &mut moment);
    if let Some(player) = &player {
        moment.position = player.mpv.get_f64("time-pos").await;
    }
    let worker = app.clone();
    moment.clipboard = tokio::task::spawn_blocking(move || worker.pasted()).await.unwrap_or_default();

    let (draft, model) = request.draft(app, &profile, &moment)?;
    let connection = Connection { http: &app.http, settings: &settings };
    let mut fields = without_captures(&draft);
    if !connection.can_add(vec![anki::note(&profile, &model, &fields, &[])]).await?.first().copied().unwrap_or(false) {
        // Adding it gives the reason.
        connection.add(anki::note(&profile, &model, &fields, &[])).await?;
        return Ok(json!({"problems": []}));
    }

    let recording: Option<Recording> = serde_json::from_value(r["recording"].clone()).ok();
    let word = term.and_then(|t| lookup.found.terms.get(t));
    let captures = draft
        .captures
        .iter()
        .map(|c| capture(app, player.as_ref(), c, word.map(|t| (t.expression.as_str(), t.reading.as_str())), recording.as_ref()));
    let files = futures_util::future::join_all(captures).await;
    let mut problems = draft.problems.clone();
    fields = draft.fields.clone();
    for (i, file) in files.into_iter().enumerate() {
        let stored = match file {
            Ok(file) => store(&connection, &file).await,
            Err(e) => Err(e),
        };
        let tag = stored.unwrap_or_else(|e| {
            let what = match &draft.captures[i] {
                Capture::WordAudio => "word audio",
                Capture::Clip(c) if c.video.is_some() => "video clip",
                Capture::Clip(_) => "sentence audio",
                Capture::Screenshot { .. } => "picture",
            };
            crate::log!("no {what}: {e:#}");
            problems.push(format!("no {what}: {e:#}"));
            String::new()
        });
        for value in fields.values_mut() {
            *value = value.replace(&placeholder(i), &tag);
        }
    }
    for picture in &draft.pictures {
        let (worker, p) = (app.clone(), picture.clone());
        let data = tokio::task::spawn_blocking(move || worker.library.by_key(&p.dictionary).and_then(|d| d.media(&p.path))).await?;
        if let Some(data) = data {
            connection.store(&picture.name, &data).await?;
        }
    }
    let tags = connection.tags(&profile, &moment.show, &moment.episode).await;
    let id = connection.add(anki::note(&profile, &model, &fields, &tags)).await?;
    Ok(json!({"note": id, "problems": problems, "tags": tags}))
}

/// A file made for a card, or one that is kept.
enum File {
    Made(Temporary),
    Kept(PathBuf),
}

async fn capture(app: &App, player: Option<&Arc<Player>>, what: &Capture, word: Option<(&str, &str)>, chosen: Option<&Recording>) -> Result<File> {
    let config = app.config();
    if *what == Capture::WordAudio {
        let (term, reading) = word.context("not a word")?;
        if let Some(chosen) = chosen {
            return Ok(File::Kept(app.audio.fetch(chosen).await?));
        }
        return Ok(File::Kept(app.audio.first(&config.sources(), config.search.language, term, reading).await?.1));
    }
    let player = player.context("nothing is playing")?;
    let clip = Clip { mpv: &player.mpv, libmpv: &player.libmpv, nuvio: &app.nuvio, paths: &app.paths, settings: &config.media };
    Ok(File::Made(match what {
        Capture::Clip(options) => clip.capture(options).await?,
        Capture::Screenshot { subtitles, max_width, max_height, keep_ratio } => clip.screenshot(*subtitles, *max_width, *max_height, *keep_ratio).await?,
        Capture::WordAudio => unreachable!("handled above"),
    }))
}

/// Puts a file into Anki and returns what shows it on a card.
async fn store(connection: &Connection<'_>, file: &File) -> Result<String> {
    let path = match file {
        File::Made(t) => &t.0,
        File::Kept(p) => p,
    };
    let data = tokio::fs::read(path).await?;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    let name = format!("nuvigo_{}.{extension}", hex::encode(md5::Md5::digest(&data)));
    let name = connection.store(&name, &data).await?;
    Ok(if matches!(extension, "png" | "jpg" | "webp") {
        format!("<img src=\"{name}\">")
    } else {
        format!("[sound:{name}]")
    })
}

async fn browse(app: &Arc<App>, r: &Value) -> Result<Value> {
    let (profile, settings) = profile(app)?;
    let lookup = app.lookup(r["lookup"].as_u64().unwrap_or(0)).context("this search is gone")?;
    let connection = Connection { http: &app.http, settings: &settings };
    let term = r["term"].as_u64().map(|t| t as usize);
    let model = if term.is_some() { &profile.term } else { &profile.kanji };
    let words: Vec<&str> = match term {
        Some(t) => {
            let t = lookup.found.terms.get(t).context("this word is gone")?;
            [t.expression.as_str(), t.reading.as_str()].into_iter().filter(|w| !w.is_empty()).collect()
        }
        None => vec![lookup.found.kanji.as_ref().context("this kanji is gone")?.character.as_str()],
    };
    let field = connection.first_field(&model.model).await?;
    connection.browse(model, &profile, &field, &words).await?;
    Ok(Value::Null)
}

// ---- The rest ----

/// Plays one recording, or the first one that exists. Answers with its name.
async fn play(app: &Arc<App>, r: &Value) -> Result<Value> {
    let config = app.config();
    let libmpv = app.player().map_or_else(|| "libmpv.so.2".into(), |p| p.libmpv.clone());
    if let Ok(recording) = serde_json::from_value::<Recording>(r["recording"].clone()) {
        app.audio.play(&recording, config.audio.volume, &libmpv, app).await?;
        return Ok(json!(recording.name));
    }
    let (term, reading) = (r["term"].as_str().unwrap_or_default(), r["reading"].as_str().unwrap_or_default());
    let (recording, _) = app.audio.first(&config.sources(), config.search.language, term, reading).await?;
    app.audio.play(&recording, config.audio.volume, &libmpv, app).await?;
    Ok(json!(recording.name))
}

/// Only settings that have a key or a button in the player.
fn set(app: &Arc<App>, setting: &str, value: &Value) -> Result<()> {
    const NUMBERS: [&str; 4] = ["subtitle.primary.size", "subtitle.primary.offset", "subtitle.secondary.size", "subtitle.secondary.offset"];
    const SWITCHES: [&str; 5] =
        ["subtitle.pause-at-end", "subtitle.primary.furigana", "subtitle.secondary.furigana", "subtitle-list.ignore-whitespace", "subtitle-list.search-seeks"];
    const WORDS: [&str; 2] = ["subtitle.primary.visibility", "subtitle.secondary.visibility"];
    let value: toml_edit::Value = match value {
        Value::Number(n) if NUMBERS.contains(&setting) => ((n.as_f64().unwrap_or_default().clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0).into(),
        Value::Bool(b) if SWITCHES.contains(&setting) => (*b).into(),
        Value::String(s) if WORDS.contains(&setting) => s.as_str().into(),
        _ => bail!("{setting} cannot be changed from the player"),
    };
    app.change_setting(setting, value)
}

fn next_profile(app: &Arc<App>) -> Result<Value> {
    let config = app.config();
    let names: Vec<&String> = config.anki.profiles.keys().collect();
    let at = names.iter().position(|n| **n == config.anki.profile).map_or(0, |i| i + 1);
    let next = names.get(at % names.len().max(1)).context("there are no Anki profiles")?;
    app.change_setting("anki.profile", next.as_str().into())?;
    Ok(json!(next))
}

/// The free dictionaries, for the button that shows when there are none.
fn starter(app: &Arc<App>) -> Result<()> {
    crate::settings::jobs::free_dictionaries(app)?;
    let config = app.config();
    let offer = crate::dict::free::starter(config.search.language, &config.dictionaries.explained_in);
    app.toast("info", format!("Downloading {}", offer.title));
    Ok(())
}

/// Reads the text in a part of the picture. The rectangle is in fractions of the video.
async fn ocr(app: &Arc<App>, r: &Value) -> Result<Value> {
    let player = app.player().context("nothing is playing")?;
    let shot = temporary(&app.paths.cache, "png");
    let part = |k: &str| r[k].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
    let window = [part("x"), part("y"), part("w"), part("h")];
    // The video's own picture is the sharpest. Subtitles that are pictures are not in it, nor is what is beside the video.
    let video = in_video(&player.mpv.get("osd-dimensions").await.unwrap_or_default(), window).filter(|_| !player.shows_picture_subtitle());
    player
        .mpv
        .slow_command(json!(["screenshot-to-file", shot.0, if video.is_some() { "video" } else { "window" }]), std::time::Duration::from_secs(15))
        .await?;
    app.send(&json!({"type": "picture-taken"}));
    let [x, y, w, h] = video.unwrap_or(window);
    let cut = temporary(&app.paths.cache, "png");
    let (from, to) = (shot.0.clone(), cut.0.clone());
    tokio::task::spawn_blocking(move || -> Result<()> {
        let image = image::open(from)?;
        let at = |f: f64, size: u32| (f * size as f64) as u32;
        let (iw, ih) = (image.width(), image.height());
        image.crop_imm(at(x, iw), at(y, ih), at(w, iw).max(8), at(h, ih).max(8)).save(to)?;
        Ok(())
    })
    .await??;
    let config = app.config();
    let text = match config.ocr.command.split_first() {
        Some((program, arguments)) => read_by(program, arguments, &cut.0).await?,
        None => {
            let (language, folder) = (config.search.language, get_reader(app).await?);
            let picture = cut.0.clone();
            tokio::task::spawn_blocking(move || crate::ocr::read(&image::open(picture)?.into_rgb8(), language, &folder)).await??
        }
    };
    if text.is_empty() {
        bail!("no text there");
    }
    Ok(json!(text))
}

/// The folder with what reads the language that is learned. It is downloaded when it is needed for the first time.
async fn get_reader(app: &Arc<App>) -> Result<PathBuf> {
    let folder = app.paths.data.join("readers");
    let language = app.config().search.language;
    let missing = crate::ocr::missing(&folder, language);
    if missing.is_empty() {
        return Ok(folder);
    }
    let (name, _) = crate::ocr::reader(language);
    let all: u64 = missing.iter().map(|f| f.size).sum();
    let job = app.begin("reader", &format!("Downloading {name}"))?;
    app.toast("info", format!("Downloading {name}, {} MB. This is only once.", all.div_ceil(1_000_000)));
    let got = async {
        std::fs::create_dir_all(&folder)?;
        let mut before = 0;
        for file in missing {
            let part = folder.join(format!("{}.part", file.name));
            let say = |percent: u64| job.say(&format!("Downloading {name}: {} %", (before + file.size * percent / 100) * 100 / all));
            crate::github::download_from(&app.http, file.url, name, file.sha256, &part, &say).await?;
            std::fs::rename(&part, folder.join(file.name))?;
            before += file.size;
        }
        Ok(())
    }
    .await;
    match got {
        Ok(()) => job.end(Ok(format!("{name} is ready"))),
        // Whoever asked is told about it.
        Err(error) => {
            drop(job);
            return Err(error);
        }
    }
    Ok(folder)
}

/// The text that another program reads in the picture.
async fn read_by(program: &str, arguments: &[String], picture: &Path) -> Result<String> {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        tokio::process::Command::new(crate::app::expand(program)).args(arguments).arg(picture).kill_on_drop(true).output(),
    )
    .await
    .context("the OCR command took too long")?
    .with_context(|| format!("could not run {program}"))?;
    if !output.status.success() {
        bail!("{program}: {}", String::from_utf8_lossy(&output.stderr).trim().lines().last().unwrap_or("failed"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// The same place as part of the video instead of the window, if all of it is inside.
fn in_video(dimensions: &Value, [x, y, w, h]: [f64; 4]) -> Option<[f64; 4]> {
    let along = |size: &str, before: &str, after: &str, start: f64, length: f64| {
        let [size, before, after] = [size, before, after].map(|k| dimensions[k].as_f64().unwrap_or(0.0));
        let video = size - before - after;
        let (from, to) = ((start * size - before) / video, ((start + length) * size - before) / video);
        (video > 0.0 && from >= -0.002 && to <= 1.002).then(|| (from.max(0.0), (to - from).min(1.0)))
    };
    let ((x, w), (y, h)) = (along("w", "ml", "mr", x, w)?, along("h", "mt", "mb", y, h)?);
    Some([x, y, w, h])
}

/// Opens a file, folder or web address with the program the system uses for it.
pub fn open_file(what: impl AsRef<std::ffi::OsStr>) -> Result<()> {
    let what = what.as_ref();
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    let mut child = crate::desktop::hidden(&mut command).arg(what).spawn().with_context(|| format!("could not open {}", what.display()))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{in_video, span};
    use serde_json::json;

    #[test]
    fn places_in_the_video() {
        // A wide film in a 1280x720 window: bars of 90 pixels above and below.
        let film = json!({"w": 1280, "h": 720, "ml": 0, "mr": 0, "mt": 90, "mb": 90});
        assert_eq!(in_video(&film, [0.25, 0.25, 0.5, 0.375]), Some([0.25, 1.0 / 6.0, 0.5, 0.5]));
        assert_eq!(in_video(&film, [0.25, 0.8, 0.5, 0.15]), None);
        assert_eq!(in_video(&json!(null), [0.1, 0.1, 0.1, 0.1]), None);
    }

    #[test]
    fn words_over_two_lines() {
        assert_eq!(span("食べ\nた", 0, 3), 4);
        assert_eq!(span("食べた\nよ", 0, 3), 3);
        assert_eq!(span("食べた", 1, 9), 2);
    }
}
