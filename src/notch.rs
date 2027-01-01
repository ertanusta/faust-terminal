//! Notch area, panel position and hover delay. Coordinates are Cocoa: the bottom left corner is (0,0).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

impl Rect {
    /// The very top row of the screen counts as inside.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

pub fn hot_zone(screen: Rect, notch_w: f64, notch_h: f64) -> Rect {
    panel(screen, notch_w, notch_h)
}
/// `width` and `height` are relative to the screen.
pub fn panel_frame(screen: Rect, width: f64, height: f64) -> Rect {
    panel(screen, screen.w * width, screen.h * height)
}

fn panel(screen: Rect, w: f64, h: f64) -> Rect {
    Rect { x: screen.x + (screen.w - w) / 2.0, y: screen.y + screen.h - h, w, h }
}

/// How long the mouse has to rest on the notch to close the full-screen panel (ms). The tab bar is on both
/// sides of the notch, so the mouse often only passes over it; pushed against the top edge it is meant.
pub fn close_wait(screen: Rect, y: f64, hover_ms: u64) -> u64 {
    const PASSING_MS: u64 = 600;
    if y >= screen.y + screen.h - 2.0 { hover_ms } else { hover_ms.max(PASSING_MS) }
}

/// Fires once when the mouse has rested in the area long enough.
#[derive(Default)]
pub struct Dwell { since: Option<u64>, fired: bool }

impl Dwell {
    pub fn update(&mut self, inside: bool, now_ms: u64, wait_ms: u64) -> bool {
        if !inside {
            *self = Dwell::default();
            return false;
        }
        let since = *self.since.get_or_insert(now_ms);
        let fire = !self.fired && now_ms - since >= wait_ms;
        self.fired |= fire;
        fire
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 1470.0, h: 956.0 };

    #[test]
    fn hot_zone_is_top_centre() {
        let z = hot_zone(SCREEN, 200.0, 32.0);
        assert!(z.contains(735.0, 956.0));
        assert!(z.contains(640.0, 930.0));
        assert!(!z.contains(735.0, 900.0));
        assert!(!z.contains(100.0, 956.0));
    }

    #[test]
    fn panel_hangs_from_the_top_centre() {
        let p = panel_frame(SCREEN, 0.9, 0.5);
        assert_eq!(p.w, 1323.0);
        assert_eq!(p.x, 73.5);
        assert_eq!(p.y + p.h, 956.0);
    }

    #[test]
    fn pushing_against_the_edge_closes_sooner_than_passing_over_the_notch() {
        assert_eq!(close_wait(SCREEN, 956.0, 150), 150);
        assert_eq!(close_wait(SCREEN, 955.2, 150), 150);
        assert_eq!(close_wait(SCREEN, 940.0, 150), 600);
        assert_eq!(close_wait(SCREEN, 940.0, 900), 900);
        // Reaching the edge after a moment on the notch is enough.
        let mut d = Dwell::default();
        assert!(!d.update(true, 0, close_wait(SCREEN, 940.0, 150)));
        assert!(!d.update(true, 200, close_wait(SCREEN, 940.0, 150)));
        assert!(d.update(true, 260, close_wait(SCREEN, 956.0, 150)));
    }

    #[test]
    fn dwell_fires_once_until_mouse_leaves() {
        let mut d = Dwell::default();
        assert!(!d.update(true, 0, 150));
        assert!(!d.update(true, 100, 150));
        assert!(d.update(true, 160, 150));
        assert!(!d.update(true, 500, 150));
        assert!(!d.update(false, 600, 150));
        assert!(!d.update(true, 700, 150));
        assert!(d.update(true, 900, 150));
    }
}
