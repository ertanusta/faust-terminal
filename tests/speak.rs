//! `faust speak-hook` as Claude Code runs it, with a stand-in for `say`.
use serde_json::{json, Value};
use std::{io::Write, os::unix::fs::PermissionsExt, path::Path, process::{Command, Stdio}, time::Duration};

fn hook(dir: &Path, session: &str, event: &str, extra: Value) -> String {
    let mut input = json!({"hook_event_name": event, "session_id": session});
    input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let mut child = Command::new(env!("CARGO_BIN_EXE_faust")).arg("speak-hook")
        .env("FAUST_SETTINGS", dir.join("config.toml")).env("FAUST_SAY", dir.join("say"))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

/// What was said since the last call. `say` is started without being waited for, so this waits for it.
fn said(dir: &Path) -> String {
    let file = dir.join("said");
    for _ in 0..100 {
        if std::fs::read_to_string(&file).is_ok_and(|t| t.ends_with('\n')) { break }
        std::thread::sleep(Duration::from_millis(50));
    }
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = std::fs::remove_file(file);
    text
}

/// Whether nothing was said.
fn silent(dir: &Path) -> bool {
    std::thread::sleep(Duration::from_millis(400));
    !dir.join("said").exists()
}

#[test]
fn only_the_session_that_was_turned_on_speaks() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    std::fs::write(d.join("say"), format!("#!/bin/sh\necho \"$* $(cat)\" >> {}/said\n", d.display())).unwrap();
    std::fs::set_permissions(d.join("say"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let prompt = |s, text| hook(d, s, "UserPromptSubmit", json!({"prompt": text}));
    let stop = |s, text| hook(d, s, "Stop", json!({"last_assistant_message": text}));

    assert_eq!(stop("a", "Nothing yet."), "");
    assert!(silent(d));
    assert_eq!(serde_json::from_str::<Value>(&prompt("a", "speak on")).unwrap()["decision"], "block");
    assert_eq!(prompt("a", "speak on the new design"), "");
    assert_eq!(stop("b", "I am another session."), "");
    assert!(silent(d));
    assert_eq!(stop("a", "Testler **geçti**, iki dosya değişti."), "");
    assert_eq!(said(d), "-v Yelda -r 200 -f - Testler geçti, iki dosya değişti.\n");
    hook(d, "a", "Notification", json!({}));
    assert!(said(d).contains("Onayını bekliyorum."));
    stop("a", "All tests pass and two files changed.");
    assert_eq!(said(d), "-r 200 -f - All tests pass and two files changed.\n");
    prompt("b", "speak again");
    assert!(said(d).contains("All tests pass"));
    assert_eq!(std::fs::metadata(d.join("speak/last.txt")).unwrap().permissions().mode() & 0o777, 0o600);

    prompt("a", "speak off");
    stop("a", "Quiet again.");
    assert!(silent(d));
    prompt("a", "speak on");
    hook(d, "a", "SessionEnd", json!({}));
    stop("a", "The session ended.");
    assert!(silent(d));
    assert_eq!(hook(d, "../x", "UserPromptSubmit", json!({"prompt": "speak on"})), "");
}
