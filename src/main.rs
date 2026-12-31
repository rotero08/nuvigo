#![cfg_attr(windows, windows_subsystem = "windows")]

mod advice;
mod anki;
mod app;
mod audio;
mod before;
mod cards;
mod cli;
mod config;
mod desktop;
mod dict;
mod edit;
mod flags;
mod github;
mod install;
mod launch;
mod log;
mod media;
mod memento;
mod mkv;
mod mpv;
mod nuvio;
mod ocr;
mod paths;
mod player;
mod quick;
mod requests;
mod settings;
mod subtitles;
mod tags;
mod tracking;
mod update;
mod web;
mod worker;

fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if let ["worker", what, rest @ ..] = words.as_slice() {
        let result = match (*what, rest) {
            ("encode", [library, job]) => worker::encode(library, job),
            ("play", [library]) => worker::play(library),
            ("copy", [file]) => desktop::hold(file),
            ("offer", [version]) => desktop::ask_and_copy(version),
            ("classes", [app, list, archive]) => quick::prepare(app, list, archive),
            _ => Err(anyhow::anyhow!("unknown worker")),
        };
        return match result {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e:#}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    cli::main()
}
