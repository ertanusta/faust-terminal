<p align="center"><img src="assets/images/icon.png" width="128" alt="Faust icon"></p>

<h1 align="center">Faust</h1>

<p align="center">A light terminal for macOS that opens from the notch.</p>

<p align="center"><a href="https://github.com/ertanusta/faust-terminal/releases/latest"><b>Download the latest version</b></a></p>

![Four terminals side by side with the file tree](assets/images/grid.png)

Move the mouse to the notch, or press <kbd>⌥ ⇧ Space</kbd>, and your terminals drop down. Go back to the notch or click another window and they are out of the way again, still running.

## What it does

- **Tabs and a grid.** Up to six terminals side by side in each tab.
- **File tree.** Follows the directory you are in. Click a file to open it, <kbd>⌘</kbd>-click to type its path, double-click a folder to type `cd` to it.
- **Suggestions from your history.** They appear faded as you type; press <kbd>→</kbd> to accept.
- **Your own zsh.** Your `.zshrc`, aliases and prompt work as they are.
- **Agent page.** Every Claude Code session you run in Faust, live and side by side.
- **Notch alerts.** When Faust is hidden and a session needs you, you hear about it at the notch.
- **Themes.** Seven dark and one light, for the window and the terminals. Claude Code can [follow along](#themes).
- **Copy the last output.** <kbd>⌘ ⇧ C</kbd> copies [Claude's last reply or the last command's output](#copy-the-last-output), with nothing to select.
- **Read and edit files.** Click a file in the tree and it [opens next to the terminal](#files), Markdown also formatted.
- **Open links.** Click a web address in the terminal and it opens in your browser.
- **Small.** Written in Rust with the WebKit that comes with macOS. About 100 MB with one terminal open, WebKit's processes included.

## Shortcuts

| Shortcut | Action |
|---|---|
| <kbd>⌥ ⇧ Space</kbd> | Show or hide Faust |
| <kbd>⌘ Esc</kbd> | Hide |
| <kbd>⌘ T</kbd>, <kbd>⌘ 1</kbd>–<kbd>9</kbd> | New tab, go to a tab |
| Double-click a tab | Rename it |
| <kbd>⌘ D</kbd> | Add a terminal to the grid |
| <kbd>⌘ [</kbd> <kbd>⌘ ]</kbd> | Move between terminals |
| <kbd>⌘ W</kbd> twice | Close the terminal |
| <kbd>⌘ J</kbd> | Agent page |
| <kbd>⌘ B</kbd> | File tree |
| <kbd>⌘ ↩</kbd> | Switch between full screen and a small window |
| <kbd>⌘ K</kbd> | Clear |
| <kbd>⌘ +</kbd> <kbd>⌘ -</kbd> | Text size |
| <kbd>⌘ ←</kbd> <kbd>⌘ →</kbd> | Go to the start or end of the line |
| <kbd>⌘ ⌫</kbd> | Delete everything left of the cursor |
| <kbd>⌘ S</kbd> or <kbd>⌘ ,</kbd> | Settings |
| <kbd>⌘ S</kbd>, <kbd>⌘ W</kbd> in an open file | Save it, close it |
| <kbd>⌘ C</kbd> <kbd>⌘ V</kbd> | Copy, paste |
| <kbd>⌘ ⇧ C</kbd> | Copy the last output |
| <kbd>⇧ ↩</kbd> | New line without running or sending, in the shell and in Claude Code |
| <kbd>→</kbd> | Accept the faded suggestion |
| <kbd>Tab</kbd> | Completion menu |
| `# question` <kbd>↩</kbd> | Turn a question into a command |

With Claude Code installed, type `# which process is using port 3000` and press Enter. The command is written on the line for you to check; it runs only when you press Enter again.

## Copy the last output

Press <kbd>⌘⇧C</kbd> and the last output of the selected terminal is on the clipboard.

- **In Claude Code** it is Claude's last reply as Markdown, without the line breaks and borders of the screen. Faust reads it from the session's own record in `~/.claude/projects`.
- **In the shell** it is the output of the last command, or what a running command has written so far. Only what is still in the terminal's history (2000 lines) can be copied.

## Files

Click a file in the tree to open it next to the terminal. <kbd>⌘</kbd>-click types its path in the terminal instead.

- **Markdown** opens formatted; **Raw** shows the text for editing. HTML in it is shown as text and images are not loaded.
- **HTML** opens as source, and **Browser** shows the saved page in your browser.
- If another program, such as Claude Code, changed the file while you were editing, Faust asks before saving over it. Without unsaved changes, the new version is loaded when you return to the file.
- One file is open at a time, as UTF-8 text. Of a file over 2 MB only the beginning is shown, read only.

## Agent page

![The agent page with a session waiting for approval](assets/images/agents.png)

Press <kbd>⌘J</kbd>. Sessions that need an answer come first, then the working ones; finished ones wait in the strip at the bottom. The tiles are the real terminals, so you can answer right there. Each session shows the name of its tab, then its directory; click a tab twice to name it. Every tab has its own color, and so does its character. If a session is waiting, Faust opens on this page.

Sessions in other terminal apps are not shown.

### Saved sessions

When you close a terminal with <kbd>⌘W</kbd> while Claude Code runs in it, Faust asks whether to save the session, with a few words to remember it by. Saved sessions are at the bottom of the agent page; click one to continue it in a new tab, in the folder it was in. When you quit Faust with ⏻, it asks the same once for all open sessions and saves each under the name of its tab. ✕ only takes a session off the list. Claude Code itself deletes conversations after 30 days unless you change `cleanupPeriodDays`.

## Notch alerts

![A character hanging from the notch with the message "Tab 1 game needs approval"](assets/images/notch.png)

Mefisto drops out of the notch when a session asks for approval, has a question or finishes. Click it to open the agent page. You can turn the agent page and the alerts off separately in the settings (<kbd>⌘S</kbd>).

## Voice

Talk to Claude Code without touching the keyboard. Turn it on in the settings or with <kbd>⌥ ⇧ V</kbd>; it is off by default, and understands Turkish for now.

- **"Hey Asistan"**, wait for the sound, then speak. Faust starts [Claude Code's own dictation](https://code.claude.com/docs/en/voice-dictation) and sends the prompt when you stop. Sessions that were started before you turned voice on have to be restarted for this; in those Faust sends what macOS understood.
- **"Hey Asistan, testleri çalıştır"** in one breath is sent as macOS understood it.
- **"Hey Asistan, dur"** interrupts Claude. Saying **"iptal"** while dictating drops the dictation.

It goes to the terminal you were last in, and only if Claude Code is running there. Nothing is sent while Claude is asking something: approve with the keyboard. If you have unsent text in the prompt, what you say is added to it and not sent.

While a reply is being read aloud, "Hey Asistan", "sus" or "yeter" only stops the reading; say the name again for a request. Over loud speakers Faust may not hear you: use the keys above, or headphones. Faust does not listen while the screen is locked.

Faust listens for its name on this Mac only. Claude Code's dictation sends the recording to Anthropic.

### Replies read aloud

What you ask by voice is answered aloud, what you type is answered in silence. To change that for a session, type these in Claude Code. They do not reach Claude, so they cost no tokens.

| Type | |
|---|---|
| `speak on` / `speak off` | Read every reply of this session aloud, or none |
| `speak auto` | Back to answering aloud only what you ask by voice |
| `speak stop`, <kbd>Esc</kbd> or <kbd>⌥ ⇧ V</kbd> | Be quiet now |
| `speak again` | Read the whole last reply |
| `speak full` / `speak short` | Read whole replies, or only the beginning and the final question |

Only sessions in Faust speak. By voice: "Hey Asistan, sesli aç", "sus", "tekrar oku", "sesli kapat". Faust uses the voices of macOS and adds this to its own sessions only; nothing is installed in your Claude folder.

## Themes

Pick one in the settings (<kbd>⌘S</kbd>): Black, Dusty Blue, Dusk, Mist, Iceberg, Harbor, Storm or the light Daylight. It changes the window and the terminal colors at once.

Claude Code can follow along: pick a theme in Faust first, then type `/theme` in Claude Code once and choose **Faust**. From then on its colors change with Faust's, in open sessions too. Faust writes them to `~/.claude/themes/faust.json` when you pick a theme.

## Install

Requires macOS 12 or later, on Apple silicon or Intel.

1. Download `Faust-x.y.z.dmg` from the [latest release](https://github.com/ertanusta/faust-terminal/releases/latest).
2. Open it and drag Faust onto Applications.
3. Open Faust. macOS blocks it the first time because the app is not notarized by Apple: go to **System Settings → Privacy & Security** and click **Open Anyway**.

Faust has no Dock icon. Move the mouse to the notch to see it. On a Mac without a notch, use the middle of the screen's top edge.

## Usage

The top right shows how much of your Claude account's 5-hour and weekly limits you have used. It appears after the first reply in a session you start in Faust, and fades when it is more than 30 minutes old. Faust reads it from the status line of its own sessions and does not change `~/.claude/settings.json`. Your own `statusLine` keeps working; only if a project brings one, Faust leaves it alone and does not show this.

## Configuration

Faust writes `~/.config/faust/config.toml` the first time it runs:

```toml
port = 7717          # used only on this computer
hover_ms = 150       # how long to rest on the notch before it opens
width = 0.86         # size of the small window, relative to the screen
height = 0.68
hotkey = "Alt+Shift+Space"
ai_model = "haiku"   # model used by "# question"
voice_hotkey = "Alt+Shift+V"
voice_pause = 3.0    # seconds of silence after which what you said is sent
reply_voice = ""     # voice for the replies, see: say -v '?' (empty: by language)
reply_speed = 200    # words per minute
claude_dir = ""      # such as "~/.claude-work"; empty: ~/.claude
```

If you set `CLAUDE_CONFIG_DIR` in your shell or an alias, Faust finds that folder by itself once you start `claude`.

Restart Faust after changing the file.

## Build it yourself

You need [Rust](https://rustup.rs) and the Xcode command line tools.

```sh
cargo test             # run the tests
./scripts/bundle.sh    # build dist/Faust.app and the DMG
./scripts/measure.sh   # measure memory and CPU
```

To publish a version, raise `version` in `Cargo.toml`, commit, and run `./scripts/release.sh "What changed"`. It tags the commit and uploads the DMG.

## Credits

The terminal view is [xterm.js](https://github.com/xtermjs/xterm.js) (MIT, see `ui/vendor/LICENSE`).

## License

[MIT](LICENSE)
