//! Remaining usage of the Claude account (5-hour and weekly).
//!
//! Claude Code gives this information only to the status line command. `claude` in Faust's panes
//! (shell/faust.zsh) writes that JSON to a file; it is read here, without connecting to the account.
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashMap, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Window {
    /// Percentage left.
    pub left: u8,
    /// When it resets (Unix seconds).
    pub resets_at: u64,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    /// When the information arrived (Unix ms).
    pub at: u64,
}

pub struct Meter {
    path: PathBuf,
    stamp: Option<(SystemTime, u64)>,
    /// Total time the sessions have spent in the API; if it has not grown, there is no new reply.
    seen: HashMap<String, u64>,
    usage: Usage,
}

impl Meter {
    pub fn new(path: PathBuf) -> Meter {
        Meter { path, stamp: None, seen: HashMap::new(), usage: Usage::default() }
    }

    pub fn read(&mut self) -> &Usage {
        self.refresh();
        &self.usage
    }

    /// If the file has not changed or is half written, the current value stays.
    fn refresh(&mut self) -> Option<()> {
        let meta = std::fs::metadata(&self.path).ok()?;
        let modified = meta.modified().ok()?;
        let stamp = Some((modified, meta.len()));
        if self.stamp == stamp { return None }
        self.stamp = stamp;
        let v: Value = serde_json::from_slice(&std::fs::read(&self.path).ok()?).ok()?;

        let limits = &v["rate_limits"];
        let (five_hour, seven_day) = (window(&limits["five_hour"]), window(&limits["seven_day"]));
        if five_hour.is_none() && seven_day.is_none() { return None }

        // An idle session writes its old value when redrawn; only a new reply counts.
        let session = v["session_id"].as_str()?;
        let spent = v["cost"]["total_api_duration_ms"].as_f64().unwrap_or(0.0) as u64;
        if self.seen.len() > 200 { self.seen.clear() }
        if self.seen.insert(session.into(), spent) == Some(spent) { return None }

        // An expired window drops out of the JSON; the page hides it by its reset time.
        self.usage.five_hour = five_hour.or(self.usage.five_hour.take());
        self.usage.seven_day = seven_day.or(self.usage.seven_day.take());
        self.usage.at = modified.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
        Some(())
    }
}

fn window(v: &Value) -> Option<Window> {
    Some(Window {
        left: (100.0 - v["used_percentage"].as_f64()?).round().clamp(0.0, 100.0) as u8,
        resets_at: v["resets_at"].as_f64()? as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(session: &str, api_ms: u64, five: f64, week: f64) -> String {
        format!(r#"{{"session_id":"{session}","cost":{{"total_api_duration_ms":{api_ms}}},"rate_limits":{{"five_hour":{{"used_percentage":{five},"resets_at":5000}},"seven_day":{{"used_percentage":{week},"resets_at":9000}}}}}}"#)
    }
    fn meter() -> (tempfile::TempDir, Meter) {
        let d = tempfile::tempdir().unwrap();
        let m = Meter::new(d.path().join("usage.json"));
        (d, m)
    }
    fn left(u: &Usage) -> (Option<u8>, Option<u8>) {
        (u.five_hour.as_ref().map(|w| w.left), u.seven_day.as_ref().map(|w| w.left))
    }

    #[test]
    fn turns_used_into_left() {
        let (_d, mut m) = meter();
        assert_eq!(*m.read(), Usage::default());
        std::fs::write(&m.path, json("a", 10, 37.6, 120.0)).unwrap();
        let u = m.read().clone();
        assert_eq!(u.five_hour, Some(Window { left: 62, resets_at: 5000 }));
        assert_eq!(u.seven_day, Some(Window { left: 0, resets_at: 9000 }));
        assert!(u.at > 0);
    }

    #[test]
    fn an_idle_session_redrawing_does_not_bring_back_old_numbers() {
        let (_d, mut m) = meter();
        for (text, want) in [
            (json("a", 10, 20.0, 5.0), (80, 95)),
            (json("bb", 10, 50.0, 6.0), (50, 94)),
            // "a" was redrawn without a new reply.
            (json("a", 10, 20.0, 5.0), (50, 94)),
            // The limit can reset early: a drop that comes with a new reply is valid.
            (json("bb", 1000, 1.0, 1.0), (99, 99)),
        ] {
            std::fs::write(&m.path, text).unwrap();
            assert_eq!(left(m.read()), (Some(want.0), Some(want.1)));
        }
    }

    #[test]
    fn missing_or_broken_data_keeps_the_last_known_value() {
        let (_d, mut m) = meter();
        for broken in ["", "{half", r#"{"session_id":"x"}"#, r#"{"session_id":"x","rate_limits":{"five_hour":{"used_percentage":null}}}"#] {
            std::fs::write(&m.path, broken).unwrap();
            assert_eq!(*m.read(), Usage::default());
        }
        std::fs::write(&m.path, json("a", 10, 20.0, 5.0)).unwrap();
        m.read();
        // A newly opened session has no limit information until its first reply.
        std::fs::write(&m.path, r#"{"session_id":"new","cost":{"total_api_duration_ms":0}}"#).unwrap();
        assert_eq!(left(m.read()), (Some(80), Some(95)));
        // The limit information can also arrive later for the same reply.
        std::fs::write(&m.path, json("new", 0, 30.0, 6.0)).unwrap();
        assert_eq!(left(m.read()), (Some(70), Some(94)));
        std::fs::remove_file(&m.path).unwrap();
        assert_eq!(left(m.read()), (Some(70), Some(94)));
    }
}
