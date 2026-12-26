//! Access token and browser origin checks.
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub fn load_or_create_token(path: &Path) -> std::io::Result<String> {
    if let Ok(t) = std::fs::read_to_string(path) {
        if t.trim().len() == 64 {
            return Ok(t.trim().to_string());
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let _ = std::fs::remove_file(path);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    file.write_all(token.as_bytes())?;
    Ok(token)
}
pub fn token_matches(expected: &str, given: &str) -> bool {
    let diff = expected.bytes().zip(given.bytes()).fold(0, |d, (a, b)| d | (a ^ b));
    !expected.is_empty() && expected.len() == given.len() && diff == 0
}
/// The host must be this computer by name, so a foreign domain pointed at 127.0.0.1 does not get in.
pub fn origin_allowed(origin: Option<&str>, host: Option<&str>) -> bool {
    let Some(host) = host.filter(|h| matches!(h.split(':').next(), Some("127.0.0.1" | "localhost"))) else { return false };
    origin.is_none_or(|o| o.strip_prefix("http://") == Some(host))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn token_is_random_stable_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create_token(&dir.path().join("x/token")).unwrap();
        let b = load_or_create_token(&dir.path().join("x/token")).unwrap();
        let other = load_or_create_token(&dir.path().join("y/token")).unwrap();
        assert_eq!(a.len(), 64);
        assert_eq!(a, b);
        assert_ne!(a, other);
        let mode = std::fs::metadata(dir.path().join("x/token")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn token_must_match_exactly() {
        assert!(token_matches("abc", "abc"));
        assert!(!token_matches("abc", "abd"));
        assert!(!token_matches("abc", "ab"));
        assert!(!token_matches("", ""));
    }

    #[test]
    fn foreign_web_pages_are_rejected() {
        assert!(origin_allowed(Some("http://127.0.0.1:7071"), Some("127.0.0.1:7071")));
        assert!(origin_allowed(None, Some("127.0.0.1:7071")));
        assert!(!origin_allowed(Some("https://evil.example"), Some("127.0.0.1:7071")));
        assert!(!origin_allowed(Some("http://evil.example:7071"), Some("evil.example:7071")));
        assert!(!origin_allowed(None, Some("127.0.0.1.evil.example:7071")));
        assert!(!origin_allowed(None, None));
    }
}
