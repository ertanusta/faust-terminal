//! The server that keeps the terminals alive; the window connects to it.
use crate::{auth, config, editor::{self, Saved}, files, hold::{add, Frame, Hold}, sessions::{self, Session, Tracker}, usage::{Meter, Usage}, workspace::Workspace};
use anyhow::{anyhow, Context};
use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::SocketAddr,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicU64, Ordering}, mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::broadcast::{self, error::TryRecvError};

const SCROLLBACK: usize = 512 * 1024;
const CLAUDE_POLL: Duration = Duration::from_millis(1500);

pub struct Shell {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl Shell {
    /// zsh as a login shell; the additions are written into `config_dir`.
    pub fn zsh(config_dir: &Path) -> std::io::Result<Shell> {
        std::fs::create_dir_all(config_dir)?;
        std::fs::write(config_dir.join(".zshenv"), include_str!("../shell/zshenv"))?;
        std::fs::write(config_dir.join("faust.zsh"), include_str!("../shell/faust.zsh"))?;
        let mut env = vec![("ZDOTDIR".to_string(), config_dir.display().to_string())];
        if let Ok(dir) = std::env::var("ZDOTDIR") {
            env.push(("FAUST_USER_ZDOTDIR".into(), dir));
        }
        Ok(Shell { program: "/bin/zsh".into(), args: vec!["-l".into(), "-i".into()], env })
    }
}

pub struct Config {
    pub token: String,
    pub shell: Shell,
    pub cwd: PathBuf,
    /// The Claude Code directory (`~/.claude`).
    pub claude_dir: PathBuf,
    /// The file for settings changed inside the app.
    pub settings: PathBuf,
}

struct Pane {
    input: mpsc::Sender<Vec<u8>>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    scrollback: Scrollback,
    size: (u16, u16),
    /// The terminal device, used to find which session is in this pane.
    tty: Option<u32>,
}

/// Recent output with the terminal size it was written at. Redrawn at a different width,
/// zsh's end-of-line padding would overflow and leave a "%" on screen.
#[derive(Default)]
struct Scrollback {
    parts: VecDeque<((u16, u16), Vec<u8>)>,
    len: usize,
}

impl Scrollback {
    fn push(&mut self, size: (u16, u16), bytes: &[u8]) {
        match self.parts.back_mut() {
            Some(last) if last.0 == size => last.1.extend_from_slice(bytes),
            _ => self.parts.push_back((size, bytes.to_vec())),
        }
        self.len += bytes.len();
        while self.len > SCROLLBACK {
            let Some(first) = self.parts.front_mut() else { break };
            let extra = (self.len - SCROLLBACK).min(first.1.len());
            first.1.drain(..extra);
            self.len -= extra;
            if first.1.is_empty() {
                self.parts.pop_front();
            }
        }
    }

    fn message(&self, id: u32) -> String {
        let parts: Vec<Value> = self.parts.iter()
            .map(|((cols, rows), bytes)| json!({"cols": cols, "rows": rows, "d": STANDARD.encode(bytes)}))
            .collect();
        json!({"t": "replay", "id": id, "parts": parts}).to_string()
    }
}

#[derive(Default)]
struct Inner {
    workspace: Workspace,
    panes: HashMap<u32, Pane>,
    /// The task that watches Claude sessions; it does not run at all when turned off.
    watcher: Option<tokio::task::JoinHandle<()>>,
    /// The agent page and the notch alert; the watcher stops when both are off.
    agents: bool,
    alerts: bool,
    sessions: Vec<Session>,
    usage: Usage,
}

pub struct Hub {
    config: Config,
    inner: Mutex<Inner>,
    events: broadcast::Sender<Event>,
    /// Goes up whenever the sessions change, so the window loop does not lock for nothing.
    changes: AtomicU64,
}

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Command {
    NewTab { cols: u16, rows: u16, cwd: Option<PathBuf> },
    Split { tab: u32, cols: u16, rows: u16, cwd: Option<PathBuf> },
    In { id: u32, d: String },
    Resize { id: u32, cols: u16, rows: u16 },
    Close { id: u32 },
    Activate { tab: u32 },
    Rename { tab: u32, name: String },
    Ls { path: PathBuf },
    /// A file to show; with `stamp`, only if it has changed since.
    Open { path: PathBuf, stamp: Option<String> },
    /// Without `stamp` it is saved even if another program changed the file.
    Save { path: PathBuf, text: String, crlf: bool, stamp: Option<String> },
    Markdown { path: PathBuf, text: String },
    /// Claude's last reply in a pane, for copying.
    Last { id: u32 },
    Claude { on: bool },
    Alerts { on: bool },
    /// The page's colors as a Claude Code theme.
    Theme { theme: Value },
    /// The terminals visible on the page; output of the others is held back for a while.
    Show { ids: Vec<u32> },
}

#[derive(Clone)]
enum Event {
    Text(Arc<str>),
    /// Terminal output. Sent raw; JSON and base64 created needless garbage in the page.
    Out(u32, Arc<[u8]>),
}

/// While output is flowing, whatever piles up in this time goes in one message. A single typed letter does not wait.
const GATHER: Duration = Duration::from_millis(8);
const MAX_FRAME: usize = 64 * 1024;
/// Reads (about 1 KB each) that may wait for the page. Beyond this the program waits, as in any terminal.
const MAX_QUEUED: usize = 256;
/// A page that takes nothing for this long is stuck; programs go on without it.
const PATIENCE: Duration = Duration::from_secs(1);

impl Hub {
    pub fn new(config: Config) -> Arc<Hub> {
        let (events, _) = broadcast::channel(4096);
        Arc::new(Hub { config, inner: Default::default(), events, changes: AtomicU64::new(0) })
    }

