//! Claude Code sessions running in Faust's panes.
//!
//! Claude writes `~/.claude/sessions/<pid>.json` for every session. The official way,
//! `claude agents --json`, gives the same information but starts a ~110 MB process on every call,
//! so the files are read directly. If the format changes, missing fields are left empty.
use crate::sprite::COLORS;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    status: Option<String>,
    waiting_for: Option<String>,
    status_updated_at: Option<u64>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub id: String,
    pub name: String,
    /// Name of the directory.
    pub project: String,
    /// The character's color; the same directory always gets the same one.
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
}

#[derive(Clone, Copy)]
pub struct Process { pub started_ms: u64, pub tty: u32 }

pub fn process(pid: i32) -> Option<Process> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let read = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    (read == size).then_some(Process {
        started_ms: info.pbi_start_tvsec * 1000 + info.pbi_start_tvusec / 1000,
        tty: info.e_tdev,
    })
}

pub struct Tracker {
    dir: PathBuf,
}

impl Tracker {
    /// `dir`: `~/.claude`
    pub fn new(dir: PathBuf) -> Tracker {
        Tracker { dir }
    }

    /// `panes`: numbers and terminal devices of Faust's panes.
    pub fn scan(&self, panes: &[(u32, u32)], process: impl Fn(i32) -> Option<Process>) -> Vec<Session> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(self.dir.join("sessions")).into_iter().flatten().flatten() {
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
                name: r.name.filter(|n| !n.is_empty()).unwrap_or_else(|| folder.clone()),
                project: folder,
                color: 0,
                status: status.into(),
                waiting_for: r.waiting_for.filter(|_| status == "waiting"),
                since: r.status_updated_at.unwrap_or(r.started_at),
                pane,
                id: r.session_id,
                cwd: r.cwd,
                started_at: r.started_at,
            });
        }
        // Keep the order fixed so the rows do not move around.
        found.sort_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
        paint(&mut found);
        found
    }
}

/// The color comes from the directory name; if taken, the next free one is used to keep projects apart.
fn paint(sessions: &mut [Session]) {
    for i in 0..sessions.len() {
        let (before, rest) = sessions.split_at_mut(i);
        let s = &mut rest[0];
        s.color = before.iter().find(|b| b.cwd == s.cwd).map(|b| b.color).unwrap_or_else(|| {
            let hash = s.cwd.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
            let wanted = |step| ((hash as usize + step) % COLORS) as u8;
            (0..COLORS).map(wanted).find(|c| before.iter().all(|b| b.color != *c)).unwrap_or(wanted(0))
        });
    }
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
        let t = Tracker::new(d.path().into());
        (d, t)
    }
    fn alive(_: i32) -> Option<Process> { Some(Process { started_ms: 900, tty: 7 }) }

    #[test]
    fn maps_status_and_finds_the_pane_by_terminal() {
        let (_d, t) = claude(&[
            ("sessions/2.json", r#"{"pid":2,"sessionId":"b","cwd":"/p/web","startedAt":2000,"status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":2500}"#),
            ("sessions/1.json", r#"{"pid":1,"sessionId":"a","cwd":"/p/api","startedAt":1000,"name":"Fix login","status":"busy"}"#),
            ("sessions/3.json", r#"{"pid":3,"sessionId":"c","startedAt":3000,"status":"shell"}"#),
            ("sessions/4.json", r#"{"pid":4,"sessionId":"d","startedAt":4000,"status":"idle"}"#),
        ]);
        let s = t.scan(&[(40, 6), (41, 7)], alive);
        let got: Vec<_> = s.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.status.as_str())).collect();
        assert_eq!(got, [("a", "Fix login", "working"), ("b", "web", "waiting"), ("c", "", "background"), ("d", "", "idle")]);
        assert_eq!(s[1].waiting_for.as_deref(), Some("permission prompt"));
        assert_eq!((s[0].since, s[1].since), (1000, 2500));
        assert_eq!(s[0].pane, 41);
        // A session without a pane is outside Faust.
        assert_eq!(t.scan(&[(40, 6)], alive), []);
    }

    #[test]
    fn projects_get_different_colors_and_keep_them() {
        let list = |n: usize| -> Vec<Session> { (0..n).map(|i| Session { cwd: format!("/p/{i}"), ..Default::default() }).collect() };
        let mut some = list(COLORS);
        paint(&mut some);
        let colors: std::collections::HashSet<_> = some.iter().map(|s| s.color).collect();
        assert_eq!(colors.len(), COLORS);
        // A session opened later does not change earlier colors; the same directory keeps its color.
        let mut more = list(COLORS + 3);
        more.push(more[1].clone());
        paint(&mut more);
        assert_eq!(some, more[..COLORS]);
        assert_eq!(more[COLORS + 3].color, more[1].color);
    }

    #[test]
    fn skips_dead_processes_reused_pids_and_unreadable_files() {
        let (_d, t) = claude(&[
            ("sessions/1.json", r#"{"pid":1,"sessionId":"dead","startedAt":1000}"#),
            ("sessions/2.json", r#"{"pid":2,"sessionId":"reused","startedAt":1000}"#),
            ("sessions/3.json", "{half"),
            ("sessions/3.abc.key", r#"{"pid":3,"sessionId":"key","startedAt":1000}"#),
        ]);
        let s = t.scan(&[(1, 0)], |pid| (pid != 1).then_some(Process { started_ms: 90_000, tty: 0 }));
        assert_eq!(s, []);
        assert_eq!(Tracker::new("/missing".into()).scan(&[(1, 7)], alive), []);
    }

    #[test]
    fn reads_a_real_process() {
        let me = process(std::process::id() as i32).unwrap();
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert!(me.started_ms <= now && me.started_ms > now - 3_600_000);
        assert!(process(-1).is_none());
    }
}
