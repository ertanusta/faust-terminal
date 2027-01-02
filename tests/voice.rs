//! Keys sent for voice. A small shell loop stands in for Claude Code and shows every byte it gets.
mod common;
use common::*;
use faust::server::{Hub, Shell};
use serde_json::json;
use std::{path::Path, sync::Arc, time::Duration};

async fn session(dir: &Path, status: &str) -> (Client, Arc<Hub>, u64) {
    let sessions = dir.join(".claude/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let shell = Shell { program: "/bin/sh".into(), args: vec![], env: vec![] };
    let (addr, hub) = start_hub(shell, dir).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let pane = c.new_tab().await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    c.input(pane, &format!(
        "echo '{{\"pid\":'$$',\"sessionId\":\"s1\",\"status\":\"{status}\",\"startedAt\":{now}}}' > {}/1.json; stty raw -echo; echo rea''dy; while :; do k=$(dd bs=1 count=1 2>/dev/null | od -An -tx1 | tr -d ' \\n'); printf '<%s>' $k; done\r",
        sessions.display(),
    )).await;
    c.see("ready").await;
    c.send(json!({"t":"focus","id":pane})).await;
    c.send(json!({"t":"ls","path":dir})).await;
    c.until("ls").await;
    (c, hub, pane)
}

fn hex(text: &str) -> String { text.bytes().map(|b| format!("<{b:02x}>")).collect() }

#[tokio::test(flavor = "multi_thread")]
async fn a_request_is_pasted_and_sent_without_its_control_characters() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, hub, _) = session(dir.path(), "idle").await;
    assert!(hub.say("aç\x1b\rx"));
    assert_eq!(std::fs::read_to_string(dir.path().join("speak/s1.asked")).unwrap(), "aç  x");
    c.see(&hex("\x1b[200~aç  x\x1b[201~\r")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_being_typed_is_not_sent() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, hub, pane) = session(dir.path(), "idle").await;
    c.input(pane, "ab").await;
    c.see(&hex("ab")).await;
    assert_eq!(hub.dictate(), None);
    assert!(hub.say("c"));
    assert!(!dir.path().join("speak/s1.asked").exists());
    c.see(&hex("\x1b[200~ c\x1b[201~")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    c.input(pane, "z").await;
    c.see("<7a>").await;
    assert!(!c.screen.contains("<0d>"), "{}", c.screen);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_pressed_while_claude_asks_something() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, hub, pane) = session(dir.path(), "waiting").await;
    assert!(!hub.say("evet") && hub.dictate().is_none() && !hub.interrupt() && !hub.can_listen());
    c.input(pane, "z").await;
    c.see("<7a>").await;
    assert!(c.screen.ends_with("ready\n<7a>") || c.screen.ends_with("ready\r\n<7a>"), "{:?}", c.screen);
}

#[tokio::test(flavor = "multi_thread")]
async fn dictation_is_started_ended_and_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, hub, pane) = session(dir.path(), "busy").await;
    let id = hub.dictate().unwrap();
    c.see("<20>").await;
    assert!(!hub.recording(id));
    hub.undo_dictate(id);
    c.see("<20><7f>").await;

    hub.dictate().unwrap();
    hub.finish_dictation(id, true);
    assert_eq!(std::fs::read_to_string(dir.path().join("speak/s1.asked")).unwrap(), "");
    c.see("<7f><20><20><0d>").await;

    // Once the user presses a key, ending the dictation is theirs.
    hub.dictate().unwrap();
    c.input(pane, " ").await;
    c.see("<0d><20><20>").await;
    hub.finish_dictation(id, false);
    assert!(!dir.path().join("speak/s1.asked").exists());
    assert!(hub.interrupt());
    c.see("<0d><20><20><1b>").await;
}

/// Changes what the session's file says it is doing.
fn becomes(dir: &Path, from: &str, to: &str) {
    let file = dir.join(".claude/sessions/1.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(from));
    std::fs::write(file, text.replace(from, to)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_comes_up_during_dictation_is_not_answered() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, hub, pane) = session(dir.path(), "busy").await;
    for end in [|h: &Arc<Hub>, id| h.finish_dictation(id, true), |h: &Arc<Hub>, id| h.cancel_dictation(id), |h: &Arc<Hub>, id| h.undo_dictate(id)] {
        c.screen.clear();
        let id = hub.dictate().unwrap();
        c.see("<20>").await;
        becomes(dir.path(), "busy", "waiting");
        end(&hub, id);
        becomes(dir.path(), "waiting", "busy");
        c.input(pane, "\r").await;
        c.see("<0d>").await;
        assert_eq!(c.screen, "<20><0d>");
    }
}

/// Ctrl+Z: Claude Code is still there, but the shell gets the keys.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_typed_while_claude_is_suspended() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join(".claude/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let (addr, hub) = start_hub(Shell { program: "/bin/zsh".into(), args: vec!["-f".into(), "-i".into()], env: vec![] }, dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let pane = c.new_tab().await;
    c.send(json!({"t":"focus","id":pane})).await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    c.input(pane, &format!(
        "sh -c 'echo \"{{\\\"pid\\\":$$,\\\"sessionId\\\":\\\"s1\\\",\\\"status\\\":\\\"idle\\\",\\\"startedAt\\\":{now}}}\" > {}/1.json; echo rea\"\"dy; exec sleep 60'\r", sessions.display(),
    )).await;
    c.see("ready\r\n").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(hub.can_listen());
    c.input(pane, "\x1a").await;
    c.see("suspended").await;
    assert!(!hub.can_listen() && !hub.say("touch ran") && hub.dictate().is_none() && !hub.interrupt());
    c.input(pane, "fg\r").await;
    c.see("continued").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(hub.can_listen());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_shell_is_never_typed_into() {
    let dir = tempfile::tempdir().unwrap();
    let (_c, hub, _) = session(dir.path(), "idle").await;
    std::fs::remove_file(dir.path().join(".claude/sessions/1.json")).unwrap();
    assert!(!hub.say("rm -rf") && hub.dictate().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn escape_stops_the_reading_and_still_reaches_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, _hub, pane) = session(dir.path(), "idle").await;
    // Looks like the running `say` to Faust.
    let mut say = std::process::Command::new("/bin/sh").args(["-c", "read x; : /usr/bin/say"]).stdin(std::process::Stdio::piped()).spawn().unwrap();
    std::fs::create_dir_all(dir.path().join("speak")).unwrap();
    std::fs::write(dir.path().join("speak/pid"), say.id().to_string()).unwrap();
    c.input(pane, "a").await;
    c.see("<61>").await;
    assert!(say.try_wait().unwrap().is_none());
    c.input(pane, "\x1b").await;
    c.see("<61><1b>").await;
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(say.wait().unwrap().signal(), Some(15));
}
