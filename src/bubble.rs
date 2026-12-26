//! The character hanging from the notch and the one-line bubble next to it.
//!
//! Not a web view: one small window and a few layers. The window is closed completely when done.
use crate::{alerts::Alert, sprite};
use objc2::{rc::Retained, AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSFontWeightRegular, NSFontWeightSemibold, NSForegroundColorAttributeName,
    NSAttributedStringNSStringDrawing, NSWindow, NSWindowCollectionBehavior, NSWorkspace,
};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColor, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGMutablePath,
};
use objc2_foundation::{ns_string, NSAttributedString, NSDictionary, NSMutableAttributedString, NSNumber, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{kCAFilterNearest, CABasicAnimation, CALayer, CAMediaTiming, CAShapeLayer, CATextLayer};
use std::time::{Duration, Instant};
use tao::{event_loop::EventLoopWindowTarget, platform::macos::WindowExtMacOS, window::{Window, WindowBuilder, WindowId}};

const PIXEL: f64 = 2.5;
const HEIGHT: f64 = 50.0;
const PILL_H: f64 = 26.0;
const PAD: f64 = 11.0;
const TIP: f64 = 5.0;
const SLIDE: Duration = Duration::from_millis(260);
const FLIP: Duration = Duration::from_millis(420);
/// The character stops moving after this long, so an alert that waits for hours does not wake the CPU.
const LIVELY: Duration = Duration::from_secs(10);

pub struct Bubble {
    window: Window,
    root: Retained<CALayer>,
    face: Retained<CALayer>,
    frames: [Option<CFRetained<CGImage>>; 2],
    alert: Alert,
    shown: Instant,
    flips: u32,
    leaving: Option<Instant>,
    still: bool,
    down: f64,
}

/// Middle of the notch's bottom edge (Cocoa coordinates).
pub type Anchor = (f64, f64);

impl Bubble {
    /// `slide`: drops out of the notch; not needed when only the text of an open bubble changes.
    pub fn new<T>(target: &EventLoopWindowTarget<T>, mtm: MainThreadMarker, at: Anchor, alert: Alert, slide: bool) -> anyhow::Result<Bubble> {
        let window = WindowBuilder::new()
            .with_title("Faust alert")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_focused(false)
            .with_visible(false)
            .build(target)?;
        let ns: &NSWindow = unsafe { &*window.ns_window().cast::<NSWindow>() };
        let _ = mtm;
        ns.setLevel(crate::LEVEL);
        ns.setHasShadow(false);
        // Hiding Faust hides the whole app; the bubble must not be affected.
        ns.setCanHide(false);
        ns.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle,
        );

        let text = label(&alert);
        let text_size = text.size();
        let (face_w, face_h) = (sprite::WIDTH as f64 * PIXEL, sprite::HEIGHT as f64 * PIXEL);
        let pill_w = text_size.width.ceil() + 2.0 * PAD;
        let width = face_w + TIP + pill_w;
        // Center the body under the notch (the frame has room on the right for the arm and the coffee).
        let x = at.0 - 9.0 * PIXEL;
        ns.setFrame_display(NSRect::new(NSPoint::new(x, at.1 - HEIGHT), NSSize::new(width, HEIGHT)), true);

        let view = ns.contentView().ok_or_else(|| anyhow::anyhow!("no view"))?;
        view.setWantsLayer(true);
        let base = view.layer().ok_or_else(|| anyhow::anyhow!("no layer"))?;
        let flipped = base.contentsAreFlipped();
        // y is measured from the top.
        let rect = |x: f64, y: f64, w: f64, h: f64| CGRect::new(CGPoint::new(x, if flipped { y } else { HEIGHT - y - h }), CGSize::new(w, h));
        let scale = ns.backingScaleFactor();

        let root = CALayer::new();
        root.setFrame(rect(0.0, 0.0, width, HEIGHT));
        let face = CALayer::new();
        // The empty rows at the top of the frame stay behind the notch; the horns touch its edge.
        face.setFrame(rect(0.0, -3.0 * PIXEL + 1.0, face_w, face_h));
        face.setMagnificationFilter(unsafe { kCAFilterNearest });
        root.addSublayer(&face);

        let pill = CAShapeLayer::new();
        let pill_y = 14.0;
        pill.setFrame(rect(face_w, pill_y, TIP + pill_w, PILL_H));
        pill.setPath(Some(&outline(pill_w)));
        pill.setFillColor(Some(&CGColor::new_srgb(0.0, 0.0, 0.0, 0.85)));
        root.addSublayer(&pill);
        let words = CATextLayer::new();
        words.setContentsScale(scale);
        words.setFrame(rect(face_w + TIP + PAD, pill_y + (PILL_H - text_size.height) / 2.0, text_size.width.ceil() + 1.0, text_size.height.ceil()));
        unsafe { words.setString(Some(&text)) };
        root.addSublayer(&words);

        let pose = if alert.waiting { "waiting" } else { "done" };
        let frames = [0, 1].map(|f| image(pose, f, alert.color));
        let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let bubble = Bubble { window, root, face, frames, alert, shown: Instant::now(), flips: 0, leaving: None, still, down: if flipped { -HEIGHT } else { HEIGHT } };
        bubble.paint();
        base.addSublayer(&bubble.root);
        if slide { bubble.slide(bubble.down, 0.0) }
        ns.orderFrontRegardless();
        Ok(bubble)
    }

    pub fn id(&self) -> WindowId { self.window.id() }
    pub fn alert(&self) -> &Alert { &self.alert }
    pub fn leaving(&self) -> bool { self.leaving.is_some() }
    /// Moving or retracting; otherwise there is no need to check often.
    pub fn lively(&self) -> bool { self.leaving() || self.shown.elapsed() < LIVELY }

    pub fn leave(&mut self) {
        if self.leaving.is_some() { return }
        self.leaving = Some(Instant::now());
        self.slide(0.0, self.down);
    }

    /// Advances the frame. `false`: the bubble has retracted and can be dropped.
    pub fn tick(&mut self) -> bool {
        if let Some(since) = self.leaving { return !self.still && since.elapsed() < SLIDE }
        let age = self.shown.elapsed();
        let flips = (age.as_millis() / FLIP.as_millis()) as u32;
        if !self.still && flips != self.flips && age < LIVELY {
            self.flips = flips;
            self.paint();
        }
        true
    }

    fn paint(&self) {
        if let Some(image) = &self.frames[self.flips as usize % 2] {
            unsafe { self.face.setContents(Some(image.as_ref())) }
        }
    }

    fn slide(&self, from: f64, to: f64) {
        if self.still { return }
        let motion = CABasicAnimation::animationWithKeyPath(Some(ns_string!("transform.translation.y")));
        unsafe {
            motion.setFromValue(Some(&NSNumber::new_f64(from)));
            motion.setToValue(Some(&NSNumber::new_f64(to)));
        }
        motion.setDuration(SLIDE.as_secs_f64());
        // Stay at the final position while retracting; the window closes right after.
        motion.setFillMode(unsafe { objc2_quartz_core::kCAFillModeForwards });
        motion.setRemovedOnCompletion(to == 0.0);
        self.root.addAnimation_forKey(&motion, None);
    }
}

