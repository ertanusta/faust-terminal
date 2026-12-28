//! Reading and saving a file opened from the tree, and Markdown as HTML for the page.
use pulldown_cmark::{html::push_html, CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    path::Path,
};

/// Only the beginning of a larger file is shown.
pub const MAX: usize = 2 * 1024 * 1024;

#[derive(Serialize, Debug, PartialEq)]
pub struct Opened {
    pub text: String,
    /// Tells whether the file has changed since it was read.
    pub stamp: String,
    /// Lines end in \r\n. A text box only knows \n, so this is put back when saving.
    pub crlf: bool,
    /// Why the file cannot be edited, if it cannot.
    pub locked: Option<&'static str>,
}

#[derive(Debug, PartialEq)]
pub enum Saved { Done(String), Changed }

fn stamp(bytes: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// At most one byte more than `MAX`, which is enough to tell that the file is larger.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    // Reading a pipe or a device could wait forever.
    if !fs::metadata(path)?.is_file() { return Err(io::Error::other("This is not a regular file.")) }
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn open(path: &Path) -> io::Result<Opened> {
    let mut bytes = read(path)?;
    let stamp = stamp(&bytes);
    let cut = bytes.len() > MAX;
    if cut {
        bytes.truncate(MAX);
        // Do not leave half a character at the end.
        if let Err(e) = std::str::from_utf8(&bytes) && e.error_len().is_none() { bytes.truncate(e.valid_up_to()) }
    }
    let text = String::from_utf8(bytes).ok().filter(|t| !t.contains('\0'))
        .ok_or_else(|| io::Error::other("This is not a UTF-8 text file."))?;
    let pairs = text.matches("\r\n").count();
    let crlf = pairs > 0;
    let mixed = text.matches('\r').count() != pairs || (crlf && text.matches('\n').count() != pairs);
    let locked = if cut { Some("Large file: only the first 2 MB, read only") }
        else if mixed { Some("Mixed line endings: read only") }
        else { None };
    Ok(Opened { text: if crlf { text.replace("\r\n", "\n") } else { text }, stamp, crlf, locked })
}

/// Saves unless the file is no longer the one `known` was given for. Without `known` it always saves.
pub fn save(path: &Path, text: &str, crlf: bool, known: Option<&str>) -> io::Result<Saved> {
    let text = if crlf { text.replace('\n', "\r\n") } else { text.to_string() };
    match read(path) {
        Ok(bytes) if known.is_none_or(|k| k == stamp(&bytes)) => replace(path, text.as_bytes())?,
        Ok(_) => return Ok(Saved::Changed),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if known.is_some() { return Ok(Saved::Changed) }
            OpenOptions::new().write(true).create_new(true).open(path)?.write_all(text.as_bytes())?;
        }
        Err(e) => return Err(e),
    }
    // Read by the next save, which sees at most this much.
    Ok(Saved::Done(stamp(&text.as_bytes()[..text.len().min(MAX + 1)])))
}

/// Written next to the file and renamed into place, so a full disk cannot leave half a file.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // A link stays a link; the file it points to is replaced.
    let path = &path.canonicalize()?;
    // Renaming would also replace a file that may not be written to.
    let permissions = OpenOptions::new().write(true).open(path)?.metadata()?.permissions();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = path.with_file_name(format!(".{name}.{}.faust-part", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&part)?;
    let done = file.set_permissions(permissions)
        .and_then(|_| file.write_all(bytes))
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&part, path));
    if done.is_err() { let _ = fs::remove_file(&part); }
    done
}

