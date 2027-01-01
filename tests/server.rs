mod common;
use faust::server::Shell;
use common::*;
use serde_json::json;

fn sh() -> Shell { Shell { program: "/bin/sh".into(), args: vec![], env: vec![] } }

#[tokio::test(flavor = "multi_thread")]
async fn wrong_token_gets_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, "wrong").await;
    assert_eq!(c.next().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_runs_commands_and_replays_to_a_second_viewer() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut a = Client::connect(addr, TOKEN).await;
    let id = a.new_tab().await;
    a.input(id, "echo hello-$((40+2))\n").await;
    a.see("hello-42").await;

    let mut b = Client::connect(addr, TOKEN).await;
    b.see("hello-42").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn exiting_the_shell_removes_its_pane() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.input(id, "exit\n").await;
    loop {
        if c.until("state").await["tabs"].as_array().unwrap().is_empty() { break; }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_folders_for_the_tree() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("note.txt"), "").unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    c.send(json!({"t":"ls","path":dir.path()})).await;
    assert_eq!(c.until("ls").await["entries"], json!([{"name":"note.txt","dir":false}]));
}

#[tokio::test(flavor = "multi_thread")]
async fn replay_keeps_the_width_each_piece_of_output_was_written_at() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut a = Client::connect(addr, TOKEN).await;
    let id = a.new_tab().await;
    a.input(id, "echo wide-$((1+1))\n").await;
    a.see("wide-2").await;
    a.send(json!({"t":"resize","id":id,"cols":40,"rows":17})).await;
    a.input(id, "echo narrow-$((2+2))\n").await;
    a.see("narrow-4").await;

    let mut b = Client::connect(addr, TOKEN).await;
    let replay = b.until("replay").await;
    let widths: Vec<_> = replay["parts"].as_array().expect("parts").iter().map(|p| p["cols"].as_u64().unwrap()).collect();
    assert_eq!(widths, [120, 40]);
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_sessions_appear_in_their_pane_and_can_be_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join(".claude/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    assert_eq!(c.until("claude").await["on"], false);
    let pane = c.new_tab().await;

    // The pane's own shell stands in for a Claude session running in it.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    c.input(pane, &format!(
        "echo '{{\"pid\":'$$',\"sessionId\":\"s1\",\"name\":\"Fix login\",\"status\":\"busy\",\"startedAt\":{now}}}' > {}/1.json; echo written-$((1+1))\n",
        sessions.display(),
    )).await;
    c.see("written-2").await;
    c.send(json!({"t":"claude","on":true})).await;
    let s = loop {
        let m = c.until("claude").await;
        if let Some(s) = m["sessions"].get(0) { break s.clone(); }
    };
    assert_eq!((&s["name"], &s["status"], &s["pane"]), (&json!("Fix login"), &json!("working"), &json!(pane)));
    let saved = || std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(saved().contains("claude_sessions = true"));

    c.send(json!({"t":"claude","on":false})).await;
    let off = c.until("claude").await;
    assert_eq!((&off["on"], &off["sessions"]), (&json!(false), &json!([])));
    c.send(json!({"t":"ls","path":dir.path()})).await;
    c.until("ls").await;
    assert!(saved().contains("claude_sessions = false"));

    // Alerts do not depend on the page: with the page off, sessions are not sent to it.
    c.send(json!({"t":"alerts","on":true})).await;
    let only_alerts = c.until("claude").await;
    assert_eq!((&only_alerts["on"], &only_alerts["alerts"], &only_alerts["sessions"]), (&json!(false), &json!(true), &json!([])));
    c.send(json!({"t":"ls","path":dir.path()})).await;
    c.until("ls").await;
    assert!(saved().contains("notch_alerts = true"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_reply_is_given_even_with_the_agent_page_off() {
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join(".claude");
    std::fs::create_dir_all(claude.join("sessions")).unwrap();
    std::fs::create_dir_all(claude.join("projects/p")).unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let pane = c.new_tab().await;
    c.send(json!({"t":"last","id":pane})).await;
    assert_eq!(c.until("last").await, json!({"t":"last","id":pane,"claude":false,"text":null}));

    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    c.input(pane, &format!(
        "echo '{{\"pid\":'$$',\"sessionId\":\"s1\",\"startedAt\":{now}}}' > {}/sessions/1.json; echo written-$((1+1))\n", claude.display(),
    )).await;
    c.see("written-2").await;
    c.send(json!({"t":"last","id":pane})).await;
    assert_eq!(c.until("last").await, json!({"t":"last","id":pane,"claude":true,"text":null}));

    std::fs::write(claude.join("projects/p/s1.jsonl"), "{\"type\":\"assistant\",\"message\":{\"id\":\"m\",\"content\":[{\"type\":\"text\",\"text\":\"**Done**\"}]}}\n").unwrap();
    c.send(json!({"t":"last","id":pane})).await;
    assert_eq!(c.until("last").await["text"], "**Done**");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_theme_is_written_for_claude_code_only_where_it_is_installed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(".claude/themes/faust.json");
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let theme = |color: &str| json!({"name":"Faust","base":"dark","overrides":{"claude":color}});
    let mut pick = async |color: &str| {
        c.send(json!({"t":"theme","theme":theme(color)})).await;
        c.send(json!({"t":"ls","path":dir.path()})).await;
        c.until("ls").await;
    };
    pick("#111111").await;
    assert!(!dir.path().join(".claude").exists());

    std::fs::create_dir(dir.path().join(".claude")).unwrap();
    for color in ["#111111", "#222222"] {
        pick(color).await;
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(&file).unwrap()).unwrap(), theme(color));
    }
    // Unchanged colors are not written again; Claude Code would reload for nothing.
    let written = || std::fs::metadata(&file).unwrap().modified().unwrap();
    let before = written();
    pick("#222222").await;
    assert_eq!(written(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn usage_reaches_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let pane = c.new_tab().await;
    // The shell learns where the file is from FAUST_USAGE.
    c.input(pane, "echo '{\"session_id\":\"a\",\"rate_limits\":{\"seven_day\":{\"used_percentage\":25,\"resets_at\":99}}}' > \"$FAUST_USAGE\"; echo written-$((1+1))\n").await;
    c.see("written-2").await;
    c.send(json!({"t":"claude","on":true})).await;
    let usage = loop {
        let m = c.until("claude").await;
        if m["usage"]["at"].as_u64().unwrap() > 0 { break m["usage"].clone(); }
    };
    assert_eq!((&usage["seven_day"], &usage["five_hour"]), (&json!({"used":25,"resets_at":99}), &json!(null)));
}

#[tokio::test(flavor = "multi_thread")]
async fn heavy_output_arrives_whole_and_in_few_messages() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.input(id, "seq 1 60000 | tr '\\n' ' '; echo; echo finished-$((1+1))\n").await;
    c.see("finished-2").await;
    // The command line echoed by the shell also contains "1 60000"; the real output starts after it.
    let output = &c.screen[c.screen.find("1 2 3 ").expect("output")..];
    let numbers: Vec<u32> = output.split_whitespace().filter_map(|w| w.parse().ok()).collect();
    let wrong = numbers.iter().zip(1..).find(|(got, want)| **got != *want);
    assert_eq!((numbers.len(), wrong), (60000, None));
    // 350 KB of output arrives in 1 KB reads; sent one by one it would be more than 340 messages.
    assert!(c.frames < 150, "{} messages", c.frames);
}

/// Messages must not pile up when several sessions write at the same time.
#[tokio::test(flavor = "multi_thread")]
async fn terminals_writing_at_once_do_not_hold_each_other_up() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let mut ids = Vec::new();
    for _ in 0..4 { ids.push(c.new_tab().await) }
    let started = std::time::Instant::now();
    for id in &ids {
        c.input(*id, "i=0; while [ $i -lt 1500 ]; do printf .; i=$((i+1)); done; echo end-$((1+1))\n").await;
    }
    while c.screen.matches("end-2").count() < 4 { c.next().await.unwrap(); }
    let took = started.elapsed();
    assert!(took.as_millis() < 2500, "{took:?}, {} messages", c.frames);
}

