//! What to do when the panel loses focus.
//!
//! macOS takes the focus when Mission Control opens and brings the previous app to the front. That looks
//! the same as clicking another window, so we wait briefly to find out whether it is Mission Control.

use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType};
use objc2_core_graphics::{
    kCGWindowLayer, CGEventSource, CGEventSourceStateID, CGEventType, CGWindowListCopyWindowInfo, CGWindowListOption,
};

/// If Mission Control has not shown up within this time, the focus is really gone.
const WAIT_MS: u64 = 1500;

/// A three-finger swipe at most this long before the blur counts as its cause.
pub const SWIPE_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next { Keep, Hide, Refocus }

#[derive(Default)]
pub struct Blur { since: Option<u64>, mission: bool }

impl Blur {
    /// `direct`: a click, Cmd+Tab, or a new app coming to the front.
    pub fn lost(&mut self, now_ms: u64, direct: bool) -> Next {
        self.reset();
        if direct { return Next::Hide }
        self.since = Some(now_ms);
        Next::Keep
    }
    pub fn reset(&mut self) { *self = Blur::default() }
    /// Time since the focus was lost; None when not waiting.
    pub fn waiting(&self, now_ms: u64) -> Option<u64> { self.since.map(|s| now_ms - s) }
    /// `dock`: the Dock layer is in place (Mission Control is closed). `swipe_ms`: time since the last
    /// three-finger swipe. `clicked`: there was a click after the focus was lost.
    pub fn update(&mut self, now_ms: u64, dock: bool, swipe_ms: u64, clicked: bool) -> Next {
        let Some(waited) = self.waiting(now_ms) else { return Next::Keep };
        self.mission |= !dock;
        // Mission Control takes a moment to open after the swipe; closing needs a shorter wait.
        let settle = if self.mission { 300 } else { 800 };
        if !dock || swipe_ms < settle { return Next::Keep }
        let next = if clicked {
            Next::Hide
        } else if self.mission || swipe_ms < waited + SWIPE_MS {
            Next::Refocus
        } else if waited >= WAIT_MS {
            Next::Hide
        } else {
            return Next::Keep;
        };
        self.reset();
        next
    }
}

/// The Dock's full-screen layer. It is always there and disappears only while Mission Control is open.
/// Window names are not read, so no screen recording permission is needed.
pub fn dock_layer() -> bool {
    const DOCK_LEVEL: i32 = 20;
    let Some(windows) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else { return true };
    // The list always holds one dictionary per window.
    let windows = unsafe { windows.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    windows.iter().any(|w| {
        let layer = w.get(unsafe { kCGWindowLayer }).and_then(|v| v.downcast::<CFNumber>().ok());
        layer.and_then(|n| n.as_i32()) == Some(DOCK_LEVEL)
    })
}

fn since(event: CGEventType) -> u64 {
    (CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, event) * 1000.0) as u64
}
/// Time since the last click (ms).
pub fn since_click() -> u64 {
    since(CGEventType::LeftMouseDown).min(since(CGEventType::RightMouseDown))
}
/// Time since a key such as Cmd was pressed or released (ms); this is how Cmd+Tab is noticed.
pub fn since_modifier() -> u64 { since(CGEventType::FlagsChanged) }
/// Time since the last three (or four) finger swipe (ms). The event type is undocumented;
/// if macOS stops counting it, the Dock layer check still remains.
pub fn since_swipe() -> u64 { since(CGEventType(30)) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_elsewhere_hides_at_once() {
        let mut b = Blur::default();
        assert_eq!(b.lost(0, true), Next::Hide);
        assert_eq!(b.waiting(10), None);
    }

    /// No three-finger swipe for a long time.
    const NO_SWIPE: u64 = 1_000_000;

    #[test]
    fn leaving_mission_control_returns_to_the_panel() {
        let mut b = Blur::default();
        assert_eq!(b.lost(1000, false), Next::Keep);
        assert_eq!(b.update(1060, true, NO_SWIPE, false), Next::Keep);
        assert_eq!(b.update(1600, false, NO_SWIPE, false), Next::Keep);
        // The user can stay in Mission Control as long as they like.
        assert_eq!(b.update(60_000, false, NO_SWIPE, false), Next::Keep);
        assert_eq!(b.update(60_060, true, NO_SWIPE, false), Next::Refocus);
        assert_eq!(b.update(90_000, true, NO_SWIPE, false), Next::Keep);
    }

    #[test]
    fn a_quick_swipe_up_and_back_returns_to_the_panel() {
        // Too short for the Dock layer to disappear; only the swipe is seen.
        let mut b = Blur::default();
        b.lost(1000, false);
        assert_eq!(b.update(1400, true, 20, false), Next::Keep);
        // If the swipe has just ended, Mission Control may still be opening.
        assert_eq!(b.update(2000, true, 600, false), Next::Keep);
        assert_eq!(b.update(2300, true, 900, false), Next::Refocus);
    }

    #[test]
    fn waits_for_the_fingers_before_taking_focus_back() {
        let mut b = Blur::default();
        b.lost(1000, false);
        b.update(1600, false, 100, false);
        assert_eq!(b.update(5000, true, 50, false), Next::Keep);
        assert_eq!(b.update(5300, true, 350, false), Next::Refocus);
    }

    #[test]
    fn choosing_another_window_in_mission_control_hides() {
        let mut b = Blur::default();
        b.lost(1000, false);
        b.update(1600, false, 700, true);
        assert_eq!(b.update(3000, true, 2100, true), Next::Hide);
        assert_eq!(b.waiting(3100), None);
    }

    #[test]
    fn losing_focus_for_any_other_reason_hides_after_a_short_wait() {
        let mut b = Blur::default();
        b.lost(5000, false);
        assert_eq!(b.update(5000 + WAIT_MS - 1, true, NO_SWIPE, false), Next::Keep);
        assert_eq!(b.update(5000 + WAIT_MS, true, NO_SWIPE, false), Next::Hide);
        // A click elsewhere ends the wait.
        b.lost(9000, false);
        assert_eq!(b.update(9100, true, NO_SWIPE, true), Next::Hide);
    }

    #[test]
    fn getting_focus_back_cancels_the_wait() {
        let mut b = Blur::default();
        b.lost(1000, false);
        b.reset();
        assert_eq!(b.update(9000, true, 1_000_000, false), Next::Keep);
    }
}
