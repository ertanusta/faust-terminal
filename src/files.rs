//! Directory listing for the file tree on the left.
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Debug, PartialEq)]
pub struct Entry { pub name: String, pub dir: bool }

pub fn list_dir(path: &Path) -> std::io::Result<Vec<Entry>> {
    let mut out: Vec<Entry> = std::fs::read_dir(path)?
        .filter_map(Result::ok)
        .map(|e| Entry { name: e.file_name().to_string_lossy().into_owned(), dir: e.path().is_dir() })
        .filter(|e| e.name != ".git" && e.name != ".DS_Store")
        .collect();
    out.sort_by_cached_key(|e| (!e.dir, e.name.to_lowercase()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_first_then_names_without_noise() {
        let d = tempfile::tempdir().unwrap();
        for f in ["b.txt", "A.txt", ".env", ".DS_Store"] { std::fs::write(d.path().join(f), "").unwrap(); }
        for f in ["src", ".git"] { std::fs::create_dir(d.path().join(f)).unwrap(); }
        let names: Vec<_> = list_dir(d.path()).unwrap().into_iter().map(|e| (e.name, e.dir)).collect();
        let want = [("src", true), (".env", false), ("A.txt", false), ("b.txt", false)];
        assert_eq!(names, want.map(|(n, d)| (n.to_string(), d)));
    }
}
