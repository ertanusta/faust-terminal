//! Mefisto's frames (`ui/mefisto.txt`). The page reads the same file.

pub const SHEET: &str = include_str!("../ui/mefisto.txt");
pub const WIDTH: usize = 22;
pub const HEIGHT: usize = 19;
/// Number of colors in the file; each project gets one.
pub const COLORS: usize = 6;

/// RGBA pixels of a frame (premultiplied alpha). The exclamation mark is skipped: it would be behind the notch.
pub fn pixels(name: &str, frame: usize, color: u8) -> Option<Vec<u8>> {
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let (body, shade) = SHEET.lines().filter_map(|l| l.strip_prefix("color ")).nth(color as usize % COLORS)?.split_once(' ')?;
    let (body, shade) = (hex(body)?, hex(shade)?);
    let mut lines = SHEET.lines();
    let mut left = frame;
    loop {
        if lines.next()?.strip_prefix("frame ") != Some(name) { continue }
        if left == 0 { break }
        left -= 1;
    }
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for ch in lines.take(HEIGHT).flat_map(str::bytes) {
        let rgb = match ch {
            b'B' => body,
            b'D' => shade,
            b'W' => 0xffffff,
            b'K' => 0x14161c,
            b'S' | b'z' => 0xc9ccd6,
            b'G' => 0x8b90a0,
            b'g' => 0x4b4f5c,
            b'C' => 0x7a4a2a,
            _ => { out.extend([0; 4]); continue }
        };
        out.extend([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]);
    }
    (out.len() == WIDTH * HEIGHT * 4).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pose_has_two_complete_frames_in_every_color() {
        assert_eq!(SHEET.lines().filter(|l| l.starts_with("color ")).count(), COLORS);
        for name in ["waiting", "working", "done", "sleep"] {
            for frame in 0..2 { for color in 0..COLORS as u8 { assert!(pixels(name, frame, color).is_some(), "{name} {frame}") } }
            assert!(pixels(name, 2, 0).is_none());
        }
        assert_ne!(pixels("waiting", 0, 0), pixels("waiting", 1, 0));
        assert_ne!(pixels("waiting", 0, 0), pixels("waiting", 0, 1));
    }
}
