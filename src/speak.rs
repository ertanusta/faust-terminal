//! Reads Claude's replies aloud. Claude Code in Faust's panes runs `faust speak-hook` for its events
//! (see `shell/claude.zsh`), so nothing is installed into a Claude folder. A request made by voice is
//! answered aloud and a typed one in silence, unless "speak on" or "speak off" is typed in the session.
use crate::{config, kept};
use objc2_foundation::NSString;
use objc2_natural_language::NLLanguageRecognizer;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::Deserialize;
use serde_json::json;
use std::{io::Write, os::unix::fs::{DirBuilderExt, OpenOptionsExt}, path::{Path, PathBuf}, process::{Command, Stdio}, time::Duration};

const SHORT: usize = 350;
const FULL: usize = 4000;
/// A dictated request reaches Claude at most this much later; it may wait for the one before it.
const DICTATED: Duration = Duration::from_secs(600);
const HELP: &str = "speak on | off | auto | stop | again | short | full";

#[derive(Deserialize)]
struct Happened {
    hook_event_name: String,
    session_id: String,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    last_assistant_message: Option<String>,
}

pub struct Speaker {
    /// Holds a file for every session that speaks, the last reply and the number of the running `say`.
    dir: PathBuf,
    settings: PathBuf,
    say: PathBuf,
}

impl Speaker {
    /// `settings`: Faust's config.toml.
    pub fn new(settings: &Path) -> Speaker {
        let say = std::env::var_os("FAUST_SAY").map_or_else(|| "/usr/bin/say".into(), PathBuf::from);
        Speaker { dir: settings.with_file_name("speak"), settings: settings.into(), say }
    }

    /// Handles an event of Claude Code; returns what to print for it.
    fn handle(&self, input: &str) -> anyhow::Result<Option<String>> {
        let e: Happened = serde_json::from_str(input)?;
        anyhow::ensure!(!e.session_id.is_empty() && e.session_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "odd session id");
        let marker = self.dir.join(&e.session_id);
        let mode = std::fs::read_to_string(&marker).ok();
        let (asked, aloud) = (marker.with_extension("asked"), marker.with_extension("aloud"));
        let was_aloud = aloud.exists();
        if e.hook_event_name == "UserPromptSubmit" && let Some(command) = command(&e.prompt) {
            let answer = self.obey(command, &marker)?;
            let _ = std::fs::remove_file(asked);
            // A blocked prompt never reaches Claude, so it costs no tokens.
            return Ok(Some(json!({"decision": "block", "reason": answer}).to_string()));
        }
        // Events of silent sessions must not interrupt the one that speaks.
        let speaks = match mode.as_deref() { Some("off") => false, Some(_) => true, None => was_aloud };
        match e.hook_event_name.as_str() {
            "UserPromptSubmit" => {
                if spoken(&asked, &e.prompt) { std::fs::rename(asked, aloud)? } else if was_aloud { std::fs::remove_file(aloud)? }
                if speaks { self.hush() }
            }
            "SessionEnd" => {
                for file in [marker, asked, aloud] { let _ = std::fs::remove_file(file); }
                if speaks { self.hush() }
            }
            _ if !speaks => {}
            "Stop" => {
                let text = clean(&e.last_assistant_message.unwrap_or_default());
                self.write("last.txt", &text)?;
                self.speak(&shorten(&text, if mode.as_deref() == Some("full") { FULL } else { SHORT }))?;
            }
            "Notification" => {
                let turkish = language(&self.last()).as_deref() == Some("tr");
                self.speak(if turkish { "Onayını bekliyorum." } else { "I need your approval." })?;
            }
            _ => {}
        }
        Ok(None)
    }

    /// A request by voice is about to be sent to a session: its reply is to be read aloud. `text` is empty
    /// if only Claude Code knows it, because it took the dictation.
    pub fn asked(&self, session: &str, text: &str) {
        if !kept::valid_id(session) { return }
        if let Err(e) = self.write(&format!("{session}.asked"), text) { eprintln!("Could not note a spoken request: {e}") }
    }

    pub fn not_asked(&self, session: &str) {
        if kept::valid_id(session) { let _ = std::fs::remove_file(self.dir.join(format!("{session}.asked"))); }
    }