    fn state(&self, inner: &Inner) -> Value {
        json!({"t": "state", "tabs": inner.workspace.tabs, "active": inner.workspace.active})
    }

    fn claude_state(inner: &Inner) -> Value {
        let (sessions, usage) = if inner.agents { (&inner.sessions[..], inner.usage.clone()) } else { (&[][..], Usage::default()) };
        json!({"t": "claude", "on": inner.agents, "alerts": inner.alerts, "sessions": sessions, "usage": usage})
    }

    fn publish_claude(&self, inner: &Inner) {
        self.changes.fetch_add(1, Ordering::Relaxed);
        let _ = self.events.send(Event::Text(Self::claude_state(inner).to_string().into()));
    }

    pub fn changes(&self) -> u64 { self.changes.load(Ordering::Relaxed) }

    /// Sessions for the notch alert; empty when alerts are off.
    pub fn alert_sessions(&self) -> Vec<Session> {
        let inner = self.inner.lock().unwrap();
        if inner.alerts { inner.sessions.clone() } else { Vec::new() }
    }

    /// Turns the agent page and the notch alert on or off. Must be called from within Tokio.
    pub fn watch_claude(self: &Arc<Self>, agents: bool, alerts: bool) {
        let mut inner = self.inner.lock().unwrap();
        if (inner.agents, inner.alerts) == (agents, alerts) { return }
        (inner.agents, inner.alerts) = (agents, alerts);
        if !agents && !alerts {
            if let Some(task) = inner.watcher.take() { task.abort() }
            inner.sessions = Vec::new();
            inner.usage = Usage::default();
        } else if inner.watcher.is_none() {
            inner.watcher = Some(tokio::spawn(self.clone().poll_claude()));
        }
        self.publish_claude(&inner);
    }

    /// The file where Claude in the panes writes the account's usage.
    fn usage_file(&self) -> PathBuf {
        self.config.settings.with_file_name("claude-usage.json")
    }

    async fn poll_claude(self: Arc<Self>) {
        let tracker = Tracker::new(self.config.claude_dir.clone());
        let mut meter = Meter::new(self.usage_file());
        let mut tick = tokio::time::interval(CLAUDE_POLL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let panes: Vec<_> = self.inner.lock().unwrap().panes.iter().filter_map(|(id, p)| Some((*id, p.tty?))).collect();
            let mut found = tracker.scan(&panes, sessions::process);
            let usage = meter.read();
            let mut inner = self.inner.lock().unwrap();
            // It may have been turned off during the scan.
            if inner.watcher.is_none() { return }
            inner.workspace.label(&mut found);
            if inner.sessions != found || inner.usage != *usage {
                inner.sessions = found;
                inner.usage = usage.clone();
                self.publish_claude(&inner);
            }
        }
    }

    fn publish_state(&self, inner: &mut Inner) {
        let _ = self.events.send(Event::Text(self.state(inner).to_string().into()));
        // A renamed or closed tab changes what its sessions are called.
        let mut sessions = inner.sessions.clone();
        inner.workspace.label(&mut sessions);
        if sessions != inner.sessions {
            inner.sessions = sessions;
            self.publish_claude(inner);
        }
    }

