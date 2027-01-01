//! Voice: connects what is heard to the Claude Code session in the pane the user is in.
use crate::{listen::Listener, server::Hub, voice::{after_name, wants_quiet, Act, Talk}};
use objc2_app_kit::NSSound;
use objc2_foundation::NSString;
use std::{sync::Arc, time::{Duration, Instant}};

/// How long Claude Code may take to show that it is recording.
const START: Duration = Duration::from_millis(1500);
/// What the speakers said arrives as text a little later.
const ECHO: Duration = Duration::from_millis(1500);
const RETRY: Duration = Duration::from_secs(3);

enum Dictation { None, Starting(u32, Instant), On(u32) }

pub struct Conversation {
    hub: Arc<Hub>,
    language: String,
    listener: Option<Listener>,
    tried: Instant,
    talk: Talk,
    dictation: Dictation,
    /// When a reply was last being read aloud.
    spoke: Option<Instant>,
}

impl Conversation {
    /// `patience`: the silence that ends a request (ms).
    /// Call on the main thread, after permission is given.
    pub fn start(hub: Arc<Hub>, language: &str, patience: u64) -> anyhow::Result<Conversation> {
        let listener = Some(Listener::start(language)?);
        Ok(Conversation { hub, language: language.into(), listener, tried: Instant::now(), talk: Talk::new(patience), dictation: Dictation::None, spoke: None })
    }

    pub fn busy(&self) -> bool { self.talk.busy() }

    /// Call a few times a second.
    pub fn tick(&mut self) {
        if self.listener.as_ref().is_none_or(|l| !l.alive()) {
            if self.tried.elapsed() < RETRY { return }
            self.tried = Instant::now();
            self.stop_dictation();
            self.talk.reset();
            self.listener = None;
            self.listener = Listener::start(&self.language).inspect_err(|e| eprintln!("Could not listen again: {e}")).ok();
        }
        let Some(listener) = &mut self.listener else { return };
        let (text, now) = (listener.text(), listener.now());
        if listener.voice() { self.talk.voice(now) }
        // The microphone hears the replies too, and a reply can contain anything, also "Hey Asistan" and an
        // order. So while one is read the name only stops the reading; the request has to be said after it.
        let speaking = self.hub.speaker().speaking();
        if speaking { self.spoke = Some(Instant::now()) }
        if speaking && !matches!(self.dictation, Dictation::None) {
            // It would end up in the dictation.
            self.hub.speaker().hush();
        } else if matches!(self.dictation, Dictation::None) && self.spoke.is_some_and(|t| t.elapsed() < ECHO) {
            let called = if speaking { wants_quiet(&text, &self.hub.speaker().last()) } else { after_name(&text).is_some() };
            if called && speaking { self.hub.speaker().hush() }
            if called || !speaking && !text.is_empty() { listener.renew() }
            self.talk.reset();
            return;
        }
        if let Dictation::Starting(pane, since) = self.dictation {
            if self.hub.recording(pane) {
                self.dictation = Dictation::On(pane);
                sound("Tink");
            } else if since.elapsed() > START {
                self.hub.undo_dictate(pane);
                self.dictation = Dictation::None;
                self.talk.dictation_failed(now);
                sound("Tink");
            }
        }
        let (acts, renew) = self.talk.hear(&text, now);
        if renew { listener.renew() }
        for act in acts { self.act(act, now) }
    }

    fn act(&mut self, act: Act, now: u64) {
        match act {
            Act::Hush => self.hub.speaker().hush(),
            Act::Repeat => if let Err(e) = self.hub.speaker().again() { self.fail(&format!("Could not read the reply: {e}")) },
            Act::Interrupt => sound(if self.hub.interrupt() { "Pop" } else { "Basso" }),
            Act::Refuse => self.fail("Approve or deny with the keyboard; voice cannot do that."),
            Act::Dictate => match self.hub.dictate() {
                Some(pane) => self.dictation = Dictation::Starting(pane, Instant::now()),
                None if self.hub.can_listen() => {
                    self.talk.dictation_failed(now);
                    sound("Tink");
                }
                None => {
                    self.talk.reset();
                    self.no_session();
                }
            },
            Act::Finish { short } => {
                if let Dictation::On(pane) = self.dictation {
                    self.hub.finish_dictation(pane, short);
                    sound("Pop");
                }
                self.stop_dictation();
            }
            Act::Cancel => self.stop_dictation(),
            Act::Send(text) => if self.hub.say(&text) { sound("Pop") } else { self.no_session() },
        }
    }

    fn stop_dictation(&mut self) {
        match std::mem::replace(&mut self.dictation, Dictation::None) {
            Dictation::On(pane) => self.hub.cancel_dictation(pane),
            Dictation::Starting(pane, _) => self.hub.undo_dictate(pane),
            Dictation::None => {}
        }
    }

    fn no_session(&self) {
        self.fail("No Claude Code in this terminal is ready to listen; it may be waiting for your answer.");
    }

    fn fail(&self, text: &str) {
        sound("Basso");
        self.hub.complain(text);
    }
}

impl Drop for Conversation {
    fn drop(&mut self) { self.stop_dictation() }
}

fn sound(name: &str) {
    if let Some(sound) = NSSound::soundNamed(&NSString::from_str(name)) { sound.play(); }
}
