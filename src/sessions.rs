//! Claude Code sessions running in Faust's panes.
//!
//! Claude writes `~/.claude/sessions/<pid>.json` for every session. The official way,
//! `claude agents --json`, gives the same information but starts a ~110 MB process on every call,
//! so the files are read directly. If the format changes, missing fields are left empty.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::PathBuf};

/// How much of a session's record is read first, from its end; the whole file can be tens of MB.
const TAIL: u64 = 256 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    pid: i32,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    started_at: u64,
    name: Option<String>,
    name_source: Option<String>,
    status: Option<String>,
    waiting_for: Option<String>,
    status_updated_at: Option<u64>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub id: String,
    /// Topic of the session; empty if it has none.
    pub name: String,
    /// Name of the directory.
    pub project: String,
    /// Name of the tab, and its color for the character; filled in by `Workspace::label`.
    pub tab: String,
    pub color: u8,
    pub cwd: String,
    /// working, background (the reply is done, a command is still running), waiting, idle
    pub status: String,
    pub waiting_for: Option<String>,
    /// When this status began (Unix ms).
    pub since: u64,
    /// The pane the session runs in.
    pub pane: u32,
    #[serde(skip)]
    pub(crate) started_at: u64,
    /// The Claude folder it is in.
    #[serde(skip)]
    pub(crate) claude_dir: PathBuf,
    #[serde(skip)]
    pub(crate) foreground: bool,
}

#[derive(Clone, Copy)]
pub struct Process {
    pub started_ms: u64,
    pub tty: u32,
    /// It gets the keys typed in its terminal; not so while it is suspended with Ctrl+Z.
    pub foreground: bool,
}

pub fn process(pid: i32) -> Option<Process> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let read = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    (read == size).then_some(Process {
        started_ms: info.pbi_start_tvsec * 1000 + info.pbi_start_tvusec / 1000,
        tty: info.e_tdev,
        foreground: info.pbi_pgid == info.e_tpgid,
    })
}

pub struct Tracker {
    dirs: Vec<PathBuf>,
}

impl Tracker {
    /// `dirs`: `~/.claude` and any other folder Claude Code is used with.
    pub fn new(dirs: Vec<PathBuf>) -> Tracker {
        Tracker { dirs }
    }

    /// `panes`: numbers and terminal devices of Faust's panes.
    pub fn scan(&self, panes: &[(u32, u32)], process: impl Fn(i32) -> Option<Process>) -> Vec<Session> {
        let mut found = Vec::new();
        for (dir, entry) in self.dirs.iter().filter_map(|d| Some((d, std::fs::read_dir(d.join("sessions")).ok()?))).flat_map(|(d, files)| files.flatten().map(move |f| (d, f))) {
            let path = entry.path();
            // The .key files in the same directory are not read.
            if path.extension().is_none_or(|e| e != "json") { continue }
            let Ok(text) = std::fs::read(&path) else { continue };
            let Ok(r) = serde_json::from_slice::<Record>(&text) else { continue };
            // A process started after the session is another program that got the same number.
            let Some(p) = process(r.pid).filter(|p| p.started_ms <= r.started_at + 2000) else { continue };
            // Sessions in other terminals are not shown.
            let Some(&(pane, _)) = panes.iter().find(|(_, tty)| *tty == p.tty) else { continue };
            let status = match r.status.as_deref() {
                Some("busy") => "working",
                Some("shell") => "background",
                Some("waiting") => "waiting",
                _ => "idle",
            };
            let folder = r.cwd.rsplit('/').next().unwrap_or("").to_string();
            found.push(Session {
                // Without a topic, Claude makes up a name such as "terminal-65".
                name: r.name.filter(|_| r.name_source.as_deref() != Some("derived")).unwrap_or_default(),
                project: folder,
                tab: String::new(),
                color: 0,
                status: status.into(),
                waiting_for: r.waiting_for.filter(|_| status == "waiting"),
                since: r.status_updated_at.unwrap_or(r.started_at),
                pane,
                id: r.session_id,
                cwd: r.cwd,
                started_at: r.started_at,
                claude_dir: dir.clone(),
                foreground: p.foreground,
            });
        }
        // Keep the order fixed so the rows do not move around.
        found.sort_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
        found
    }

    /// The file with the conversation; there is none until the first prompt, and Claude deletes old ones.
    pub fn record(&self, session: &str) -> Option<PathBuf> {
        let name = format!("{session}.jsonl");
        self.dirs.iter().filter_map(|d| std::fs::read_dir(d.join("projects")).ok()).flatten().flatten().map(|d| d.path().join(&name)).find(|p| p.is_file())
    }

    /// Claude's last reply in a session, as Markdown. Read only when asked for.
    pub fn last_reply(&self, session: &str) -> Option<String> {
        let mut file = File::open(self.record(session)?).ok()?;
        let size = file.metadata().ok()?.len();
        let mut tail = TAIL;
        loop {
            let from = size.saturating_sub(tail);
            file.seek(SeekFrom::Start(from)).ok()?;
            let mut bytes = Vec::new();
            (&mut file).take(size - from).read_to_end(&mut bytes).ok()?;
            let (reply, whole) = reply_in(&bytes);
            if whole || from == 0 { return reply }
            tail *= 4;
        }
    }
}