    /// Starts a shell for a pane already added to `inner.workspace`.
    fn spawn(self: &Arc<Self>, inner: &mut Inner, id: u32, cols: u16, rows: u16, cwd: Option<PathBuf>) -> anyhow::Result<()> {
        let size = PtySize { cols: cols.max(2), rows: rows.max(2), pixel_width: 0, pixel_height: 0 };
        let pty = native_pty_system().openpty(size)?;
        let mut cmd = CommandBuilder::new(&self.config.shell.program);
        cmd.args(&self.config.shell.args);
        cmd.cwd(cwd.filter(|d| d.is_dir()).unwrap_or_else(|| self.config.cwd.clone()));
        // If the app was launched from a Claude Code session, do not leak its traces into the shell.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("CLAUDE") {
                cmd.env_remove(key);
            }
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Faust");
        cmd.env("FAUST_USAGE", self.usage_file());
        // LANG is empty in an app opened from Finder; non-ASCII characters need it.
        if std::env::var_os("LANG").is_none() {
            cmd.env("LANG", "en_US.UTF-8");
        }
        for (k, v) in &self.config.shell.env {
            cmd.env(k, v);
        }
        let mut child = pty.slave.spawn_command(cmd)?;
        drop(pty.slave);

        let mut reader = pty.master.try_clone_reader()?;
        let mut writer = pty.master.take_writer()?;
        let (input, queued) = mpsc::channel::<Vec<u8>>();
        // Writing happens on its own thread so a large paste does not hold the lock.
        std::thread::spawn(move || {
            for bytes in queued {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
        });
        let killer = child.clone_killer();
        let tty = pty.master.tty_name().and_then(|p| p.metadata().ok()).map(|m| m.rdev() as u32);
        inner.panes.insert(id, Pane { input, master: pty.master, killer, scrollback: Scrollback::default(), size: (size.cols, size.rows), tty });

        let hub = self.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            let mut stuck = false;
            while let Ok(n @ 1..) = reader.read(&mut buf) {
                stuck = !hub.wait_for_page(stuck);
                let mut inner = hub.inner.lock().unwrap();
                let Some(pane) = inner.panes.get_mut(&id) else { break };
                pane.scrollback.push(pane.size, &buf[..n]);
                let _ = hub.events.send(Event::Out(id, buf[..n].into()));
            }
        });
        let hub = self.clone();
        std::thread::spawn(move || {
            let _ = child.wait();
            // Allow a short time for the last output to be read.
            std::thread::sleep(Duration::from_millis(100));
            hub.close(id);
        });
        Ok(())
    }

    /// Waits until the page has caught up; false if it did not. Does not wait again while it is `stuck`.
    fn wait_for_page(&self, stuck: bool) -> bool {
        let full = || self.events.len() > MAX_QUEUED;
        let started = Instant::now();
        while full() {
            if stuck || started.elapsed() > PATIENCE { return false }
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }

    fn close(&self, id: u32) {
        let mut inner = self.inner.lock().unwrap();
        let Some(mut pane) = inner.panes.remove(&id) else { return };
        let _ = pane.killer.kill();
        inner.workspace.close(id);
        self.publish_state(&mut inner);
    }

    fn open(self: &Arc<Self>, tab: Option<u32>, cols: u16, rows: u16, cwd: Option<PathBuf>) -> anyhow::Result<()> {
        let mut inner = self.inner.lock().unwrap();
        let id = match tab {
            None => inner.workspace.new_tab(),
            Some(tab) => inner.workspace.split(tab).ok_or_else(|| anyhow!("A tab can hold up to 6 terminals."))?,
        };
        if let Err(e) = self.spawn(&mut inner, id, cols, rows, cwd) {
            inner.workspace.close(id);
            return Err(e);
        }
        self.publish_state(&mut inner);
        Ok(())
    }

    /// Claude Code watches this folder: sessions using the "Faust" theme change color at once.
    fn write_claude_theme(&self, theme: &Value) -> anyhow::Result<()> {
        if !self.config.claude_dir.is_dir() { return Ok(()) }
        let file = self.config.claude_dir.join("themes/faust.json");
        let text = serde_json::to_string_pretty(theme)? + "\n";
        if std::fs::read_to_string(&file).is_ok_and(|old| old == text) { return Ok(()) }
        std::fs::create_dir_all(file.with_file_name(""))?;
        // Renamed into place, so Claude Code never reads half a file.
        let part = file.with_extension("part");
        std::fs::write(&part, text)?;
        Ok(std::fs::rename(part, file)?)
    }

    async fn run(self: &Arc<Self>, command: Command) -> anyhow::Result<Option<Value>> {
        match command {
            Command::NewTab { cols, rows, cwd } => self.open(None, cols, rows, cwd)?,
            Command::Split { tab, cols, rows, cwd } => self.open(Some(tab), cols, rows, cwd)?,
            Command::In { id, d } => {
                if let Some(p) = self.inner.lock().unwrap().panes.get(&id) {
                    let _ = p.input.send(d.into_bytes());
                }
            }
            Command::Resize { id, cols, rows } => {
                if let Some(p) = self.inner.lock().unwrap().panes.get_mut(&id) {
                    p.size = (cols.max(2), rows.max(2));
                    p.master.resize(PtySize { cols: p.size.0, rows: p.size.1, pixel_width: 0, pixel_height: 0 })?;
                }
            }
            Command::Close { id } => self.close(id),
            // Differs for every page, so `client` handles it.
            Command::Show { .. } => {}
            Command::Activate { tab } => {
                let mut inner = self.inner.lock().unwrap();
                inner.workspace.activate(tab);
                self.publish_state(&mut inner);
            }
            Command::Rename { tab, name } => {
                let mut inner = self.inner.lock().unwrap();
                inner.workspace.rename(tab, &name);
                self.publish_state(&mut inner);
            }
            Command::Ls { path } => {
                let entries = files::list_dir(&path)?;
                return Ok(Some(json!({"t": "ls", "path": path, "entries": entries})));
            }
            Command::Open { path, stamp } => {
                let file = editor::open(&path).with_context(|| format!("Could not open {}", name(&path)))?;
                if stamp.as_ref() == Some(&file.stamp) { return Ok(None) }
                return Ok(Some(json!({"t": "file", "path": path, "file": file})));
            }
            Command::Save { path, text, crlf, stamp } => {
                // Always answered with the path, so the page knows the save is over.
                return Ok(Some(match editor::save(&path, &text, crlf, stamp.as_deref()) {
                    Ok(Saved::Done(stamp)) => json!({"t": "saved", "path": path, "stamp": stamp}),
                    Ok(Saved::Changed) => json!({"t": "saved", "path": path, "changed": true}),
                    Err(e) => json!({"t": "saved", "path": path, "error": format!("Could not save {}: {e}", name(&path))}),
                }));
            }
            Command::Markdown { path, text } => {
                return Ok(Some(json!({"t": "markdown", "path": path, "html": editor::markdown(&text)})));
            }
            Command::Last { id } => {
                // Looked up here, because the watcher may be off.
                let tty = self.inner.lock().unwrap().panes.get(&id).and_then(|p| p.tty);
                let tracker = Tracker::new(self.config.claude_dir.clone());
                let session = tty.and_then(|tty| tracker.scan(&[(id, tty)], sessions::process).pop());
                let text = session.as_ref().and_then(|s| tracker.last_reply(&s.id));
                return Ok(Some(json!({"t": "last", "id": id, "claude": session.is_some(), "text": text})));
            }
            Command::Claude { on } => {
                let alerts = self.inner.lock().unwrap().alerts;
                self.watch_claude(on, alerts);
                config::set_bool(&self.config.settings, "claude_sessions", on).context("Could not save the setting")?;
            }
            Command::Alerts { on } => {
                let agents = self.inner.lock().unwrap().agents;
                self.watch_claude(agents, on);
                config::set_bool(&self.config.settings, "notch_alerts", on).context("Could not save the setting")?;
            }
            Command::Theme { theme } => self.write_claude_theme(&theme).context("Could not write the Claude Code theme")?,
        }
        Ok(None)
    }
}

