//! Holds back the output of terminals nobody is looking at.
//! Every message wakes the page up, and drawing nothing cost more there than drawing the visible terminal.
use std::time::{Duration, Instant};

const HOLD: Duration = Duration::from_secs(1);
const MAX_HELD: usize = 256 * 1024;

/// Frame: 4 bytes of pane number, then raw output.
pub type Frame = (u32, Vec<u8>);

pub fn add(frames: &mut Vec<Frame>, id: u32, bytes: &[u8]) -> usize {
    match frames.iter_mut().find(|(i, _)| *i == id) {
        Some((_, frame)) => frame.extend_from_slice(bytes),
        None => frames.push((id, [&id.to_be_bytes(), bytes].concat())),
    }
    bytes.len()
}

#[derive(Default)]
pub struct Hold {
    /// None until the page says what it shows; everything is sent right away then.
    shown: Option<Vec<u32>>,
    frames: Vec<Frame>,
    len: usize,
    due: Option<Instant>,
}

impl Hold {
    /// Returns what was held for the terminals that are now visible.
    pub fn show(&mut self, ids: Vec<u32>) -> Vec<Frame> {
        let ready = self.take(|id| ids.contains(&id));
        self.shown = Some(ids);
        ready
    }

    /// Returns what has to be sent now.
    pub fn pass(&mut self, frame: Frame) -> Vec<Frame> {
        let (id, bytes) = (frame.0, &frame.1[4..]);
        if self.shown.as_ref().is_none_or(|s| s.contains(&id)) {
            return vec![frame];
        }
        let urgent = asks(bytes);
        self.len += add(&mut self.frames, id, bytes);
        if self.len > MAX_HELD { return self.all() }
        if urgent { return self.take(|i| i == id) }
        self.due.get_or_insert_with(|| Instant::now() + HOLD);
        Vec::new()
    }

    pub fn due(&self) -> Option<Instant> { self.due }

    pub fn all(&mut self) -> Vec<Frame> { self.take(|_| true) }

    fn take(&mut self, wanted: impl Fn(u32) -> bool) -> Vec<Frame> {
        let (ready, rest) = std::mem::take(&mut self.frames).into_iter().partition(|(id, _)| wanted(*id));
        self.frames = rest;
        self.len = self.frames.iter().map(|(_, f)| f.len() - 4).sum();
        if self.frames.is_empty() { self.due = None }
        ready
    }
}

/// Is the program waiting for an answer from the terminal (cursor position, version, colors)?
fn asks(bytes: &[u8]) -> bool {
    bytes.iter().enumerate().filter(|(_, b)| **b == 0x1b).any(|(i, _)| {
        let rest = &bytes[i + 1..];
        match rest.first() {
            Some(b'P') => true,
            Some(b'[') => {
                let body = &rest[1..];
                let Some(end) = body.iter().position(|b| (0x40..=0x7e).contains(b)) else { return false };
                let args = &body[..end];
                match body[end] {
                    b'c' | b'n' | b't' => true,
                    b'q' => args.first() == Some(&b'>'),
                    b'u' => args == b"?",
                    b'p' => args.last() == Some(&b'$'),
                    _ => false,
                }
            }
            Some(b']') => {
                let end = rest.iter().position(|b| matches!(b, 0x07 | 0x1b)).unwrap_or(rest.len());
                rest[..end].last() == Some(&b'?')
            }
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(id: u32, text: &str) -> Frame {
        let mut frames = Vec::new();
        add(&mut frames, id, text.as_bytes());
        frames.remove(0)
    }

    #[test]
    fn nothing_is_held_until_the_page_says_what_it_shows() {
        let mut h = Hold::default();
        assert_eq!(h.pass(frame(1, "a")), [frame(1, "a")]);
        assert_eq!(h.due(), None);
    }

    #[test]
    fn hidden_output_joins_up_and_leaves_in_order() {
        let mut h = Hold::default();
        h.show(vec![1]);
        assert_eq!(h.pass(frame(1, "a")), [frame(1, "a")]);
        for text in ["b", "c"] { assert!(h.pass(frame(2, text)).is_empty()); }
        assert!(h.pass(frame(3, "x")).is_empty());
        assert_eq!(h.show(vec![2]), [frame(2, "bc")]);
        assert!(h.due().is_some());
        assert_eq!(h.all(), [frame(3, "x")]);
        assert_eq!(h.due(), None);
    }

    #[test]
    fn a_question_takes_the_output_before_it_along() {
        let mut h = Hold::default();
        h.show(vec![]);
        assert!(h.pass(frame(1, "a")).is_empty());
        assert_eq!(h.pass(frame(1, "\x1b[6n")), [frame(1, "a\x1b[6n")]);
    }

    #[test]
    fn a_flood_does_not_pile_up() {
        let mut h = Hold::default();
        h.show(vec![]);
        assert_eq!(h.pass(frame(1, &"x".repeat(MAX_HELD + 1))).len(), 1);
        assert_eq!((h.len, h.due()), (0, None));
    }

    #[test]
    fn questions_are_told_apart_from_drawing() {
        for q in ["\x1b[c", "\x1b[>c", "\x1b[6n", "\x1b[>0q", "\x1b[?u", "\x1b[?2026$p", "\x1b]11;?\x07", "\x1b]4;1;?\x1b\\", "\x1bP+q544e\x1b\\"] {
            assert!(asks(q.as_bytes()), "{q:?}");
        }
        for d in ["ready?", "\x1b[31mred?\x1b[0m", "\x1b[2K", "\x1b[u", "\x1b[>1u", "\x1b[0 q", "\x1b[?2026h", "\x1b]0;title\x07", "\x1b[", "\x1b"] {
            assert!(!asks(d.as_bytes()), "{d:?}");
        }
    }
}
