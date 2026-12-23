//! Helper processes that load the same libmpv as Nuvio: one encodes clips, one plays word audio.
//! They are separate processes so that nothing in them can disturb the player.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::BufRead;

#[derive(Serialize, Deserialize)]
pub struct Encode {
    pub input: String,
    pub options: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
pub struct Play {
    pub file: String,
    pub volume: f64,
}

#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct LogMessage {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
}

const SHUTDOWN: c_int = 1;
const LOG_MESSAGE: c_int = 2;
const END_FILE: c_int = 7;
const END_ERROR: c_int = 4;

struct Mpv {
    handle: *mut c_void,
    set_option: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int,
    initialize: unsafe extern "C" fn(*mut c_void) -> c_int,
    command: unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(*mut c_void, f64) -> *mut Event,
    destroy: unsafe extern "C" fn(*mut c_void),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    log_messages: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
    _library: libloading::Library,
}

impl Mpv {
    fn load(path: &str) -> Result<Self> {
        // SAFETY: the signatures are the ones of mpv/client.h, stable since API version 1.
        unsafe {
            let library = libloading::Library::new(path).with_context(|| format!("could not load {path}"))?;
            macro_rules! symbol {
                ($name:literal) => {
                    *library.get(concat!($name, "\0").as_bytes()).context($name)?
                };
            }
            let create: unsafe extern "C" fn() -> *mut c_void = symbol!("mpv_create");
            let handle = create();
            if handle.is_null() {
                bail!("mpv_create failed");
            }
            Ok(Self {
                handle,
                set_option: symbol!("mpv_set_option_string"),
                initialize: symbol!("mpv_initialize"),
                command: symbol!("mpv_command"),
                wait_event: symbol!("mpv_wait_event"),
                destroy: symbol!("mpv_terminate_destroy"),
                error_string: symbol!("mpv_error_string"),
                log_messages: symbol!("mpv_request_log_messages"),
                _library: library,
            })
        }
    }

    fn check(&self, what: &str, status: c_int) -> Result<()> {
        if status >= 0 {
            return Ok(());
        }
        // SAFETY: mpv returns a static string for every code.
        let text = unsafe { CStr::from_ptr((self.error_string)(status)) }.to_string_lossy();
        bail!("{what}: {text}")
    }

    fn option(&self, name: &str, value: &str) -> Result<()> {
        let (n, v) = (CString::new(name)?, CString::new(value)?);
        // SAFETY: both strings live through the call.
        self.check(&format!("{name}={value}"), unsafe { (self.set_option)(self.handle, n.as_ptr(), v.as_ptr()) })
    }

    fn initialize(&self) -> Result<()> {
        // SAFETY: the handle is valid until drop.
        unsafe {
            (self.log_messages)(self.handle, c"error".as_ptr());
            self.check("mpv", (self.initialize)(self.handle))
        }
    }

    fn command(&self, args: &[&str]) -> Result<()> {
        let args = args.iter().map(|a| CString::new(*a)).collect::<Result<Vec<_>, _>>()?;
        let mut pointers: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        pointers.push(std::ptr::null());
        // SAFETY: a null terminated list of strings that live through the call.
        self.check("command", unsafe { (self.command)(self.handle, pointers.as_ptr()) })
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: called once, the handle is not used afterwards.
        unsafe { (self.destroy)(self.handle) }
    }
}

pub fn encode(library: &str, job: &str) -> Result<()> {
    let job: Encode = serde_json::from_str(job)?;
    let mpv = Mpv::load(library)?;
    // With idle=no, mpv may already be gone when the file comes.
    for (name, value) in [
        ("config", "no"),
        ("idle", "once"),
        ("keep-open", "no"),
        ("ytdl", "no"),
        ("load-scripts", "no"),
        ("cover-art-auto", "no"),
        ("sub-auto", "no"),
        ("audio-file-auto", "no"),
    ] {
        // Not every build has all of them.
        let _ = mpv.option(name, value);
    }
    for (name, value) in &job.options {
        mpv.option(name, value)?;
    }
    mpv.initialize()?;
    mpv.command(&["loadfile", &job.input])?;
    let mut problem = None;
    loop {
        // SAFETY: the event is valid until the next call, and is read before that.
        unsafe {
            let event = &*(mpv.wait_event)(mpv.handle, 60.0);
            match event.id {
                SHUTDOWN => break,
                LOG_MESSAGE => {
                    let message = &*event.data.cast::<LogMessage>();
                    problem = Some(CStr::from_ptr(message.text).to_string_lossy().trim().to_string());
                }
                END_FILE => {
                    let end = &*event.data.cast::<EndFile>();
                    if end.reason == END_ERROR {
                        mpv.check(problem.as_deref().unwrap_or("encoding"), end.error.min(-1))?;
                    }
                }
                0 => bail!("encoding took too long"),
                _ => {}
            }
        }
    }
    Ok(())
}

/// Plays the files named on standard input, one JSON object per line, until it closes.
pub fn play(library: &str) -> Result<()> {
    let mpv = Mpv::load(library)?;
    for (name, value) in [
        ("config", "no"),
        ("idle", "yes"),
        ("vid", "no"),
        ("audio-display", "no"),
        ("ytdl", "no"),
        ("load-scripts", "no"),
        ("volume-max", "200"),
        ("audio-client-name", "nuvio-memento"),
    ] {
        let _ = mpv.option(name, value);
    }
    if let Ok(device) = std::env::var("NUVIO_MPV_AUDIO_DEVICE")
        && !device.is_empty()
    {
        let _ = mpv.option("audio-device", &device);
        if device == "null" {
            let _ = mpv.option("ao", "null");
        }
    }
    mpv.initialize()?;
    for line in std::io::stdin().lock().lines() {
        let Ok(job) = serde_json::from_str::<Play>(&line?) else { continue };
        let _ = mpv.command(&["set", "volume", &job.volume.to_string()]);
        if let Err(e) = mpv.command(&["loadfile", &job.file]) {
            eprintln!("{e:#}");
        }
        // Keep the queue empty.
        // SAFETY: a timeout of zero returns at once.
        while unsafe { (*(mpv.wait_event)(mpv.handle, 0.0)).id } != 0 {}
    }
    Ok(())
}