    fn obey(&self, command: &str, marker: &Path) -> anyhow::Result<&'static str> {
        let name = marker.file_name().unwrap_or_default().to_string_lossy();
        Ok(match command {
            "on" => { self.write(&name, "short")?; "Every reply in this session is read aloud. To stop: speak off" }
            "short" => { self.write(&name, "short")?; "Reading the beginning of each reply." }
            "full" => { self.write(&name, "full")?; "Reading whole replies." }
            "off" => { self.write(&name, "off")?; self.hush(); "No reply in this session is read aloud, also not to your voice. To change: speak auto" }
            "auto" => { let _ = std::fs::remove_file(marker); "Requests by voice are answered aloud, typed ones in silence." }
            "stop" => { self.hush(); "Stopped." }
            "again" => { self.again()?; "Reading the last reply." }
            _ => HELP,
        })
    }

    /// The last reply, as it is read.
    pub fn last(&self) -> String { std::fs::read_to_string(self.dir.join("last.txt")).unwrap_or_default() }

    /// Reads the whole last reply.
    pub fn again(&self) -> anyhow::Result<()> { self.speak(&self.last()) }

    pub fn hush(&self) {
        let file = self.dir.join("pid");
        let Some(pid) = std::fs::read_to_string(&file).ok().and_then(|p| p.parse::<i32>().ok()).filter(|p| *p > 1) else { return };
        let _ = std::fs::remove_file(file);
        // The number may belong to another program by now.
        let running = Command::new("/bin/ps").args(["-o", "command=", "-p", &pid.to_string()]).output();
        if running.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&*self.say.to_string_lossy())) {
            unsafe { libc::kill(pid, libc::SIGTERM); }
        }
    }

    /// Whether a reply is being read right now.
    pub fn speaking(&self) -> bool {
        let Some(pid) = std::fs::read_to_string(self.dir.join("pid")).ok().and_then(|p| p.parse::<i32>().ok()) else { return false };
        let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        // The number may belong to another program by now.
        n > 0 && Path::new(&*String::from_utf8_lossy(&path[..n as usize])) == self.say
    }

    fn speak(&self, text: &str) -> anyhow::Result<()> {
        self.hush();
        if text.is_empty() { return Ok(()) }
        let settings = config::load(&self.settings).unwrap_or_default();
        let mut say = Command::new(&self.say);
        if !settings.reply_voice.is_empty() {
            say.args(["-v", &settings.reply_voice]);
        } else if language(text).as_deref() == Some("tr") {
            // The system's voice may not know Turkish; this one comes with macOS.
            say.args(["-v", "Yelda"]);
        }
        let mut child = say.args(["-r", &settings.reply_speed.to_string(), "-f", "-"])
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        self.write("pid", &child.id().to_string())?;
        child.stdin.take().expect("piped").write_all(text.as_bytes())?;
        // For when the app itself speaks; a hook ends before this.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// Replies can be private: only this user can read them.
    fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(self.dir.join(name))?.write_all(text.as_bytes())
    }
}

/// `faust speak-hook`. Never fails: a problem here must not disturb Claude Code.
pub fn hook() {
    let Some(settings) = std::env::var_os("FAUST_SETTINGS") else { return };
    let input = std::io::read_to_string(std::io::stdin()).unwrap_or_default();
    match Speaker::new(Path::new(&settings)).handle(&input) {
        Ok(Some(answer)) => println!("{answer}"),
        Ok(None) => {}
        // Shown only with `claude --debug`.
        Err(e) => eprintln!("faust speak-hook: {e}"),
    }
}

/// "speak on" and the like. Anything else that begins with "speak" is a prompt for Claude.
fn command(prompt: &str) -> Option<&'static str> {
    let prompt = prompt.trim().trim_end_matches(['.', '!']).to_lowercase();
    let words: Vec<_> = prompt.split_whitespace().collect();
    match words[..] {
        ["speak"] => Some("help"),
        ["speak", word] => ["on", "off", "auto", "stop", "again", "short", "full"].into_iter().find(|c| *c == word),
        _ => None,
    }
}

/// Whether this prompt is the one that was spoken, and not one typed after it.
fn spoken(asked: &Path, prompt: &str) -> bool {
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    match std::fs::read_to_string(asked) {
        Ok(text) if text.is_empty() => asked.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age < DICTATED)),
        Ok(text) => words(prompt).contains(&words(&text)),
        Err(_) => false,
    }
}

fn language(text: &str) -> Option<String> {
    unsafe { NLLanguageRecognizer::dominantLanguageForString(&NSString::from_str(text)) }.map(|l| l.to_string())
}

