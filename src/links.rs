//! Links clicked in the terminal open in the default browser.
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

/// Any program can print a link, so only web addresses are opened: not files, apps or other schemes.
pub fn is_web(url: &str) -> bool {
    let rest = ["http://", "https://"].iter().find_map(|s| {
        url.get(..s.len()).filter(|head| head.eq_ignore_ascii_case(s)).map(|_| &url[s.len()..])
    });
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/')) && !url.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// False if the address was refused or could not be opened.
pub fn open(url: &str) -> bool {
    is_web(url) && NSURL::URLWithString(&NSString::from_str(url)).is_some_and(|u| NSWorkspace::sharedWorkspace().openURL(&u))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_opened() {
        for good in ["https://example.com", "HTTP://localhost:3000/a?b=c#d", "https://example.com/caf\u{e9}"] {
            assert!(is_web(good), "{good}");
        }
        for bad in ["", "https://", "https:///x", "file:///etc/passwd", "javascript:alert(1)", "ssh://host", "/bin/ls", "https://a b", "https://a\nb", "\u{e9}\u{e9}\u{e9}\u{e9}"] {
            assert!(!is_web(bad), "{bad}");
        }
    }
}
