//! Decides which alert drops from the notch while Faust is hidden. src/bubble.rs draws it.
use crate::sessions::Session;
use std::collections::{HashMap, HashSet};

/// How long a "done" alert stays on screen.
const DONE_MS: u64 = 5000;
const MAX_NAME: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    /// Something is needed from the user; otherwise a session has finished its work.
    pub waiting: bool,
    pub color: u8,
    /// Name of the tab.
    pub who: String,
    /// Name of the directory; empty if it adds nothing.
    pub dir: String,
    pub what: &'static str,
}

#[derive(Default)]
pub struct Alerts {
    status: HashMap<String, String>,
    /// Waits the user has already seen by opening Faust; they do not raise the alert again.
    seen: HashSet<(String, u64)>,
    done: Option<(String, u64)>,
}

impl Alerts {
    /// The alert to show right now. `open`: Faust is on screen.
    pub fn update(&mut self, sessions: &[Session], open: bool, now_ms: u64) -> Option<Alert> {
        for s in sessions {
            let before = self.status.get(&s.id).map(String::as_str);
            if s.status == "idle" && matches!(before, Some("working" | "background")) {
                self.done = Some((s.id.clone(), now_ms + DONE_MS));
            }
        }
        self.status = sessions.iter().map(|s| (s.id.clone(), s.status.clone())).collect();

        let waiting: Vec<_> = sessions.iter().filter(|s| s.status == "waiting").collect();
        let key = |s: &Session| (s.id.clone(), s.since);
        self.seen.retain(|k| waiting.iter().any(|s| key(s) == *k));
        if open {
            self.seen.extend(waiting.iter().map(|s| key(s)));
            self.done = None;
            return None;
        }
        if let Some(first) = waiting.iter().find(|s| !self.seen.contains(&key(s))) {
            return Some(match waiting.len() {
                1 => alert(first, true, reason(first)),
                n => Alert { waiting: true, color: first.color, who: format!("{n} sessions"), dir: String::new(), what: "need you" },
            });
        }
        let s = self.done.as_ref().filter(|(_, until)| now_ms < *until)
            .and_then(|(id, _)| sessions.iter().find(|s| s.id == *id && s.status == "idle"));
        if s.is_none() { self.done = None }
        s.map(|s| alert(s, false, "is done"))
    }
}

fn reason(s: &Session) -> &'static str {
    let why = s.waiting_for.as_deref().unwrap_or("");
    if why.contains("permission") || why.contains("approval") { "needs approval" }
    else if why.contains("question") || why.contains("input") { "has a question" }
    else { "needs you" }
}

fn alert(s: &Session, waiting: bool, what: &'static str) -> Alert {
    let dir = if s.project == s.tab { "" } else { &s.project };
    Alert { waiting, color: s.color, who: short(&s.tab), dir: short(dir), what }
}

fn short(full: &str) -> String {
    if full.chars().count() <= MAX_NAME { return full.into() }
    full.chars().take(MAX_NAME - 1).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str, status: &str, since: u64) -> Session {
        Session { id: id.into(), tab: id.into(), status: status.into(), since, ..Default::default() }
    }
    fn text(a: Option<Alert>) -> Option<String> { a.map(|a| format!("{} {}", a.who, a.what)) }
    fn see(a: &mut Alerts, list: &[Session], open: bool, now: u64) -> Option<String> { text(a.update(list, open, now)) }

    #[test]
    fn a_waiting_session_is_announced_until_it_is_answered() {
        let mut a = Alerts::default();
        let ask = |why: Option<&str>| [Session { waiting_for: why.map(Into::into), ..s("game", "waiting", 5) }];
        assert_eq!(see(&mut a, &ask(Some("permission prompt")), false, 0).as_deref(), Some("game needs approval"));
        assert_eq!(see(&mut a, &ask(Some("question")), false, 600_000).as_deref(), Some("game has a question"));
        assert_eq!(see(&mut a, &ask(None), false, 600_000).as_deref(), Some("game needs you"));
        assert_eq!(see(&mut a, &[s("game", "working", 9)], false, 600_001), None);
    }

    #[test]
    fn opening_faust_silences_what_was_seen_but_not_the_next_question() {
        let mut a = Alerts::default();
        assert!(see(&mut a, &[s("game", "waiting", 5)], false, 0).is_some());
        assert_eq!(see(&mut a, &[s("game", "waiting", 5)], true, 10), None);
        assert_eq!(see(&mut a, &[s("game", "waiting", 5)], false, 20), None);
        assert!(see(&mut a, &[s("game", "waiting", 30)], false, 30).is_some());
    }

    #[test]
    fn several_waiting_sessions_share_one_bubble() {
        let mut a = Alerts::default();
        assert_eq!(see(&mut a, &[s("a", "waiting", 1), s("b", "waiting", 2), s("c", "working", 3)], false, 0).as_deref(), Some("2 sessions need you"));
    }

    #[test]
    fn finishing_is_announced_briefly_and_only_when_hidden() {
        let mut a = Alerts::default();
        // A session that is already idle at launch does not count as just finished.
        assert_eq!(see(&mut a, &[s("web", "idle", 1)], false, 0), None);
        see(&mut a, &[s("web", "working", 2)], false, 100);
        assert_eq!(see(&mut a, &[s("web", "idle", 3)], false, 200).as_deref(), Some("web is done"));
        assert!(see(&mut a, &[s("web", "idle", 3)], false, 5199).is_some());
        assert_eq!(see(&mut a, &[s("web", "idle", 3)], false, 5200), None);

        see(&mut a, &[s("web", "working", 4)], true, 6000);
        assert_eq!(see(&mut a, &[s("web", "idle", 5)], true, 6100), None);
        assert_eq!(see(&mut a, &[s("web", "idle", 5)], false, 6200), None);
    }

    #[test]
    fn a_question_comes_before_a_finished_session() {
        let mut a = Alerts::default();
        see(&mut a, &[s("web", "working", 1), s("game", "working", 1)], false, 0);
        assert_eq!(see(&mut a, &[s("web", "idle", 2), s("game", "waiting", 2)], false, 10).as_deref(), Some("game needs you"));
    }

    #[test]
    fn long_names_stay_on_one_line() {
        let mut a = Alerts::default();
        let got = a.update(&[s(&"é".repeat(40), "waiting", 1)], false, 0).unwrap();
        assert_eq!(got.who, "é".repeat(23) + "…");
    }

    #[test]
    fn the_directory_is_shown_unless_the_tab_has_the_same_name() {
        let dir = |tab: &str| Alerts::default().update(&[Session { project: "web".into(), ..s(tab, "waiting", 1) }], false, 0).unwrap().dir;
        assert_eq!((dir("Tab 2").as_str(), dir("web").as_str()), ("web", ""));
    }
}
