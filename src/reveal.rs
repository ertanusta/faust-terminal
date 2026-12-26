//! The panel growing out of the notch and going back in.
//!
//! This is deliberately not done in CSS: WebKit keeps the full-screen buffers it allocates for the
//! animation and memory grows by ~60 MB (scripts/measure.sh). Here the window's layer is clipped instead.
use objc2::rc::Retained;
use objc2_app_kit::{NSWindow, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGPath;
use objc2_foundation::ns_string;
use objc2_quartz_core::{CABasicAnimation, CAMediaTiming, CAMediaTimingFunction, CAShapeLayer};
use std::time::{Duration, Instant};

pub const OPEN: Duration = Duration::from_millis(480);
pub const CLOSE: Duration = Duration::from_millis(320);
const NOTCH_W: f64 = 220.0;
const RADIUS: f64 = 20.0;

#[derive(Default)]
pub struct Reveal {
    mask: Option<Retained<CAShapeLayer>>,
    /// The mask is removed when the opening ends.
    done_at: Option<Instant>,
}

/// A centered area against the top edge. It extends slightly above so the top corners are not rounded.
/// `flipped`: the y axis points down.
pub fn region(size: (f64, f64), w: f64, h: f64, flipped: bool) -> CGRect {
    let y = if flipped { -RADIUS } else { size.1 - h };
    CGRect::new(CGPoint::new((size.0 - w) / 2.0, y), CGSize::new(w, h + RADIUS))
}

impl Reveal {
    pub fn open(&mut self, window: &NSWindow, bar: f64) { self.run(window, bar, true) }
    pub fn close(&mut self, window: &NSWindow, bar: f64) { self.run(window, bar, false) }

    fn run(&mut self, window: &NSWindow, bar: f64, open: bool) {
        self.done_at = None;
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() { return self.clear(window) }
        let Some(view) = window.contentView() else { return };
        view.setWantsLayer(true);
        let Some(layer) = view.layer() else { return };
        let bounds = layer.bounds();
        let size = (bounds.size.width, bounds.size.height);
        let path = |w, h| unsafe { CGPath::with_rounded_rect(region(size, w, h, layer.contentsAreFlipped()), RADIUS, RADIUS, std::ptr::null()) };
        // When fully open the bottom corners are off screen too; a small window gets its corners from CSS.
        let (small, whole) = (path(NOTCH_W, bar), path(size.0 + 2.0 * RADIUS, size.1 + RADIUS));

        // If reversed halfway, it continues from where it is.
        let current = self.current();
        let (from, to) = if open { (&small, &whole) } else { (&whole, &small) };
        let mask = CAShapeLayer::new();
        mask.setFrame(bounds);
        mask.setPath(Some(to));
        let motion = CABasicAnimation::animationWithKeyPath(Some(ns_string!("path")));
        unsafe { motion.setFromValue(Some(current.as_deref().unwrap_or(from).as_ref())) };
        motion.setDuration(if open { OPEN } else { CLOSE }.as_secs_f64());
        let (a, b, c, d) = if open { (0.22, 1.0, 0.36, 1.0) } else { (0.4, 0.0, 0.2, 1.0) };
        motion.setTimingFunction(Some(&CAMediaTimingFunction::functionWithControlPoints(a, b, c, d)));
        unsafe { layer.setMask(Some(&mask)) };
        mask.addAnimation_forKey(&motion, None);
        self.mask = Some(mask);
        self.done_at = open.then(|| Instant::now() + OPEN);
    }

    /// The mask's current state during the animation.
    fn current(&self) -> Option<Retained<CGPath>> {
        let shown = unsafe { self.mask.as_ref()?.presentationLayer() }?;
        shown.downcast::<CAShapeLayer>().ok()?.path()
    }

    pub fn running(&self) -> bool { self.done_at.is_some() }

    pub fn tick(&mut self, window: &NSWindow) {
        if self.done_at.is_some_and(|t| Instant::now() >= t) { self.clear(window) }
    }

    fn clear(&mut self, window: &NSWindow) {
        *self = Reveal::default();
        if let Some(layer) = window.contentView().and_then(|v| v.layer()) { unsafe { layer.setMask(None) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_hangs_from_the_top_centre_in_both_axes() {
        let r = region((1000.0, 600.0), 200.0, 40.0, false);
        assert_eq!((r.origin.x, r.origin.y), (400.0, 560.0));
        let r = region((1000.0, 600.0), 200.0, 40.0, true);
        assert_eq!((r.origin.x, r.origin.y + r.size.height), (400.0, 40.0));
    }
}