/// Writes ten short lines, 50 ms apart; each would be a message of its own.
const DRIP: &str = "for i in 1 2 3 4 5 6 7 8 9 10; do echo drip-$i; sleep 0.05; done; echo dripped-$((1+1))\n";

#[tokio::test(flavor = "multi_thread")]
async fn output_of_a_hidden_terminal_is_gathered_but_still_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let hidden = c.new_tab().await;
    let shown = c.new_tab().await;
    c.send(json!({"t":"show","ids":[shown]})).await;
    c.input(hidden, DRIP).await;
    c.frames = 0;
    c.see("dripped-2").await;
    assert!(c.frames <= 3, "{} messages", c.frames);
    let at = |s: &str| c.screen.rfind(s).unwrap();
    assert!(at("drip-1\r") < at("drip-5\r") && at("drip-5\r") < at("dripped-2"), "{:?}", c.screen);
}

#[tokio::test(flavor = "multi_thread")]
async fn showing_a_terminal_brings_what_was_held_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.send(json!({"t":"show","ids":[]})).await;
    c.input(id, "echo held-$((1+1))\n").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let asked = std::time::Instant::now();
    c.send(json!({"t":"show","ids":[id]})).await;
    c.see("held-2").await;
    assert!(asked.elapsed().as_millis() < 200, "{:?}", asked.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_to_the_terminal_is_not_held() {
    let dir = tempfile::tempdir().unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.send(json!({"t":"show","ids":[]})).await;
    let asked = std::time::Instant::now();
    c.input(id, "printf 'where\\033[6n'\n").await;
    c.see("where\x1b[6n").await;
    assert!(asked.elapsed().as_millis() < 500, "{:?}", asked.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flood_does_not_disconnect_the_page() {
    let dir = tempfile::tempdir().unwrap();
    // More than the page is sent in the time the terminal takes to write it.
    std::fs::write(dir.path().join("big"), "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n".repeat(125_000)).unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.input(id, "cat big; echo end-$((1+1))\n").await;
    c.see("end-2").await;
    // Only the text is counted: when a terminal is full, macOS sometimes ends a line with "\r\r\n".
    assert_eq!(c.screen.matches("9abcde\r").count(), 125_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_stops_reading_does_not_stop_the_program() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("big"), "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n".repeat(250_000)).unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.input(id, "cat big; touch finished\n").await;
    let finished = dir.path().join("finished");
    for _ in 0..150 {
        if finished.exists() { return }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("the program is still waiting for the page");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_opened_saved_and_guarded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.md");
    std::fs::write(&path, "# One").unwrap();
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    c.send(json!({"t":"open","path":path})).await;
    let file = c.until("file").await["file"].clone();
    assert_eq!(file["text"], "# One");
    // Nothing is sent for an unchanged file: the next answer belongs to the next question.
    c.send(json!({"t":"open","path":path,"stamp":file["stamp"]})).await;
    c.send(json!({"t":"markdown","path":path,"text":"# Two"})).await;
    let mut answer = c.next().await.unwrap();
    while answer["t"] == "state" || answer["t"] == "claude" { answer = c.next().await.unwrap(); }
    assert_eq!(answer, json!({"t":"markdown","path":path,"html":"<h1>Two</h1>\n"}));

    c.send(json!({"t":"save","path":path,"text":"mine","crlf":false,"stamp":file["stamp"]})).await;
    assert!(c.until("saved").await["stamp"].is_string());
    c.send(json!({"t":"save","path":path,"text":"late","crlf":false,"stamp":file["stamp"]})).await;
    assert_eq!(c.until("saved").await["changed"], true);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
}

/// The pane's own shell stands in for Claude Code; its conversation is a file, as in the real folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_session_is_kept_when_its_terminal_closes_and_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let (claude, work) = (dir.path().join(".claude"), dir.path().join("work"));
    for d in [claude.join("sessions"), claude.join("projects/-work"), work.clone()] { std::fs::create_dir_all(d).unwrap() }
    let addr = start(sh(), dir.path()).await;
    let mut c = Client::connect(addr, TOKEN).await;
    assert_eq!(c.until("kept").await["sessions"], json!([]));
    let pane = c.new_tab().await;
    c.send(json!({"t":"closing","id":pane})).await;
    assert_eq!(c.until("closing").await["claude"], false);

    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    c.input(pane, &format!(
        "echo '{{\"pid\":'$$',\"sessionId\":\"s-1\",\"name\":\"Fix login\",\"cwd\":\"{}\",\"status\":\"busy\",\"startedAt\":{now}}}' > {}/sessions/1.json; echo written-$((1+1))\n",
        work.display(), claude.display(),
    )).await;
    c.see("written-2").await;
    // Without a conversation there is nothing to come back to.
    c.send(json!({"t":"closing","id":pane})).await;
    assert_eq!(c.until("closing").await["claude"], false);
    std::fs::write(claude.join("projects/-work/s-1.jsonl"), "{}\n").unwrap();
    c.send(json!({"t":"closing","id":pane})).await;
    let asked = c.until("closing").await;
    assert_eq!((&asked["claude"], &asked["name"], &asked["busy"]), (&json!(true), &json!("Fix login"), &json!(true)));

    // Quitting: all at once, by the name of the tab, or by topic if it has none.
    c.send(json!({"t":"quitting"})).await;
    assert_eq!(c.until("quitting").await["sessions"], json!(["Fix login"]));
    let tab = c.tab_of(pane).await;
    c.send(json!({"t":"rename","tab":tab,"name":"web"})).await;
    c.send(json!({"t":"keep_all"})).await;
    c.until("kept_all").await;
    assert_eq!(c.until("kept").await["sessions"][0]["title"], "web");

    c.send(json!({"t":"keep","id":pane,"note":"login work"})).await;
    let kept = c.until("kept").await["sessions"][0].clone();
    assert_eq!((&kept["id"], &kept["title"], &kept["project"]), (&json!("s-1"), &json!("login work"), &json!("work")));
    assert_eq!(c.until("state").await["tabs"], json!([]));

    // It is still there for a page that connects later.
    let mut c = Client::connect(addr, TOKEN).await;
    assert_eq!(c.until("kept").await["sessions"][0]["id"], "s-1");
    c.send(json!({"t":"resume","session":"s-1","cols":120,"rows":30})).await;
    let tab = c.until("state").await["tabs"][0].clone();
    assert_eq!(tab["name"], "login work");
    assert_eq!(c.until("kept").await["sessions"], json!([]));
    c.input(tab["panes"][0].as_u64().unwrap(), "echo \"[$FAUST_RESUME] $(basename \"$PWD\")\"\n").await;
    c.see("[s-1] work").await;

    c.send(json!({"t":"resume","session":"s-1","cols":120,"rows":30})).await;
    assert!(c.until("error").await["msg"].as_str().unwrap().contains("no longer on the list"));

    // With neither a note nor a tab name, the tab is named after the topic.
    let kept = json!([{"id":"s-1","name":"Fix login","cwd":work,"claude_dir":claude}]);
    std::fs::write(dir.path().join("kept-sessions.json"), kept.to_string()).unwrap();
    c.send(json!({"t":"resume","session":"s-1","cols":120,"rows":30})).await;
    assert_eq!(c.until("state").await["tabs"][1]["name"], "Fix login");
}
