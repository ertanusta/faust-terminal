//! What was said, turned into something to do. src/listen.rs does the hearing.

/// The sentence is over when nothing new is heard for this long.
const PAUSE_MS: u64 = 1300;
/// After a lone "Hey Claude", how long the next sentence counts as addressed to Claude.
const ATTENTION_MS: u64 = 8000;

const HEY: [&str; 8] = ["hey", "hay", "ey", "hei", "he", "hej", "hi", "heyy"];
/// What the Turkish recognizer sometimes makes of "hey". Too common a word to accept before every name.
const HEY_TR: &str = "şey";
/// A Turkish word, so it is recognized reliably.
const NAME_TR: &str = "asistan";
/// "Claude" is not a Turkish word; the recognizer writes it in many ways.
const NAME: [&str; 21] = [
    "claude", "cloud", "clod", "clot", "claud", "clode", "klod", "klot", "kloud", "klaud", "klout", "klode",
    "kılod", "kolod", "glod", "claudia", "clouds", "krod", "klo", "clo", ICLOUD,
];
/// "Hey Claude" often comes out as this, also with the "hey" lost or misheard.
const ICLOUD: &str = "icloud";

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Only the name; the request is expected next.
    Name,
    Prompt(String),
    Hush,
    Repeat,
    Interrupt,
    Approve,
    Deny,
}

fn plain(word: &str) -> String {
    // Rust lowercases "I" to "i" and "İ" to "i" plus a combining dot; Turkish needs "ı" and "i".
    word.chars().filter(|c| c.is_alphanumeric())
        .flat_map(|c| match c { 'I' => vec!['ı'], 'İ' => vec!['i'], c => c.to_lowercase().collect() })
        .collect()
}

/// The words after "Hey Asistan" or "Hey Claude"; `None` if neither was said.
pub fn after_name(text: &str) -> Option<&str> {
    let mut at = 0;
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        let start = at + text[at..].find(word)?;
        at = start + word.len();
        words.push((plain(word), at));
    }
    let pair = words.windows(2).find(|w| {
        let (hey, name) = (w[0].0.as_str(), w[1].0.as_str());
        HEY.contains(&hey) && (NAME.contains(&name) || name == NAME_TR) || hey == HEY_TR && name == NAME_TR || ["ha", "a"].contains(&hey) && name == ICLOUD
    });
    let end = match pair {
        Some(pair) => pair[1].1,
        None => words.first().filter(|w| w.0 == ICLOUD)?.1,
    };
    Some(text[end..].trim_start_matches(|c: char| !c.is_alphanumeric()).trim_end())
}

pub fn meaning(request: &str) -> Said {
    let words: Vec<String> = request.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
    match words.join(" ").as_str() {
        "" => Said::Name,
        "sus" | "sessiz ol" | "tamam sus" | "sesi kes" => Said::Hush,
        "tekrar" | "tekrar oku" | "tekrar et" | "bir daha oku" | "baştan oku" => Said::Repeat,
        "dur" | "durdur" | "iptal" | "iptal et" => Said::Interrupt,
        "onayla" | "onaylıyorum" | "izin ver" => Said::Approve,
        // Typed like this, they turn reading aloud on and off; see `speak`.
        "sesli aç" | "sesi aç" => Said::Prompt("speak on".into()),
        "sesli kapat" | "sesi kapat" => Said::Prompt("speak off".into()),
        "reddet" | "reddediyorum" | "izin verme" => Said::Deny,
        _ => Said::Prompt(request.trim().into()),
    }
}

/// Joins what the recognizer reports: after a short pause it starts over with an empty text.
#[derive(Default)]
pub struct Script { before: String, part: String, closed: bool }

impl Script {
    /// `closed`: the recognizer is done with this part; what comes next is new.
    pub fn report(&mut self, text: &str, closed: bool) {
        if text.is_empty() { return }
        if self.closed && text != self.part {
            self.before = self.text();
        }
        self.part = text.into();
        self.closed = closed;
    }

    pub fn text(&self) -> String {
        if self.before.is_empty() { self.part.clone() } else { format!("{} {}", self.before, self.part) }
    }
}

/// Follows a sentence as it is being recognized and tells when it is over.
#[derive(Default)]
pub struct Ear {
    text: String,
    began: u64,
    changed: u64,
    attentive_until: u64,
}

impl Ear {
    /// `text`: everything recognized since the last sentence ended.
    pub fn hear(&mut self, text: &str, now_ms: u64) {
        if text != self.text {
            if self.text.is_empty() { self.began = now_ms }
            self.text = text.into();
            self.changed = now_ms;
        }
    }

    /// The name was said and the rest is awaited; the notch shows it.
    pub fn attentive(&self, now_ms: u64) -> bool {
        now_ms < self.attentive_until || after_name(&self.text).is_some()
    }

