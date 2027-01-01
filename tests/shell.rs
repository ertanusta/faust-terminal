//! With a real zsh: the user's settings, the faded suggestion, the AI command.
mod common;
use faust::server::Shell;
use common::*;
use std::os::unix::fs::PermissionsExt;

/// Printed right before the output of a command.
const START: &str = "\r\n\x1b]133;C\x07";

/// Starts zsh with a temporary HOME and a fake `claude`.
async fn zsh() -> (tempfile::TempDir, Client, u64) {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    std::fs::write(h.join(".zshrc"), "PROMPT='ready> '\nalias hi='print alias-worked'\nHISTFILE=$HOME/.zsh_history\nHISTSIZE=100\n").unwrap();
    std::fs::write(h.join(".zsh_history"), "echo hidden-command\n").unwrap();
    let fake = h.join("claude");
    std::fs::write(&fake, "#!/bin/sh\necho 'echo ai-$((20+3))'\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut shell = Shell::zsh(&h.join("cfg")).unwrap();
    shell.env.push(("HOME".into(), h.display().to_string()));
    shell.env.push(("FAUST_USER_ZDOTDIR".into(), h.display().to_string()));
    shell.env.push(("FAUST_CLAUDE".into(), fake.display().to_string()));
    let addr = start(shell, h).await;
    let mut c = Client::connect(addr, TOKEN).await;
    let id = c.new_tab().await;
    c.see("ready> ").await;
    (home, c, id)
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_the_users_own_zshrc_and_reports_the_folder() {
    let (home, mut c, id) = zsh().await;
    c.input(id, "hi\r").await;
    c.see("alias-worked\r\n").await;
    let real = home.path().canonicalize().unwrap();
    c.see("\x1b]7;file://").await;
    assert!(c.screen.contains(real.file_name().unwrap().to_str().unwrap()));
}

#[tokio::test(flavor = "multi_thread")]
async fn shows_history_ghost_text_and_right_arrow_accepts_it() {
    let (_home, mut c, id) = zsh().await;
    c.input(id, "echo hid").await;
    c.see("den-command").await;
    c.screen.clear();
    c.input(id, "\x1b[C\r").await;
    c.see(&format!("{START}hidden-command\r\n")).await;
}

/// The accepted text is drawn again in the normal color, also after typing letter by letter.
#[tokio::test(flavor = "multi_thread")]
async fn accepted_suggestion_is_no_longer_faded() {
    let (_home, mut c, id) = zsh().await;
    for key in ["e", "c", "h", "o", " ", "h", "i", "d"] {
        c.screen.clear();
        c.input(id, key).await;
        c.see(key).await;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    c.screen.clear();
    c.input(id, "\x1b[C").await;
    // zsh repeats the color code between the letters.
    while !c.screen.replace("\x1b[39m", "").contains("den-command") {
        c.next().await.expect("connection closed");
    }
    assert!(!c.screen.contains("\x1b[90m"), "{:?}", c.screen);
}

#[tokio::test(flavor = "multi_thread")]
async fn hash_prompt_writes_a_command_but_does_not_run_it() {
    let (_home, mut c, id) = zsh().await;
    c.input(id, "# do something\r").await;
    c.see("echo ai-$((20+3))").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!c.screen.contains("ai-23"));
    c.input(id, "\r").await;
    c.see("ai-23").await;
}

/// A fake `claude` that applies the setting it gets: runs the status line command with sample JSON.
const FAKE_CLAUDE: &str = r##"#!/bin/sh
echo "args[$*]"
[ "$1" = --settings ] || exit 0
printf %s "$2" > "$HOME/given.json"
plutil -extract statusLine raw -o /dev/null "$HOME/given.json" >/dev/null || exit 0
printf '{"session_id":"a","rate_limits":{}}' | sh -c "$(plutil -extract statusLine.command raw -o - "$HOME/given.json")"
"##;

#[tokio::test(flavor = "multi_thread")]
async fn claude_in_a_pane_saves_its_usage_unless_the_user_has_a_status_line() {
    let (home, mut c, id) = zsh().await;
    let h = home.path();
    std::fs::create_dir_all(h.join("bin")).unwrap();
    std::fs::write(h.join("bin/claude"), FAKE_CLAUDE).unwrap();
    std::fs::set_permissions(h.join("bin/claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    c.input(id, "path=(~/bin $path)\r").await;

    c.input(id, "claude 'fix the bug'; echo finished-$((1+1))\r").await;
    c.see("finished-2").await;
    assert!(c.screen.contains("args[--settings {"), "{:?}", c.screen);
    assert!(c.screen.contains("} fix the bug]"));
    assert_eq!(std::fs::read_to_string(h.join("claude-usage.json")).unwrap(), r#"{"session_id":"a","rate_limits":{}}"#);

    // Subcommands, a custom --settings and output piped to another program are left alone.
    for (command, args) in [("claude mcp list", "args[mcp list]"), ("claude -c --settings x.json", "args[-c --settings x.json]"), ("claude -c | cat", "args[-c]")] {
        c.screen.clear();
        c.input(id, &format!("{command}; echo end-$((2+2))\r")).await;
        c.see("end-4").await;
        assert!(c.screen.contains(args), "{command}: {:?}", c.screen);
    }

    // If the user has their own status line, it stays.
    std::fs::create_dir_all(h.join(".claude")).unwrap();
    std::fs::write(h.join(".claude/settings.json"), r#"{"statusLine":{"type":"command","command":"date"}}"#).unwrap();
    c.screen.clear();
    c.input(id, "claude -c; echo end-$((3+3))\r").await;
    c.see("end-6").await;
    let given = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(h.join("given.json")).unwrap()).unwrap();
    assert_eq!((given().get("statusLine"), given().get("voice")), (None, None));
    assert_eq!(given()["hooks"].as_object().unwrap().len(), 4);

    // A Claude folder of any name is found, also if it is set for one command; voice needs the tap mode.
    std::fs::write(h.join("config.toml"), "voice = true\n").unwrap();
    for _ in 0..2 {
        c.screen.clear();
        c.input(id, "CLAUDE_CONFIG_DIR=~/.claude-tracker claude -c; echo end-$((4+4))\r").await;
        c.see("end-8").await;
    }
    assert_eq!(given()["voice"]["mode"], "tap");
    assert_eq!(std::fs::read_to_string(h.join("claude-dirs")).unwrap(), format!("{}/.claude-tracker\n", h.display()));
}

/// ⌘⇧C copies what is between these marks.
#[tokio::test(flavor = "multi_thread")]
async fn marks_where_the_output_of_a_command_starts_and_ends() {
    let (_home, mut c, id) = zsh().await;
    c.screen.clear();
    c.input(id, "echo out-$((1+1))\r").await;
    c.see("\x1b]133;C\x07out-2\r\n\x1b]133;D\x07").await;
    // Without a newline zsh adds a "%"; it is not part of the output.
    c.input(id, "printf bare-$((2+2))\r").await;
    c.see("\x1b]133;C\x07bare-4\x1b]133;D\x07").await;
    c.see("%").await;
    // The user can turn zsh's mark off.
    c.input(id, "unsetopt prompt_sp\r").await;
    c.input(id, "echo off-$((3+3))\r").await;
    c.see("\x1b]133;C\x07off-6\r\n\x1b]133;D\x07").await;
}

/// ⌘⌫ reaches the terminal as Ctrl+U; as on a Mac, it deletes only what is left of the cursor.
#[tokio::test(flavor = "multi_thread")]
async fn ctrl_u_deletes_only_what_is_left_of_the_cursor() {
    let (_home, mut c, id) = zsh().await;
    c.input(id, "echo removed; echo kept-$((4+4))").await;
    c.input(id, &"\x1b[D".repeat("echo kept-$((4+4))".len())).await;
    c.input(id, "\x15\r").await;
    c.see(&format!("{START}kept-8\r\n")).await;
    assert!(!c.screen.contains("removed\r\n"));
}

/// ⌘← and ⌘→ reach the terminal as Ctrl+A and Ctrl+E.
#[tokio::test(flavor = "multi_thread")]
async fn ctrl_a_and_ctrl_e_go_to_the_ends_of_the_line() {
    let (_home, mut c, id) = zsh().await;
    c.input(id, "middle-$((4+4))").await;
    c.input(id, "\x01echo start-").await;
    c.input(id, "\x05-end\r").await;
    c.see(&format!("{START}start-middle-8-end\r\n")).await;
}

/// In vi mode the same keys would otherwise leave insert mode and run the line.
#[tokio::test(flavor = "multi_thread")]
async fn shift_enter_adds_a_line_without_running_it() {
    for mode in ["-e", "-v"] {
        let (_home, mut c, id) = zsh().await;
        c.input(id, &format!("bindkey {mode}; echo mode-$((1+1))\r")).await;
        c.see("mode-2").await;
        c.see("ready> ").await;
        c.screen.clear();
        c.input(id, "echo one-$((1+1))\x1b\r").await;
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        c.input(id, "echo two-$((2+2))").await;
        c.see("2))").await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(!c.screen.contains("one-2"), "{mode}: {:?}", c.screen);
        c.input(id, "\r").await;
        c.see("one-2\r\ntwo-4\r\n").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_session_is_resumed_at_the_first_prompt() {
    for (folder, command) in [(".claude", "claude --resume s-1"), (".claude-tracker", "CLAUDE_CONFIG_DIR=")] {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::write(h.join(".zshrc"), "PROMPT='ready> '\nfunction claude { print -r -- \"got[$*][$CLAUDE_CONFIG_DIR][$FAUST_RESUME]\" }\n").unwrap();
        let mut shell = Shell::zsh(&h.join("cfg")).unwrap();
        for (k, v) in [("HOME", h.display().to_string()), ("FAUST_USER_ZDOTDIR", h.display().to_string()), ("FAUST_RESUME", "s-1".into()), ("FAUST_RESUME_DIR", h.join(folder).display().to_string())] {
            shell.env.push((k.into(), v));
        }
        let mut c = Client::connect(start(shell, h).await, TOKEN).await;
        let id = c.new_tab().await;
        let dir = if folder == ".claude" { String::new() } else { h.join(folder).display().to_string() };
        c.see(&format!("got[--resume s-1][{dir}][]")).await;
        assert!(c.screen.contains(command), "{:?}", c.screen);
        // Only once.
        c.screen.clear();
        c.input(id, "echo next-$((1+1))\r").await;
        c.see("next-2").await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!c.screen.contains("got["), "{:?}", c.screen);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_session_with_an_odd_id_runs_nothing() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    std::fs::write(h.join(".zshrc"), "PROMPT='ready> '\n").unwrap();
    let mut shell = Shell::zsh(&h.join("cfg")).unwrap();
    for (k, v) in [("HOME", h.display().to_string()), ("FAUST_USER_ZDOTDIR", h.display().to_string()), ("FAUST_RESUME", "s; touch $HOME/ran".into())] {
        shell.env.push((k.into(), v));
    }
    let mut c = Client::connect(start(shell, h).await, TOKEN).await;
    let id = c.new_tab().await;
    c.input(id, "echo next-$((1+1))\r").await;
    c.see("next-2").await;
    assert!(!h.join("ran").exists() && !c.screen.contains("--resume"), "{:?}", c.screen);
}