/// Markdown as plain sentences for the ear: without code blocks, tables and addresses.
fn clean(markdown: &str) -> String {
    let (mut out, mut skip) = (String::new(), 0);
    for event in Parser::new_ext(markdown, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS) {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::Table(_)) => skip += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::Table) => skip -= 1,
            _ if skip > 0 => {}
            Event::Text(s) => out.extend(s.split_inclusive(' ').filter(|w| !w.contains("://")).flat_map(str::chars).filter(|c| !symbol(*c))),
            // Of a path only the file name is read.
            Event::Code(s) => out += &s.split(' ').map(|w| w.trim_end_matches('/').rsplit('/').next().unwrap_or(w)).collect::<Vec<_>>().join(" "),
            Event::SoftBreak | Event::HardBreak => out.push(' '),
            // A nested list ends the item it is in, too.
            Event::Start(Tag::List(_)) | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => {
                out.truncate(out.trim_end().len());
                if out.ends_with(|c: char| !".!?:…".contains(c)) { out.push('.') }
                out.push(' ');
            }
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Arrows, emoji and other pictures, which `say` would read by name.
fn symbol(c: char) -> bool { matches!(c, '\u{2190}'..='\u{2bff}' | '\u{fe0f}' | '\u{200d}' | '\u{1f000}'..='\u{1faff}') }

/// The sentences from the beginning that fit, and always the question at the end.
fn shorten(text: &str, limit: usize) -> String {
    let mut sentences = Vec::new();
    let mut from = 0;
    for (at, _) in text.match_indices(' ') {
        if text[..at].ends_with(['.', '!', '?', ':', '…']) {
            sentences.push(&text[from..at]);
            from = at + 1;
        }
    }
    sentences.push(&text[from..]);
    let cut = |s: &str| s.chars().take(limit).collect::<String>();
    let (mut kept, mut size) = (Vec::new(), 0);
    for s in &sentences {
        size += s.chars().count();
        if !kept.is_empty() && size > limit { break }
        kept.push(cut(s));
    }
    if kept.len() < sentences.len() && let Some(question) = sentences.last().filter(|s| s.ends_with('?')) { kept.push(cut(question)) }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_commands_are_taken() {
        assert_eq!(command(" Speak on. "), Some("on"));
        assert_eq!(command("speak"), Some("help"));
        assert_eq!(command("speak on the new design"), None);
        assert_eq!(command("speak louder"), None);
    }

    #[test]
    fn markdown_becomes_sentences_for_the_ear() {
        let text = "## Done ✅\n\nI fixed `src/app/login.rs` → see [the docs](https://a.b/c) or https://x.y now\n\n- **one**\n- two\n  - three\n\n```rust\nfn x() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nShall I commit?";
        assert_eq!(clean(text), "Done. I fixed login.rs see the docs or now. one. two. three. Shall I commit?");
    }

    #[test]
    fn a_long_reply_is_cut_but_keeps_its_question() {
        assert_eq!(shorten("Kısa. Uzun olan bu. Başka şey. Devam?", 12), "Kısa. Devam?");
        assert_eq!(shorten("Hepsi sığar. Tamam?", 100), "Hepsi sığar. Tamam?");
        assert_eq!(shorten("çok uzun tek cümle", 3), "çok");
        assert_eq!(shorten("", 10), "");
    }

    #[test]
    fn knows_whether_it_is_speaking() {
        let d = tempfile::tempdir().unwrap();
        let s = Speaker { dir: d.path().into(), settings: d.path().join("config.toml"), say: "/bin/sleep".into() };
        assert!(!s.speaking());
        let mut child = Command::new("/bin/sleep").arg("20").spawn().unwrap();
        s.write("pid", &child.id().to_string()).unwrap();
        assert!(s.speaking());
        assert!(!Speaker { say: "/usr/bin/say".into(), ..s }.speaking());
        let s = Speaker { dir: d.path().into(), settings: d.path().join("config.toml"), say: "/bin/sleep".into() };
        s.hush();
        child.wait().unwrap();
        assert!(!s.speaking());
    }

    #[test]
    fn the_language_is_recognized() {
        assert_eq!(language("Testler geçti, iki dosya değişti.").as_deref(), Some("tr"));
        assert_eq!(language("All tests pass and two files changed.").as_deref(), Some("en"));
    }
}
