//! Links clicked in the terminal open in the default browser.
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::path::Path;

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

/// Shows an HTML file in the default browser, even if HTML files open in another app such as an editor.
pub fn browse(path: &Path) -> bool {
    let html = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
    if !html || !path.is_absolute() || !path.is_file() { return false }
    let browser = NSURL::URLWithString(&NSString::from_str("https://example.com"))
        .and_then(|u| NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&u))
        .and_then(|u| u.path());
    let Some(browser) = browser else { return false };
    let mut open = std::process::Command::new("/usr/bin/open");
    open.arg("-a").arg(browser.to_string()).arg(path);
    // Waited for on its own thread; the window does not stop meanwhile.
    std::thread::spawn(move || open.status());
    true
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