/// The page can type into the terminals, so nothing from the file may act in it: HTML is shown as text,
/// images as their description, and a link carries its address in `title`, only if it is a web address.
pub fn markdown(text: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let raw = |s: &'static str| Event::InlineHtml(CowStr::Borrowed(s));
    let events = Parser::new_ext(text, options).map(|event| match event {
        Event::Html(s) | Event::InlineHtml(s) => Event::Text(s),
        Event::Start(Tag::HtmlBlock) => Event::Start(Tag::Paragraph),
        Event::End(TagEnd::HtmlBlock) => Event::End(TagEnd::Paragraph),
        Event::Start(Tag::MetadataBlock(_)) => Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)),
        Event::End(TagEnd::MetadataBlock(_)) => Event::End(TagEnd::CodeBlock),
        Event::Start(Tag::Image { .. }) => raw("<span class=\"image\">"),
        Event::End(TagEnd::Image) => raw("</span>"),
        Event::Start(Tag::Link { dest_url, .. }) if crate::links::is_web(&dest_url) =>
            Event::InlineHtml(format!("<a title=\"{}\">", escape(&dest_url)).into()),
        Event::Start(Tag::Link { .. }) => raw("<a>"),
        Event::End(TagEnd::Link) => raw("</a>"),
        other => other,
    });
    let mut out = String::with_capacity(text.len() * 3 / 2);
    push_html(&mut out, events);
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn file(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a.txt");
        fs::write(&path, bytes).unwrap();
        (d, path)
    }

    #[test]
    fn a_file_is_saved_and_can_be_saved_again() {
        let (d, path) = file("caf\u{e9}\n".as_bytes());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();
        let opened = open(&path).unwrap();
        assert_eq!((opened.text.as_str(), opened.locked), ("caf\u{e9}\n", None));
        let Saved::Done(next) = save(&path, "one\n", false, Some(&opened.stamp)).unwrap() else { panic!() };
        assert!(matches!(save(&path, "two\n", false, Some(&next)).unwrap(), Saved::Done(_)));
        assert_eq!(fs::read(&path).unwrap(), b"two\n");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o750);
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1, "nothing is left next to it");
    }

    #[test]
    fn a_change_by_another_program_is_not_overwritten_unasked() {
        let (_d, path) = file(b"old");
        let known = open(&path).unwrap().stamp;
        fs::write(&path, "theirs").unwrap();
        assert_eq!(save(&path, "mine", false, Some(&known)).unwrap(), Saved::Changed);
        assert_eq!(fs::read(&path).unwrap(), b"theirs");
        save(&path, "mine", false, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        fs::remove_file(&path).unwrap();
        assert_eq!(save(&path, "mine", false, Some(&known)).unwrap(), Saved::Changed);
        save(&path, "again", false, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"again");
    }

    #[test]
    fn windows_line_endings_are_kept() {
        let (_d, path) = file(b"a\r\nb\r\n");
        let opened = open(&path).unwrap();
        assert_eq!((opened.text.as_str(), opened.crlf), ("a\nb\n", true));
        save(&path, "a\nc\n", true, Some(&opened.stamp)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\r\nc\r\n");
        fs::write(&path, b"a\r\nb\n").unwrap();
        assert!(open(&path).unwrap().locked.is_some());
    }

    #[test]
    fn only_the_beginning_of_a_large_file_is_opened() {
        // The limit falls in the middle of a two-byte character.
        let (_d, path) = file(format!("a{}", "\u{e9}".repeat(MAX / 2 + 5)).as_bytes());
        let opened = open(&path).unwrap();
        assert_eq!(opened.text.len(), MAX - 1);
        assert!(opened.locked.is_some());
    }

    #[test]
    fn binary_files_and_folders_are_refused() {
        let (d, path) = file(b"\x89PNG\r\n\0");
        assert!(open(&path).is_err());
        fs::write(&path, b"a\0b").unwrap();
        assert!(open(&path).is_err());
        assert!(open(d.path()).is_err());
    }

    #[test]
    fn a_link_stays_a_link_and_a_read_only_file_is_not_replaced() {
        let (d, path) = file(b"old");
        let link = d.path().join("link");
        symlink(&path, &link).unwrap();
        save(&link, "new", false, None).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"new");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(save(&path, "no", false, None).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn markdown_is_formatted() {
        let html = markdown("# Hi\n\n- [x] done\n\n|a|\n|-|\n|b|\n\n[site](https://example.com/?a=1&b=\"2\")");
        for part in ["<h1>Hi</h1>", "checkbox", "<td>b</td>", "<a title=\"https://example.com/?a=1&amp;b=&quot;2&quot;\">site</a>"] {
            assert!(html.contains(part), "{part} in {html}");
        }
        assert!(markdown("---\nname: x\n---\ntext").contains("name: x"));
    }

    #[test]
    fn nothing_in_markdown_can_act_in_the_page() {
        let html = markdown("<script>a()</script>\n\nb <img src=x onerror=a()> ![pic](https://example.com/p.png)\n\n[c](javascript:a()) <javascript:a()>\n\n```\"><img src=y>\nz\n```");
        for bad in ["<script", "<img", "href", "src=\"", "\"javascript"] {
            assert!(!html.contains(bad), "{bad} in {html}");
        }
        assert!(html.contains("&lt;script&gt;") && html.contains("pic"));
    }
}
