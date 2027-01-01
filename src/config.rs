//! ~/.config/faust/config.toml
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub port: u16,
    /// How long to rest on the notch before opening (ms).
    pub hover_ms: u64,
    /// Panel size relative to the screen.
    pub width: f64,
    pub height: f64,
    pub hotkey: String,
    pub ai_model: String,
    /// The page that shows Claude sessions side by side. Toggled in the app's settings.
    pub claude_sessions: bool,
    /// The alert that drops from the notch when Claude is waiting and Faust is hidden.
    pub notch_alerts: bool,
    /// Listens for "Hey Asistan" and "Hey Claude".
    pub voice: bool,
    pub voice_hotkey: String,
    /// Language of the speech recognition. The names and commands are Turkish for now.
    pub voice_language: String,
    /// Seconds of silence after which what was said is sent.
    pub voice_pause: f64,
    /// The `say` voice for replies; empty picks one by the language of the reply.
    pub reply_voice: String,
    /// Words per minute.
    pub reply_speed: u32,
    /// Where Claude Code keeps its files, if not in `~/.claude`.
    pub claude_dir: String,
}

pub const DEFAULT_FILE: &str = "# Faust settings. Restart the app after editing this file.\n\
port = 7717\nhover_ms = 150\nwidth = 0.86\nheight = 0.68\nhotkey = \"Alt+Shift+Space\"\n\
# Model used by \"# question\": haiku or sonnet\nai_model = \"haiku\"\n\
# Agent page: the Claude Code sessions running in Faust, side by side\nclaude_sessions = true\n\
# Tell me at the notch when a session needs me while Faust is hidden\nnotch_alerts = true\n\
# Talk to Claude Code: \"Hey Asistan\"\nvoice = false\nvoice_hotkey = \"Alt+Shift+V\"\nvoice_language = \"tr-TR\"\n\
# Seconds of silence after which what you said is sent\nvoice_pause = 3.0\n\
# Replies read aloud after \"speak on\": a voice of the \"say\" command (empty: by language), words per minute\nreply_voice = \"\"\nreply_speed = 200\n\
# The Claude Code folder, such as \"~/.claude-work\". Empty: ~/.claude and those used in Faust\nclaude_dir = \"\"\n";

impl Default for Settings {
    fn default() -> Self {
        Settings { port: 7717, hover_ms: 150, width: 0.86, height: 0.68, hotkey: "Alt+Shift+Space".into(), ai_model: "haiku".into(), claude_sessions: true, notch_alerts: true, voice: false, voice_hotkey: "Alt+Shift+V".into(), voice_language: "tr-TR".into(), voice_pause: 3.0, reply_voice: "".into(), reply_speed: 200, claude_dir: "".into() }
    }
}

/// Writes a sample file if there is none.
pub fn load(path: &Path) -> anyhow::Result<Settings> {
    if !path.exists() {
        std::fs::write(path, DEFAULT_FILE)?;
    }
    Ok(toml::from_str(&std::fs::read_to_string(path)?)?)
}

/// Changes a single setting; the rest of the file and its comments stay as they are.
pub fn set_bool(path: &Path, key: &str, value: bool) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let is_key = |l: &str| l.split_once('=').is_some_and(|(k, _)| k.trim() == key);
    let mut lines: Vec<String> = text.lines().filter(|l| !is_key(l)).map(Into::into).collect();
    let at = text.lines().position(is_key).unwrap_or(lines.len());
    lines.insert(at, format!("{key} = {value}"));
    // A half-written config file would keep the app from starting, so write next to it first.
    let part = path.with_extension("toml.part");
    std::fs::write(&part, lines.join("\n") + "\n")?;
    std::fs::rename(part, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_writes_a_file_equal_to_the_defaults() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.toml");
        assert_eq!(load(&p).unwrap(), Settings::default());
        std::fs::write(&p, "ai_model = \"sonnet\"\n").unwrap();
        assert_eq!(load(&p).unwrap().ai_model, "sonnet");
        assert_eq!(load(&p).unwrap().port, 7717);
    }

    #[test]
    fn changing_one_setting_keeps_the_rest_of_the_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.toml");
        std::fs::write(&p, "# my note\nport = 9000\n").unwrap();
        set_bool(&p, "claude_sessions", false).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# my note\nport = 9000\nclaude_sessions = false\n");
        set_bool(&p, "claude_sessions", true).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# my note\nport = 9000\nclaude_sessions = true\n");
        assert_eq!(load(&p).unwrap().port, 9000);
    }
}
