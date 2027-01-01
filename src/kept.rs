//! Claude Code sessions kept for later when their terminal was closed.
//! Claude has the conversation itself; here is only what is needed to find and open it again.
use serde::{Deserialize, Serialize};
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::{Path, PathBuf}};

const MAX_NOTE: usize = 80;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Kept {
    pub id: String,
    /// What the user wrote to remember it by; may be empty.
    pub note: String,
    /// Topic of the session and name of its tab, for when there is no note.
    pub name: String,
    pub tab: String,
    /// Where Claude Code was started; it finds its sessions by this folder.
    pub cwd: String,
    /// The Claude folder the session is in, such as `~/.claude`.
    pub claude_dir: PathBuf,
    /// Unix ms.
    pub at: u64,
}

impl Kept {
    pub fn title(&self) -> &str {
        [&self.note, &self.name, &self.tab].into_iter().find(|t| !t.is_empty()).map_or("", |t| t)
    }

    /// The title, or the folder if it has none.
    pub fn label(&self) -> String {
        match self.title() {
            "" => Path::new(&self.cwd).file_name().unwrap_or_default().to_string_lossy().into_owned(),
            title => title.into(),
        }
    }
}

/// The id becomes part of a command, so nothing with a meaning to the shell or to `claude` is accepted.
pub fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Newest first. A missing file is an empty list.
pub fn load(file: &Path) -> std::io::Result<Vec<Kept>> {
    match std::fs::read(file) {
        Ok(text) => Ok(serde_json::from_slice(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// A session that is kept again replaces its old entry.
pub fn add(file: &Path, mut kept: Kept) -> std::io::Result<Vec<Kept>> {
    kept.note = kept.note.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NOTE).collect();
    // Not written over if it cannot be read: the list would be lost.
    let mut list = load(file)?;
    list.retain(|k| k.id != kept.id);
    list.insert(0, kept);
    save(file, &list)?;
    Ok(list)
}

pub fn remove(file: &Path, id: &str) -> std::io::Result<Vec<Kept>> {
    let mut list = load(file)?;
    list.retain(|k| k.id != id);
    save(file, &list)?;
    Ok(list)
}

fn save(file: &Path, list: &[Kept]) -> std::io::Result<()> {
    let part = file.with_extension("json.part");
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part)?
        .write_all(&serde_json::to_vec_pretty(list)?)?;
    std::fs::rename(part, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ids_are_accepted() {
        assert!(valid_id("c8461928-9a70-4d76-a684-c01a31e619c9"));
        for id in ["", "-p", "a;b", "a b", "$(id)", "a\nb", "../a"] { assert!(!valid_id(id), "{id:?}") }
    }

    #[test]
    fn keeps_the_newest_first_and_each_session_once() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("kept.json");
        let k = |id: &str, note: &str| Kept { id: id.into(), note: note.into(), name: "topic".into(), ..Default::default() };
        let titles = |l: Vec<Kept>| l.iter().map(|k| k.title().to_string()).collect::<Vec<_>>();
        assert_eq!(load(&f).unwrap(), []);
        add(&f, k("a", "  login \n fix ")).unwrap();
        add(&f, k("b", "")).unwrap();
        assert_eq!(titles(load(&f).unwrap()), ["topic", "login fix"]);
        assert_eq!(titles(add(&f, k("a", "again")).unwrap()), ["again", "topic"]);
        assert_eq!(titles(remove(&f, "a").unwrap()), ["topic"]);
    }

    #[test]
    fn a_list_that_cannot_be_read_is_not_written_over() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("kept.json");
        std::fs::write(&f, "[{half").unwrap();
        assert!(add(&f, Kept::default()).is_err() && remove(&f, "a").is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "[{half");
    }
}