fn name(path: &Path) -> String { path.file_name().unwrap_or_default().to_string_lossy().into_owned() }

pub struct Listener {
    pub addr: SocketAddr,
    pub task: tokio::task::JoinHandle<()>,
}

/// Listens only on an address reachable from this computer.
pub async fn serve(hub: Arc<Hub>, addr: SocketAddr) -> std::io::Result<Listener> {
    if !addr.ip().is_loopback() { return Err(std::io::Error::other("only loopback addresses are allowed")) }
    let tcp = tokio::net::TcpListener::bind(addr).await?;
    let addr = tcp.local_addr()?;
    let app = Router::new()
        .route("/", get(|| async { asset("text/html", include_str!("../ui/index.html")) }))
        .route("/app.js", get(|| async { asset("text/javascript", include_str!("../ui/app.js")) }))
        .route("/file.js", get(|| async { asset("text/javascript", include_str!("../ui/file.js")) }))
        .route("/style.css", get(|| async { asset("text/css", include_str!("../ui/style.css")) }))
        .route("/xterm.js", get(|| async { asset("text/javascript", include_str!("../ui/vendor/xterm.js")) }))
        .route("/xterm.css", get(|| async { asset("text/css", include_str!("../ui/vendor/xterm.css")) }))
        .route("/addon-fit.js", get(|| async { asset("text/javascript", include_str!("../ui/vendor/addon-fit.js")) }))
        .route("/addon-web-links.js", get(|| async { asset("text/javascript", include_str!("../ui/vendor/addon-web-links.js")) }))
        .route("/mefisto.txt", get(|| async { asset("text/plain", crate::sprite::SHEET) }))
        .route("/ws", get(upgrade))
        .with_state(hub);
    let task = tokio::spawn(async move {
        let _ = axum::serve(tcp, app).await;
    });
    Ok(Listener { addr, task })
}