fn image(pose: &str, frame: usize, color: u8) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(&sprite::pixels(pose, frame, color)?);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::new_device_rgb()?;
    let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
    unsafe {
        CGImage::new(sprite::WIDTH, sprite::HEIGHT, 8, 32, sprite::WIDTH * 4, Some(&space), info, Some(&provider),
            std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault)
    }
}

/// The rounded bubble and its tip pointing at the character; vertically symmetric.
fn outline(w: f64) -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    let p = Some(&*path);
    let mid = PILL_H / 2.0;
    unsafe {
        CGMutablePath::add_rounded_rect(p, std::ptr::null(), CGRect::new(CGPoint::new(TIP, 0.0), CGSize::new(w, PILL_H)), 11.0, 11.0);
        CGMutablePath::move_to_point(p, std::ptr::null(), 0.0, mid);
        CGMutablePath::add_line_to_point(p, std::ptr::null(), TIP, mid - TIP);
        CGMutablePath::add_line_to_point(p, std::ptr::null(), TIP, mid + TIP);
    }
    CGMutablePath::close_subpath(p);
    path
}

fn label(alert: &Alert) -> Retained<NSAttributedString> {
    let part = |text: &str, size: f64, weight: f64, rgb: (f64, f64, f64)| {
        let font = NSFont::systemFontOfSize_weight(size, weight);
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(rgb.0, rgb.1, rgb.2, 1.0);
        let keys: [&NSString; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let attributes = NSDictionary::from_slices(&keys, &[font.as_ref() as &objc2::runtime::AnyObject, color.as_ref()]);
        unsafe { NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(text), Some(&attributes)) }
    };
    let out = NSMutableAttributedString::new();
    let (semibold, regular) = unsafe { (NSFontWeightSemibold, NSFontWeightRegular) };
    out.appendAttributedString(&part(&format!("{} ", alert.who), 12.5, semibold, (0.93, 0.94, 0.96)));
    if !alert.dir.is_empty() { out.appendAttributedString(&part(&format!("{}  ", alert.dir), 10.5, regular, (0.55, 0.56, 0.62))) }
    let tint = if alert.waiting { (1.0, 0.48, 0.52) } else { (0.71, 0.72, 0.77) };
    out.appendAttributedString(&part(alert.what, 12.5, regular, tint));
    Retained::into_super(out)
}