    /// The sentence that has just ended, as heard, and what it means if it was for Claude.
    pub fn pause(&mut self, now_ms: u64) -> Option<(String, Option<Said>)> {
        if self.text.trim().is_empty() || now_ms < self.changed + PAUSE_MS { return None }
        let text = std::mem::take(&mut self.text);
        // Attention counts from when the sentence began to be heard, not from when it ended.
        let attentive = self.began < std::mem::take(&mut self.attentive_until);
        let said = match after_name(&text) {
            Some(rest) => Some(meaning(rest)),
            None if attentive => Some(meaning(&text)),
            None => None,
        };
        if said == Some(Said::Name) { self.attentive_until = now_ms + ATTENTION_MS }
        Some((text, said))
    }
}

/// A lone "Hey Claude" followed by this much silence starts Claude Code's own dictation.
const READY_MS: u64 = 500;
/// Dictation allows longer thinking pauses than a command.
const DICTATION_PAUSE_MS: u64 = 2000;
const DICTATION_WAIT_MS: u64 = 8000;
/// Claude Code sends a dictated prompt by itself only from this many words on.
const SENT_WORDS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The name was heard: whatever is being read aloud should stop.
    Hush,
    Repeat,
    Interrupt,
    /// Approving by voice is not supported; say so.
    Refuse,
    /// Start Claude Code's dictation; answer with `Talk::dictation_failed` if it did not start.
    Dictate,
    /// Stop the dictation. `short`: Claude Code will leave the text unsent.
    Finish { short: bool },
    Cancel,
    Send(String),
}

/// The conversation: when to start Claude Code's dictation and when to act at once.
#[derive(Default)]
pub struct Talk {
    ear: Ear,
    named: bool,
    dictating: Option<u64>,
}

impl Talk {
    /// What to do now, and whether the recognizer should start over.
    pub fn hear(&mut self, text: &str, now_ms: u64) -> (Vec<Act>, bool) {
        self.ear.hear(text, now_ms);
        let quiet = now_ms.saturating_sub(self.ear.changed);
        if let Some(since) = self.dictating {
            if text.is_empty() {
                if now_ms < since + DICTATION_WAIT_MS { return (vec![], false) }
                self.dictating = None;
                return (vec![Act::Cancel], true);
            }
            if quiet < DICTATION_PAUSE_MS { return (vec![], false) }
            self.dictating = None;
            self.ear = Ear::default();
            let words = text.split_whitespace().count();
            let cancel = matches!(meaning(text), Said::Hush | Said::Interrupt | Said::Deny);
            return (vec![if cancel { Act::Cancel } else { Act::Finish { short: words < SENT_WORDS } }], true);
        }
        let mut acts = Vec::new();
        let rest = after_name(text);
        if rest.is_some() && !self.named {
            self.named = true;
            acts.push(Act::Hush);
        }
        if rest == Some("") && quiet >= READY_MS {
            *self = Talk { dictating: Some(now_ms), ..Talk::default() };
            acts.push(Act::Dictate);
            return (acts, true);
        }
        let Some((_, said)) = self.ear.pause(now_ms) else { return (acts, false) };
        self.named = false;
        acts.extend(match said {
            Some(Said::Prompt(text)) => Some(Act::Send(text)),
            Some(Said::Repeat) => Some(Act::Repeat),
            Some(Said::Interrupt) => Some(Act::Interrupt),
            Some(Said::Approve | Said::Deny) => Some(Act::Refuse),
            Some(Said::Hush | Said::Name) | None => None,
        });
        (acts, true)
    }

    /// Without Claude Code's dictation, the next sentence as heard here is the request.
    pub fn dictation_failed(&mut self, now_ms: u64) {
        self.dictating = None;
        self.ear.attentive_until = now_ms + ATTENTION_MS;
    }

