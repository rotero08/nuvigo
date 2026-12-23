//! Sound, pictures and clips of the moment that is playing.

use crate::config::{AudioFormat, Encoder, ImageFormat, Media};
use crate::mpv::Client;
use crate::nuvio::Nuvio;
use crate::paths::Paths;
use crate::{mkv, worker};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// A file that is deleted when it is no longer needed.
pub struct Temporary(pub PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn temporary(folder: &Path, extension: &str) -> Temporary {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    Temporary(folder.join(format!("{}-{}.{extension}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))
}

pub fn audio_extension(format: AudioFormat) -> &'static str {
    match format {
        AudioFormat::Mp3 => "mp3",
        AudioFormat::Opus => "opus",
        AudioFormat::Ogg => "ogg",
        AudioFormat::M4a => "m4a",
        AudioFormat::Flac => "flac",
        AudioFormat::Wav => "wav",
    }
}

/// The container and the encoder that mpv writes a format with.
fn audio_encoder(format: AudioFormat) -> (&'static str, &'static str) {
    match format {
        AudioFormat::Mp3 => ("mp3", "libmp3lame"),
        AudioFormat::Opus => ("opus", "libopus"),
        AudioFormat::Ogg => ("ogg", "libvorbis"),
        AudioFormat::M4a => ("ipod", "aac"),
        AudioFormat::Flac => ("flac", "flac"),
        AudioFormat::Wav => ("wav", "pcm_s16le"),
    }
}

/// An empty list means that mpv did not tell.
fn has(encoders: &[String], name: &str) -> bool {
    encoders.is_empty() || encoders.iter().any(|e| e == name)
}

pub fn image_extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Png => "png",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClipOptions {
    pub start: f64,
    pub end: f64,
    /// Target loudness, None to leave the sound as it is.
    pub loudness: Option<f64>,
    /// None for sound only.
    pub video: Option<VideoOptions>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoOptions {
    pub audio: bool,
    pub subtitles: bool,
}

pub struct Clip<'a> {
    pub mpv: &'a Client,
    pub libmpv: &'a str,
    pub nuvio: &'a Nuvio,
    pub paths: &'a Paths,
    pub settings: &'a Media,
}

enum Source {
    /// A copy of the part that mpv had in memory, and how much earlier its clock is.
    Cache(Temporary, f64),
    /// The file or address itself.
    Original { address: String, headers: String, lavf: String },
}

impl Clip<'_> {
    pub async fn capture(&self, options: &ClipOptions) -> Result<Temporary> {
        if options.end - options.start < 0.05 {
            bail!("the line has no length");
        }
        if options.end - options.start > 300.0 {
            bail!("the clip would be longer than five minutes");
        }
        let burned = options.video.as_ref().is_some_and(|v| v.subtitles);
        // Subtitles that are not in the video itself are only reachable from the original.
        let cached = if burned { Err(anyhow::anyhow!("needs subtitles")) } else { self.cut_from_cache(options).await };
        match cached {
            Ok(clip) => Ok(clip),
            Err(reason) => {
                crate::log!("clip from the original file ({reason:#})");
                self.encode(options, &self.original().await?).await
            }
        }
    }

    async fn cut_from_cache(&self, options: &ClipOptions) -> Result<Temporary> {
        // A little more on both sides, so the packets at the edges are there.
        let (from, to) = ((options.start - 0.3).max(0.0), options.end + 0.3);
        let state = self.mpv.get("demuxer-cache-state").await.context("no cache")?;
        let covered = state["seekable-ranges"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| r["start"].as_f64().is_some_and(|s| s <= from + 0.2) && r["end"].as_f64().is_some_and(|e| e >= to));
        if !covered {
            bail!("not in the cache");
        }
        let dump = temporary(&self.paths.cache, "mkv");
        self.mpv.slow_command(json!(["dump-cache", from, to, dump.0]), Duration::from_secs(20)).await?;
        let data = tokio::fs::read(&dump.0).await?;
        let last = mkv::last_audio(&data)?;
        drop(data);
        let shift = to - last.length / 2.0 - last.start;
        if shift > options.start + 0.05 {
            bail!("the cached part starts too late");
        }
        self.encode(options, &Source::Cache(dump, shift)).await
    }

    async fn original(&self) -> Result<Source> {
        let path = self.mpv.get_string("path").await.context("nothing is playing")?;
        let address = if path.contains("://") || Path::new(&path).is_absolute() {
            path
        } else {
            let folder = self.mpv.get_string("working-directory").await.unwrap_or_default();
            Path::new(&folder).join(path).to_string_lossy().into_owned()
        };
        let text = |v: Option<Value>| match v {
            Some(Value::String(s)) => s,
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(quote).collect::<Vec<_>>().join(","),
            Some(Value::Object(o)) => o.iter().filter_map(|(k, v)| Some(format!("{k}={}", quote(v.as_str()?)))).collect::<Vec<_>>().join(","),
            _ => String::new(),
        };
        Ok(Source::Original {
            address,
            headers: text(self.mpv.get("options/http-header-fields").await),
            lavf: text(self.mpv.get("options/demuxer-lavf-o").await),
        })
    }

    async fn encode(&self, options: &ClipOptions, source: &Source) -> Result<Temporary> {
        let format = self.settings.audio_format;
        let encoders = self.encoders().await;
        let mut failure = None;
        if self.settings.encoder != Encoder::Ffmpeg {
            match self.with_mpv(options, source, format, &encoders).await {
                Ok(out) => return Ok(out),
                Err(e) => {
                    crate::log!("mpv did not encode it: {e:#}");
                    failure = Some(e);
                }
            }
        }
        if self.settings.encoder != Encoder::Mpv {
            match self.with_ffmpeg(options, source).await {
                Ok(out) => return Ok(out),
                Err(e) if failure.is_none() => failure = Some(e),
                Err(_) => {}
            }
        }
        // Nuvio's mpv for macOS writes no MP3, Opus or Vorbis. This one is part of every mpv.
        if self.settings.encoder != Encoder::Ffmpeg && options.video.is_none() && !has(&encoders, audio_encoder(format).1) {
            return self.with_mpv(options, source, AudioFormat::M4a, &encoders).await;
        }
        Err(failure.context("no encoder")?)
    }

    /// The encoders of this mpv, which differ between the systems.
    async fn encoders(&self) -> Vec<String> {
        let list = self.mpv.get("encoder-list").await.unwrap_or_default();
        list.as_array().into_iter().flatten().filter_map(|e| Some(e["driver"].as_str()?.to_string())).collect()
    }

    fn output(&self, options: &ClipOptions, format: AudioFormat) -> Temporary {
        temporary(&self.paths.cache, if options.video.is_some() { "mp4" } else { audio_extension(format) })
    }

    async fn with_mpv(&self, options: &ClipOptions, source: &Source, format: AudioFormat, encoders: &[String]) -> Result<Temporary> {
        let out = self.output(options, format);
        let shift = if let Source::Cache(_, shift) = source { *shift } else { 0.0 };
        let mut list: Vec<(String, String)> = Vec::new();
        let mut add = |name: &str, value: String| list.push((name.into(), value));
        add("o", out.0.to_string_lossy().into_owned());
        add("start", format!("{:.3}", (options.start - shift).max(0.0)));
        add("end", format!("{:.3}", options.end - shift));
        add("hr-seek", "yes".into());
        let bitrate = format!("b={}k", self.settings.audio_bitrate);
        match &options.video {
            None => {
                add("vid", "no".into());
                add("sid", "no".into());
                let (container, codec) = audio_encoder(format);
                if !has(encoders, codec) {
                    bail!("Nuvio's mpv has no {codec}");
                }
                add("of", container.into());
                add("oac", codec.into());
                add("oacopts", if matches!(format, AudioFormat::Flac | AudioFormat::Wav) { String::new() } else { bitrate });
                add("audio-channels", "stereo".into());
            }
            Some(video) => {
                add("of", "mp4".into());
                if has(encoders, "libx264") {
                    add("ovc", "libx264".into());
                    add("ovcopts", "crf=23,preset=veryfast".into());
                } else if has(encoders, "h264_videotoolbox") {
                    // The one of macOS. Only newer Macs can hold a quality, so it gets a bitrate.
                    let height = u64::from(self.settings.video_height);
                    add("ovc", "h264_videotoolbox".into());
                    add("ovcopts", format!("b={}k,allow_sw=1", height * height / 200));
                } else {
                    bail!("Nuvio's mpv cannot write H.264");
                }
                add("ofopts", "movflags=+faststart".into());
                add("vf", format!("scale=-2:{}:force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuv420p", self.settings.video_height));
                if video.audio {
                    add("oac", "aac".into());
                    add("oacopts", bitrate);
                    add("audio-channels", "stereo".into());
                } else {
                    add("aid", "no".into());
                }
            }
        }
        if let Some(db) = options.loudness {
            add("af", format!("loudnorm=I={db:.1}"));
        }
        let input = match source {
            Source::Cache(file, _) => {
                if options.video.is_some() {
                    add("sid", "no".into());
                }
                file.0.to_string_lossy().into_owned()
            }
            Source::Original { address, headers, lavf } => {
                if !headers.is_empty() {
                    add("http-header-fields", headers.clone());
                }
                if !lavf.is_empty() {
                    add("demuxer-lavf-o", lavf.clone());
                }
                if let Some(id) = self.mpv.get("aid").await.and_then(|v| v.as_i64())
                    && options.video.as_ref().is_none_or(|v| v.audio)
                {
                    add("aid", id.to_string());
                }
                match &options.video {
                    Some(video) if video.subtitles => self.add_subtitle(&mut add).await,
                    Some(_) => add("sid", "no".into()),
                    None => {}
                }
                address.clone()
            }
        };
        let job = serde_json::to_string(&worker::Encode { input, options: list })?;
        if cfg!(debug_assertions) {
            crate::log!("encode {job}");
        }
        run(&mut self.nuvio.helper(self.paths, &["encode", self.libmpv, &job])?).await?;
        finished(out)
    }

    async fn add_subtitle(&self, add: &mut (impl FnMut(&str, String) + Send)) {
        let tracks = self.mpv.get("track-list").await.unwrap_or_default();
        let selected = tracks
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["type"] == "sub" && t["selected"] == true && t["main-selection"].as_i64().unwrap_or(0) == 0);
        if let Some(track) = selected {
            if let Some(file) = track["external-filename"].as_str() {
                add("sub-files", file.into());
                add("sid", "1".into());
            } else if let Some(id) = track["id"].as_i64() {
                add("sid", id.to_string());
            }
        }
    }

    async fn with_ffmpeg(&self, options: &ClipOptions, source: &Source) -> Result<Temporary> {
        if options.video.as_ref().is_some_and(|v| v.subtitles) {
            bail!("ffmpeg clips cannot have subtitles, use encoder = \"mpv\"");
        }
        let out = self.output(options, self.settings.audio_format);
        let mut command = tokio::process::Command::new("ffmpeg");
        command.args(["-v", "error", "-nostdin", "-y"]);
        let mut audio = "0:a:0".to_string();
        let (input, shift) = match source {
            Source::Cache(file, shift) => {
                // Without this, ffmpeg counts from the first packet instead of zero.
                command.args(["-seek_timestamp", "1"]);
                (file.0.to_string_lossy().into_owned(), *shift)
            }
            Source::Original { address, headers, .. } => {
                // ffmpeg refuses them for files.
                if !headers.is_empty() && address.starts_with("http") {
                    command.arg("-headers").arg(headers.split(',').map(|h| format!("{h}\r\n")).collect::<String>());
                }
                if let Some(index) = self.mpv.get("current-tracks/audio/ff-index").await.and_then(|v| v.as_i64()) {
                    audio = format!("0:{index}");
                }
                (address.clone(), 0.0)
            }
        };
        let start = (options.start - shift).max(0.0);
        command.args(["-ss", &format!("{start:.3}"), "-t", &format!("{:.3}", options.end - shift - start), "-i", &input]);
        match &options.video {
            None => {
                command.args(["-map", &audio, "-vn", "-sn", "-ac", "2"]);
            }
            Some(video) => {
                command.args(["-map", "0:v:0", "-c:v", "libx264", "-crf", "23", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
                command.args(["-vf", &format!("scale=-2:'min({},ih)'", self.settings.video_height)]);
                if video.audio {
                    command.args(["-map", &audio, "-c:a", "aac", "-ac", "2"]);
                }
            }
        }
        if !matches!(self.settings.audio_format, AudioFormat::Flac | AudioFormat::Wav) {
            command.args(["-b:a", &format!("{}k", self.settings.audio_bitrate)]);
        }
        if let Some(db) = options.loudness {
            command.args(["-af", &format!("loudnorm=I={db:.1}")]);
        }
        run(command.arg(&out.0)).await?;
        finished(out)
    }

    /// The current frame, with the subtitles drawn on it or without.
    pub async fn screenshot(&self, subtitles: bool, max_width: Option<u32>, max_height: Option<u32>, keep_ratio: bool) -> Result<Temporary> {
        let raw = temporary(&self.paths.cache, "png");
        // Nuvio's own subtitles are normally hidden, so they are shown for this one picture.
        let hidden = subtitles && self.mpv.get("sub-visibility").await == Some(Value::Bool(false));
        if hidden {
            self.mpv.set("sub-visibility", true).await?;
        }
        let shot = self.mpv.slow_command(json!(["screenshot-to-file", raw.0, if subtitles { "subtitles" } else { "video" }]), Duration::from_secs(15)).await;
        if hidden {
            let _ = self.mpv.set("sub-visibility", false).await;
        }
        shot.context("could not take a screenshot")?;
        let out = temporary(&self.paths.cache, image_extension(self.settings.screenshot_format));
        let (from, to, settings) = (raw.0.clone(), out.0.clone(), self.settings.clone());
        tokio::task::spawn_blocking(move || convert(&from, &to, &settings, max_width, max_height, keep_ratio)).await??;
        Ok(out)
    }
}

fn quote(text: &str) -> String {
    // mpv's %length% quoting, for values with commas.
    if text.contains([',', '"', '%', '\'']) { format!("%{}%{text}", text.len()) } else { text.into() }
}

fn convert(from: &Path, to: &Path, settings: &Media, max_width: Option<u32>, max_height: Option<u32>, keep_ratio: bool) -> Result<()> {
    let mut image = image::open(from).context("could not read the screenshot")?;
    let (w, h) = (image.width(), image.height());
    let (max_w, max_h) = (max_width.unwrap_or(w).clamp(1, w), max_height.unwrap_or(h).clamp(1, h));
    if (max_w, max_h) != (w, h) {
        let filter = image::imageops::FilterType::Lanczos3;
        image = if keep_ratio {
            image.resize(max_w, max_h, filter)
        } else {
            image.resize_exact(max_w, max_h, filter)
        };
    }
    let rgb = image.into_rgb8();
    let quality = settings.screenshot_quality.clamp(1, 100);
    match settings.screenshot_format {
        ImageFormat::Png => rgb.save_with_format(to, image::ImageFormat::Png)?,
        ImageFormat::Jpg => {
            let file = std::io::BufWriter::new(std::fs::File::create(to)?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, quality).encode_image(&rgb)?;
        }
        ImageFormat::Webp => std::fs::write(to, &*webp::Encoder::from_rgb(&rgb, rgb.width(), rgb.height()).encode(quality as f32))?,
    }
    Ok(())
}

async fn run(command: &mut tokio::process::Command) -> Result<()> {
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // no console window
    let output = tokio::time::timeout(Duration::from_secs(120), command.output()).await.context("encoding took too long")??;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim().lines().last().unwrap_or("the encoder failed"));
    }
    Ok(())
}

fn finished(out: Temporary) -> Result<Temporary> {
    if std::fs::metadata(&out.0).map_or(0, |m| m.len()) < 100 {
        bail!("the encoder wrote nothing");
    }
    Ok(out)
}