/// The last reply in the end of a record, and whether its beginning is there too.
/// Every part of a message is on its own line, with the same message id.
fn reply_in(bytes: &[u8]) -> (Option<String>, bool) {
    let mut id = Value::Null;
    let mut parts: Vec<String> = Vec::new();
    let mut whole = false;
    // Lines cut in half are not valid JSON and are skipped.
    for row in bytes.rsplit(|b| *b == b'\n').filter_map(|line| serde_json::from_slice::<Value>(line).ok()) {
        let (kind, message) = (&row["type"], &row["message"]);
        if row["isSidechain"] == true || row["isApiErrorMessage"] == true || (kind != "assistant" && kind != "user") { continue }
        if !parts.is_empty() && (kind == "user" || message["id"] != id) {
            whole = true;
            break;
        }
        if kind == "user" { continue }
        for block in message["content"].as_array().into_iter().flatten().rev() {
            let text = block["text"].as_str().unwrap_or("").trim();
            if block["type"] == "text" && !text.is_empty() {
                id = message["id"].clone();
                parts.push(text.into());
            }
        }
    }
    parts.reverse();
    ((!parts.is_empty()).then(|| parts.join("\n\n")), whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn claude(files: &[(&str, &str)]) -> (tempfile::TempDir, Tracker) {
        let d = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let p = d.path().join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let t = Tracker::new(vec!["/missing".into(), d.path().into()]);
        (d, t)
    }
    fn alive(_: i32) -> Option<Process> { Some(Process { started_ms: 900, tty: 7, foreground: true }) }

    #[test]
    fn maps_status_and_finds_the_pane_by_terminal() {
        let (_d, t) = claude(&[
            ("sessions/2.json", r#"{"pid":2,"sessionId":"b","cwd":"/p/web","startedAt":2000,"status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":2500}"#),
            ("sessions/1.json", r#"{"pid":1,"sessionId":"a","cwd":"/p/api","startedAt":1000,"name":"Fix login","status":"busy"}"#),
            ("sessions/3.json", r#"{"pid":3,"sessionId":"c","startedAt":3000,"status":"shell"}"#),
            ("sessions/4.json", r#"{"pid":4,"sessionId":"d","cwd":"/p/web","name":"web-65","nameSource":"derived","startedAt":4000,"status":"idle"}"#),
        ]);
        let s = t.scan(&[(40, 6), (41, 7)], alive);
        let got: Vec<_> = s.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.status.as_str())).collect();
        assert_eq!(got, [("a", "Fix login", "working"), ("b", "", "waiting"), ("c", "", "background"), ("d", "", "idle")]);
        assert_eq!(s[1].waiting_for.as_deref(), Some("permission prompt"));
        assert_eq!((s[0].since, s[1].since), (1000, 2500));
        assert_eq!(s[0].pane, 41);
        // A session without a pane is outside Faust.
        assert_eq!(t.scan(&[(40, 6)], alive), []);
    }

    #[test]
    fn skips_dead_processes_reused_pids_and_unreadable_files() {
        let (_d, t) = claude(&[
            ("sessions/1.json", r#"{"pid":1,"sessionId":"dead","startedAt":1000}"#),
            ("sessions/2.json", r#"{"pid":2,"sessionId":"reused","startedAt":1000}"#),
            ("sessions/3.json", "{half"),
            ("sessions/3.abc.key", r#"{"pid":3,"sessionId":"key","startedAt":1000}"#),
        ]);
        let s = t.scan(&[(1, 0)], |pid| (pid != 1).then_some(Process { started_ms: 90_000, tty: 0, foreground: true }));
        assert_eq!(s, []);
        assert_eq!(Tracker::new(vec!["/missing".into()]).scan(&[(1, 7)], alive), []);
    }

    fn say(id: &str, text: &str) -> String {
        format!(r#"{{"type":"assistant","message":{{"id":"{id}","content":[{{"type":"text","text":"{text}"}}]}}}}"#) + "\n"
    }

    #[test]
    fn last_reply_joins_the_parts_of_one_message_and_skips_the_rest() {
        let log = [
            say("m1", "old"),
            say("m2", "first part"),
            r#"{"type":"assistant","message":{"id":"m2","content":[{"type":"tool_use","name":"Bash"}]}}"#.to_string() + "\n",
            say("m2", "second **part**"),
            r#"{"type":"user","message":{"content":"thanks"}}"#.to_string() + "\n",
            r#"{"type":"assistant","isSidechain":true,"message":{"id":"m3","content":[{"type":"text","text":"subagent"}]}}"#.to_string() + "\n",
            r#"{"type":"assistant","isApiErrorMessage":true,"message":{"id":"m4","content":[{"type":"text","text":"error"}]}}"#.to_string() + "\n",
            r#"{"type":"assistant","message":{"id":"m5","content":[{"type":"te"#.to_string(),
        ].concat();
        let (_d, t) = claude(&[("projects/-p-api/a.jsonl", &log), ("projects/-p-api/empty.jsonl", "")]);
        assert_eq!(t.last_reply("a").as_deref(), Some("first part\n\nsecond **part**"));
        assert_eq!(t.last_reply("empty"), None);
        assert_eq!(t.last_reply("missing"), None);
    }

    #[test]
    fn last_reply_is_found_behind_a_long_tool_result() {
        // The non-ASCII filler makes the reads start in the middle of a character.
        let long = format!("{{\"type\":\"user\",\"message\":{{\"content\":\"{}\"}}}}\n", "é".repeat(TAIL as usize * 3));
        let log = [long.clone(), say("m1", "café"), long].concat();
        let (_d, t) = claude(&[("projects/p/a.jsonl", &log)]);
        assert_eq!(t.last_reply("a").as_deref(), Some("café"));
    }

    #[test]
    fn reads_a_real_process() {
        let me = process(std::process::id() as i32).unwrap();
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert!(me.started_ms <= now && me.started_ms > now - 3_600_000);
        assert!(process(-1).is_none());
    }
}