fn asset(kind: &'static str, body: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, format!("{kind}; charset=utf-8")), (header::CACHE_CONTROL, "no-store".into())], body)
}

async fn upgrade(
    ws: WebSocketUpgrade,
    State(hub): State<Arc<Hub>>,
    headers: HeaderMap,
) -> Response {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    if !auth::origin_allowed(text(header::ORIGIN), text(header::HOST)) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.on_upgrade(move |socket| client(socket, hub))
}

async fn send_frames(socket: &mut WebSocket, frames: Vec<Frame>) -> Result<(), axum::Error> {
    for (_, frame) in frames {
        socket.send(Message::binary(frame)).await?;
    }
    Ok(())
}

async fn client(mut socket: WebSocket, hub: Arc<Hub>) {
    // The first message must be the token.
    let first = tokio::time::timeout(Duration::from_secs(5), socket.recv()).await;
    let Ok(Some(Ok(Message::Text(text)))) = first else { return };
    let hello: Value = serde_json::from_str(&text).unwrap_or_default();
    if hello["t"] != "auth" || !auth::token_matches(&hub.config.token, hello["token"].as_str().unwrap_or("")) {
        return;
    }

    let (mut events, backlog) = {
        let inner = hub.inner.lock().unwrap();
        let mut hello = hub.state(&inner);
        hello["home"] = json!(hub.config.cwd);
        let mut backlog = vec![hello.to_string(), Hub::claude_state(&inner).to_string()];
        backlog.extend(inner.panes.iter().map(|(id, p)| p.scrollback.message(*id)));
        (hub.events.subscribe(), backlog)
    };
    for message in backlog {
        if socket.send(Message::text(message)).await.is_err() {
            return;
        }
    }

    let mut held: Option<Event> = None;
    let mut hold = Hold::default();
    let mut last_out = Instant::now();
    loop {
        tokio::select! {
            event = async { match held.take() { Some(e) => Ok(e), None => events.recv().await } } => {
                // A client that falls behind is closed; it starts over when it reconnects.
                let Ok(event) = event else { return };
                match event {
                    Event::Text(text) => if socket.send(Message::text(text.to_string())).await.is_err() { return },
                    Event::Out(id, bytes) => {
                        if last_out.elapsed() < GATHER { tokio::time::sleep(GATHER).await }
                        // One frame per pane, so panes writing at the same time do not break each other up.
                        let mut frames: Vec<Frame> = Vec::new();
                        let mut total = add(&mut frames, id, &bytes);
                        while total < MAX_FRAME {
                            match events.try_recv() {
                                Ok(Event::Out(id, bytes)) => total += add(&mut frames, id, &bytes),
                                Ok(other) => { held = Some(other); break }
                                Err(TryRecvError::Empty) => break,
                                Err(_) => return,
                            }
                        }
                        let ready: Vec<Frame> = frames.into_iter().flat_map(|f| hold.pass(f)).collect();
                        // Held output does not make a letter typed in the visible terminal wait.
                        if !ready.is_empty() { last_out = Instant::now() }
                        if send_frames(&mut socket, ready).await.is_err() { return }
                    }
                }
            }
            _ = tokio::time::sleep_until(hold.due().unwrap_or_else(Instant::now).into()), if hold.due().is_some() => {
                if send_frames(&mut socket, hold.all()).await.is_err() { return }
            }
            message = socket.recv() => {
                let Some(Ok(message)) = message else { return };
                let Message::Text(text) = message else { continue };
                let reply = match serde_json::from_str::<Command>(&text) {
                    Ok(Command::Show { ids }) => {
                        if send_frames(&mut socket, hold.show(ids)).await.is_err() { return }
                        continue;
                    }
                    Ok(command) => hub.run(command).await,
                    Err(e) => Err(e.into()),
                };
                let reply = reply.unwrap_or_else(|e| Some(json!({"t": "error", "msg": format!("{e:#}")})));
                if let Some(reply) = reply {
                    if socket.send(Message::text(reply.to_string())).await.is_err() { return }
                }
            }
        }
    }
}