    pub fn busy(&self) -> bool { self.named || self.dictating.is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_found_however_it_is_spelled() {
        assert_eq!(after_name("Hey Claude, testleri çalıştır."), Some("testleri çalıştır."));
        assert_eq!(after_name("Hey klod testleri çalıştır"), Some("testleri çalıştır"));
        assert_eq!(after_name("şey HEY CLOUD README dosyasını aç"), Some("README dosyasını aç"));
        assert_eq!(after_name("hey Claude"), Some(""));
        assert_eq!(after_name("Şey asistan onayla"), Some("onayla"));
        assert_eq!(after_name("Hey Asistan, testleri çalıştır"), Some("testleri çalıştır"));
        assert_eq!(after_name("asistan işe başladı"), None);
        assert_eq!(after_name("şey cloud sunucu"), None);
        assert_eq!(after_name("Ha iCloud testleri çalıştır"), Some("testleri çalıştır"));
        assert_eq!(after_name("iCloud testleri çalıştır"), Some("testleri çalıştır"));
        assert_eq!(after_name("Bunu iCloud hesabına yükle"), None);
        assert_eq!(after_name("Claude bugün yavaş"), None);
        assert_eq!(after_name("hey arkadaşlar cloud sunucu"), None);
        assert_eq!(after_name(""), None);
    }

    #[test]
    fn a_short_pause_does_not_lose_the_beginning() {
        let mut s = Script::default();
        for (text, closed) in [("Hey", false), ("Hey Claude", true), ("", false), ("Test", false), ("Testleri çalıştır", false), ("Testleri çalıştır", true), ("Testleri çalıştır", true)] {
            s.report(text, closed);
        }
        assert_eq!(s.text(), "Hey Claude Testleri çalıştır");
    }

    #[test]
    fn short_commands_are_told_apart_from_requests() {
        assert_eq!(meaning("Sus."), Said::Hush);
        assert_eq!(meaning("Tekrar oku"), Said::Repeat);
        assert_eq!(meaning("DUR!"), Said::Interrupt);
        assert_eq!(meaning("İptal et"), Said::Interrupt);
        assert_eq!(meaning("ONAYLIYORUM"), Said::Approve);
        assert_eq!(meaning("izin verme"), Said::Deny);
        assert_eq!(meaning("durumu anlat"), Said::Prompt("durumu anlat".into()));
        assert_eq!(meaning(" , "), Said::Name);
    }

    #[test]
    fn a_sentence_ends_with_a_pause() {
        let mut e = Ear::default();
        e.hear("hey claude", 1000);
        assert!(e.attentive(1000));
        e.hear("hey claude testleri çalıştır", 2000);
        assert_eq!(e.pause(3000), None);
        let (_, said) = e.pause(3300).unwrap();
        assert_eq!(said, Some(Said::Prompt("testleri çalıştır".into())));
        assert_eq!(e.pause(9000), None);
        assert!(!e.attentive(3300));
    }

    #[test]
    fn talk_that_is_not_for_claude_means_nothing() {
        let mut e = Ear::default();
        e.hear("akşam ne yiyoruz", 1000);
        assert_eq!(e.pause(5000), Some(("akşam ne yiyoruz".into(), None)));
    }

    #[test]
    fn the_request_may_come_after_a_breath_but_not_much_later() {
        let mut e = Ear::default();
        e.hear("hey claude", 1000);
        assert_eq!(e.pause(2300).unwrap().1, Some(Said::Name));
        e.hear("testleri çalıştır", 6000);
        assert_eq!(e.pause(7300).unwrap().1, Some(Said::Prompt("testleri çalıştır".into())));
        e.hear("bunu duyma", 8000);
        assert_eq!(e.pause(9300).unwrap().1, None);

        e.hear("hey claude", 20_000);
        e.pause(21_300);
        e.hear("çok geç", 40_000);
        assert_eq!(e.pause(41_300).unwrap().1, None);
    }

    /// Says each text at its time and collects what was done.
    fn talk(t: &mut Talk, said: &[(&str, u64)]) -> Vec<Act> {
        said.iter().flat_map(|(text, at)| t.hear(text, *at).0).collect()
    }

    #[test]
    fn the_name_alone_starts_dictation_and_silence_ends_it() {
        let mut t = Talk::default();
        assert_eq!(talk(&mut t, &[("hey asistan", 1000), ("hey asistan", 1400)]), [Act::Hush]);
        assert_eq!(talk(&mut t, &[("hey asistan", 1500)]), [Act::Dictate]);
        assert_eq!(talk(&mut t, &[("", 1600), ("testleri çalıştır ve", 3000), ("testleri çalıştır ve", 4900)]), []);
        assert_eq!(talk(&mut t, &[("testleri çalıştır ve", 5000)]), [Act::Finish { short: false }]);
        assert!(!t.busy());
    }

    #[test]
    fn dictation_can_be_short_canceled_or_empty() {
        for (said, act) in [("devam et", Act::Finish { short: true }), ("iptal", Act::Cancel), ("", Act::Cancel)] {
            let mut t = Talk::default();
            talk(&mut t, &[("hey asistan", 1000), ("hey asistan", 1500)]);
            assert_eq!(talk(&mut t, &[(said, 2000), (said, 9500)]), [act], "{said:?}");
        }
    }

    #[test]
    fn a_request_in_one_breath_is_sent_as_heard() {
        let mut t = Talk::default();
        assert_eq!(talk(&mut t, &[("hey asistan", 1000), ("hey asistan testleri çalıştır", 1300), ("hey asistan testleri çalıştır", 2600)]),
            [Act::Hush, Act::Send("testleri çalıştır".into())]);
        assert_eq!(talk(&mut t, &[("hey asistan tekrar oku", 4000), ("hey asistan tekrar oku", 5300)]), [Act::Hush, Act::Repeat]);
        assert_eq!(talk(&mut t, &[("hey asistan onayla", 7000), ("hey asistan onayla", 8300)]), [Act::Hush, Act::Refuse]);
        assert_eq!(talk(&mut t, &[("akşam ne yiyoruz", 9000), ("akşam ne yiyoruz", 10_300)]), []);
    }

    #[test]
    fn without_dictation_the_next_sentence_is_sent_as_heard() {
        let mut t = Talk::default();
        talk(&mut t, &[("hey asistan", 1000), ("hey asistan", 1500)]);
        t.hear("testleri", 2000);
        t.dictation_failed(2500);
        assert_eq!(talk(&mut t, &[("testleri çalıştır", 2600), ("testleri çalıştır", 3900)]), [Act::Send("testleri çalıştır".into())]);
    }
}
