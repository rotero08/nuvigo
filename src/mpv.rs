//! Client for mpv's JSON IPC, over a Unix socket or a Windows named pipe.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

type Pending = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Value>>>>>;

pub struct Client {
    path: String,
    out: mpsc::UnboundedSender<String>,
    /// None once the connection is gone.
    pending: Pending,
    next: AtomicU64,
    reader: tokio::task::AbortHandle,
}

impl Drop for Client {
    fn drop(&mut self) {
        // Otherwise it would wait for the player, and keep the connection open.
        self.reader.abort();
    }
}

impl Client {
    /// Waits for the player to open its socket. The second value receives mpv's events.
    pub async fn connect(path: &str, patience: Duration) -> Result<(Arc<Self>, mpsc::UnboundedReceiver<Value>)> {
        let stream = open(path, patience).await?;
        let (read, mut write) = tokio::io::split(stream);
        let (out, mut outgoing) = mpsc::unbounded_channel::<String>();
        let (events, incoming) = mpsc::unbounded_channel();
        let pending: Pending = Arc::new(Mutex::new(Some(HashMap::new())));

        tokio::spawn(async move {
            while let Some(line) = outgoing.recv().await {
                if let Err(e) = write.write_all(line.as_bytes()).await {
                    crate::log!("the player does not take commands any more: {e}");
                    break;
                }
            }
        });
        let waiting = pending.clone();
        let reader = tokio::spawn(async move {
            let mut lines = BufReader::new(read);
            let mut line = Vec::new();
            // Subtitles can hold bytes that are not UTF-8, so lines are read as bytes.
            loop {
                match lines.read_until(b'\n', &mut line).await {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(e) => {
                        crate::log!("the connection to the player broke: {e}");
                        break;
                    }
                }
                if let Ok(value) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&line)) {
                    if value.get("event").is_some() {
                        let _ = events.send(value);
                    } else if let Some(id) = value.get("request_id").and_then(Value::as_u64) {
                        let waiter = waiting.lock().unwrap().as_mut().and_then(|p| p.remove(&id));
                        if let Some(waiter) = waiter {
                            let _ = waiter.send(value);
                        }
                    }
                }
                line.clear();
            }
            waiting.lock().unwrap().take();
        });
        Ok((Arc::new(Self { path: path.into(), out, pending, next: AtomicU64::new(1), reader: reader.abort_handle() }), incoming))
    }

    /// Runs a command and returns its data. `command` is a JSON array.
    pub async fn command(&self, command: Value) -> Result<Value> {
        self.ask(command, Duration::from_secs(10)).await
    }

    /// For a command that takes its time. mpv answers one after the other, so this gets a connection of
    /// its own, where it holds up nothing. (mpv's "async" is for this too, but mpv on Windows then also
    /// sends an empty message, which cannot be told from the end of the connection.)
    pub async fn slow_command(&self, command: Value, patience: Duration) -> Result<Value> {
        let (own, _) = Self::connect(&self.path, Duration::from_secs(5)).await?;
        own.ask(command, patience).await
    }

    async fn ask(&self, command: Value, patience: Duration) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().unwrap().as_mut().context("the player is closed")?.insert(id, sender);
        let line = format!("{}\n", json!({"command": command, "request_id": id}));
        self.out.send(line).ok().context("the player is closed")?;
        let answer = tokio::time::timeout(patience, receiver).await.context("the player did not answer")?.context("the player is closed")?;
        match answer.get("error").and_then(Value::as_str) {
            Some("success") => Ok(answer.get("data").cloned().unwrap_or(Value::Null)),
            other => bail!("mpv: {}", other.unwrap_or("unknown error")),
        }
    }

    /// Runs one line of input.conf syntax, for commands from the config file.
    pub fn raw(&self, line: &str) -> Result<()> {
        let line = line.replace(['\n', '\r'], " ");
        if line.trim_start().starts_with('{') {
            bail!("not an mpv command");
        }
        self.out.send(format!("{line}\n")).ok().context("the player is closed")
    }

    pub async fn get(&self, property: &str) -> Option<Value> {
        self.command(json!(["get_property", property])).await.ok().filter(|v| !v.is_null())
    }

    pub async fn get_f64(&self, property: &str) -> Option<f64> {
        self.get(property).await?.as_f64()
    }

    pub async fn get_string(&self, property: &str) -> Option<String> {
        self.get(property).await?.as_str().map(String::from)
    }

    pub async fn set(&self, property: &str, value: impl Into<Value>) -> Result<()> {
        self.command(json!(["set_property", property, value.into()])).await.map(drop)
    }

    pub fn is_closed(&self) -> bool {
        self.pending.lock().unwrap().is_none()
    }
}

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

async fn open(path: &str, patience: Duration) -> Result<Box<dyn Stream>> {
    let deadline = tokio::time::Instant::now() + patience;
    loop {
        #[cfg(unix)]
        let attempt = tokio::net::UnixStream::connect(path).await;
        #[cfg(windows)]
        let attempt = tokio::net::windows::named_pipe::ClientOptions::new().open(path);
        match attempt {
            Ok(stream) => return Ok(Box::new(stream)),
            Err(e) if tokio::time::Instant::now() >= deadline => {
                return Err(e).with_context(|| format!("mpv did not open {path}"));
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(40)).await,
        }
    }
}
