//! Faust: a terminal window that opens when the mouse goes to the notch.
use faust::{
    alerts::Alerts,
    auth,
    blur::{self, Blur, Next},
    bubble::Bubble,
    config,
    conversation::Conversation,
    links, listen,
    notch::{close_wait, hot_zone, panel_frame, Dwell, Rect},
    reveal::{Reveal, CLOSE},
    server::{serve, Config, Hub, Shell},
    LEVEL,
};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use muda::{Menu, PredefinedMenuItem, Submenu};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationPresentationOptions, NSEvent, NSPasteboard, NSPasteboardTypeString, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWorkspace};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSSize, NSString};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::macos::{ActivationPolicy, EventLoopExtMacOS, WindowExtMacOS},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

const TICK: Duration = Duration::from_millis(60);
/// How rarely the loop wakes when the mouse is still and nothing is animating.
const REST: Duration = Duration::from_millis(250);
/// The loop stays quick for this long after the mouse stops.
const ALERT: Duration = Duration::from_secs(2);
/// A panel opened by the mouse and never touched closes this long after the mouse leaves.
const LEAVE_MS: u64 = 600;

enum Message {
    Ready,
    Engaged,
    Full(bool),
    Hide,
    Quit,
    Hotkey,
    VoiceHotkey,
    /// The answer to the permission questions for voice.
    Voice(bool),
}

struct Screen {
    frame: Rect,
    notch_w: f64,
    notch_h: f64,
    menu_h: f64,
}

/// The screen the mouse is on, and its notch if it has one.
fn screen_at(mtm: MainThreadMarker, x: f64, y: f64) -> Option<Screen> {
    let screens = NSScreen::screens(mtm);
    screens.iter().find_map(|s| {
        let f = s.frame();
        let frame = Rect { x: f.origin.x, y: f.origin.y, w: f.size.width, h: f.size.height };
        if !frame.contains(x, y) {
            return None;
        }
        let top = s.safeAreaInsets().top;
        let sides = s.auxiliaryTopLeftArea().size.width + s.auxiliaryTopRightArea().size.width;
        let notch_w = if top > 0.0 { frame.w - sides } else { 0.0 };
        let visible = s.visibleFrame();
        let menu_h = frame.y + frame.h - visible.origin.y - visible.size.height;
        Some(Screen { frame, notch_w, notch_h: top, menu_h })
    })
}

/// Fills the screen, or sits at the top center at the configured size.
fn place(window: &NSWindow, screen: &Screen, full: bool, settings: &config::Settings) -> Rect {
    let (w, h) = if full { (1.0, 1.0) } else { (settings.width, settings.height) };
    let panel = panel_frame(screen.frame, w, h);
    window.setFrame_display(NSRect::new(NSPoint::new(panel.x, panel.y), NSSize::new(panel.w, panel.h)), true);
    panel
}

/// Hides the menu bar behind the full-screen panel; otherwise the menus and icons of the app behind
/// can show over it. macOS applies this only while Faust is active and requires hiding the Dock too.
fn hide_menu_bar(mtm: MainThreadMarker, on: bool) {
    let options = if on {
        NSApplicationPresentationOptions::HideMenuBar | NSApplicationPresentationOptions::HideDock
    } else {
        NSApplicationPresentationOptions::empty()
    };
    NSApplication::sharedApplication(mtm).setPresentationOptions(options);
}

/// The app in front. Helpers without a menu (Faust included) do not count: when Mission Control
/// opens, macOS skips them and brings the last regular app to the front.
fn front_app() -> Option<i32> {
    NSWorkspace::sharedWorkspace().menuBarOwningApplication().map(|a| a.processIdentifier())
}

/// Notes why the panel closed and which app was in front, to find out why it closes when it should not.
fn log_hidden(file: &std::path::Path, why: &str) {
    use std::io::Write;
    // Only the recent ones matter.
    let long = file.metadata().is_ok_and(|m| m.len() > 64 * 1024);
    let front = NSWorkspace::sharedWorkspace().frontmostApplication().and_then(|a| a.localizedName()).map(|n| n.to_string()).unwrap_or_default();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!long).truncate(long).open(file) {
        let _ = writeln!(f, "{} {why} (in front: {front})", NSDate::now().description());
    }
}

fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("speak-hook") {
        faust::speak::hook();
        return Ok(());
    }
    let home = PathBuf::from(std::env::var("HOME")?);
    let dir = home.join(".config/faust");
    let settings_file = dir.join("config.toml");
    let hidden_log = dir.join("hidden.log");
    std::fs::create_dir_all(&dir)?;
    let settings = config::load(&dir.join("config.toml"))?;
    let token = auth::load_or_create_token(&dir.join("token"))?;
    let mut shell = Shell::zsh(&dir.join("zsh"))?;
    shell.env.push(("FAUST_AI_MODEL".into(), settings.ai_model.clone()));

    let claude_dir = match settings.claude_dir.as_str() {
        "" => std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from),
        dir => {
            let dir = dir.strip_prefix("~/").map_or_else(|| PathBuf::from(dir), |rest| home.join(rest));
            // Naming the default folder would make Claude Code look for its account inside it.
            if dir != home.join(".claude") { shell.env.push(("CLAUDE_CONFIG_DIR".into(), dir.display().to_string())) }
            dir
        }
    };

    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let hub = Hub::new(Config {
        token: token.clone(),
        shell,
        claude_dir,
        settings: dir.join("config.toml"),
        cwd: home,
    });
    {
        let _tokio = runtime.enter();
        hub.watch_claude(settings.claude_sessions, settings.notch_alerts);
    }
    // Reachable only from this computer. If the port is taken, Faust is already running.
    let address = format!("127.0.0.1:{}", settings.port).parse()?;
    let listener = runtime.block_on(serve(hub.clone(), address))
        .map_err(|e| anyhow::anyhow!("Could not open {address} (Faust may already be running): {e}"))?;

    let mut event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    // Measuring must not take the focus: a Faust in use would hide.
    let measuring = std::env::var("FAUST_SHOW").is_ok_and(|v| v == "cycle");
    event_loop.set_activation_policy(if measuring { ActivationPolicy::Prohibited } else { ActivationPolicy::Accessory });
    event_loop.set_activate_ignoring_other_apps(!measuring);
    let proxy = event_loop.create_proxy();
    let pressed = event_loop.create_proxy();
    let allowed = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Faust")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_visible(false)
        .build(&event_loop)?;
    let webview = WebViewBuilder::new()
        .with_url(format!("http://{}/#t={token}", listener.addr))
        .with_transparent(true)
        .with_accept_first_mouse(true)
        .with_ipc_handler(move |request| {
            if let Some(text) = request.body().strip_prefix("copy ") {
                let clipboard = NSPasteboard::generalPasteboard();
                clipboard.clearContents();
                clipboard.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
                return;
            }
            if let Some(url) = request.body().strip_prefix("open ") {
                // The panel would cover the browser.
                if links::open(url) { let _ = proxy.send_event(Message::Hide); }
                return;
            }
            if let Some(path) = request.body().strip_prefix("browse ") {
                if links::browse(path.as_ref()) { let _ = proxy.send_event(Message::Hide); }
                return;
            }
            let message = match request.body().as_str() {
                "ready" => Message::Ready,
                "engaged" => Message::Engaged,
                "full" => Message::Full(true),
                "window" => Message::Full(false),
                "hide" => Message::Hide,
                "quit" => Message::Quit,
                _ => return,
            };
            let _ = proxy.send_event(message);
        })
        .build(&window)?;

    let mtm = MainThreadMarker::new().expect("main thread");
    let ns_window: &NSWindow = unsafe { &*window.ns_window().cast::<NSWindow>() };
    ns_window.setLevel(LEVEL);
    ns_window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );

    // Undo, copy and paste shortcuts work in the webview only if there is an Edit menu.
    let menu = Menu::new();
    let edit = Submenu::new("Edit", true);
    edit.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::select_all(None),
    ])?;
    menu.append(&edit)?;

    let hotkeys = GlobalHotKeyManager::new()?;
    let voice_key = settings.voice_hotkey.parse::<HotKey>().map(|k| k.id()).ok();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = pressed.send_event(if Some(e.id) == voice_key { Message::VoiceHotkey } else { Message::Hotkey });
        }
    }));
    for key in [&settings.hotkey, &settings.voice_hotkey] {
        match key.parse::<HotKey>() {
            Ok(key) => {
                if let Err(e) = hotkeys.register(key) {
                    eprintln!("Could not register the hotkey: {e}");
                }
            }
            Err(e) => eprintln!("Could not parse the hotkey in the settings: {e}"),
        }
    }
    hub.set_voice(settings.voice);

    let started = Instant::now();
    let mut dwell = Dwell::default();
    let mut shown = false;
    let mut full = true;
    let mut engaged = false;
    let mut outside_since: Option<Instant> = None;
    let mut blur = Blur::default();
    // The app that was in front before the panel opened.
    let mut before = None;
    let mut hide_at: Option<Instant> = None;
    let mut reveal = Reveal::default();
    let mut bar = 38.0;
    let mut last_mouse = (f64::NAN, f64::NAN);
    let mut in_zone = false;
    let mut moved_at = Instant::now();
    let mut lively = true;
    let mut panel = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    // For development: show the panel at launch.
    // An "open" command sent before the page loads would be lost, so wait for "ready".
    let debug_show = std::env::var_os("FAUST_SHOW").is_some();
    let debug_cycle = measuring;
    // "cycle" is for measuring: the window is drawn but invisible and takes no clicks or focus.
    if debug_cycle {
        ns_window.setAlphaValue(0.02);
        ns_window.setIgnoresMouseEvents(true);
    }
    let mut cycle_at: Option<Instant> = None;
    // An "open" command sent before the page loads would be lost, so wait for "ready".
    let mut show_now = false;
    let mut alerts = Alerts::default();
    let mut bubble: Option<Bubble> = None;
    let mut sessions = Vec::new();
    let (mut changes, mut was_shown) = (0, false);
    let mut voice: Option<Conversation> = None;
    let mut asking = false;
    let (mut locked, mut lock_checked) = (false, Instant::now());
    event_loop.run(move |event, target, flow| {
        let _keep = (&hotkeys, &runtime);
        *flow = ControlFlow::WaitUntil(Instant::now() + if lively { TICK } else { REST });
        let mut show = false;
        let mut hide = false;
        let mut why = "asked";
        let mut refocus = false;
        // Open the agent page: the bubble was clicked.
        let mut agents = false;
        match event {
            Event::NewEvents(tao::event::StartCause::Init) => menu.init_for_nsapp(),
            Event::UserEvent(Message::Ready) if debug_show => {
                show_now = true;
                eprintln!("window {}", ns_window.windowNumber());
                cycle_at = debug_cycle.then(|| Instant::now() + Duration::from_secs(12));
            }
            Event::UserEvent(Message::Ready) => {}
            Event::UserEvent(Message::Engaged) => engaged = true,
            Event::UserEvent(Message::Hide) => hide = true,
            Event::UserEvent(Message::Hotkey) => {
                (show, hide) = (!shown, shown);
                engaged = true;
            }
            // The key for voice is the one at hand when the reading should stop.
            Event::UserEvent(Message::VoiceHotkey) if hub.speaker().speaking() => hub.speaker().hush(),
            Event::UserEvent(Message::VoiceHotkey) => {
                let on = !hub.voice();
                hub.set_voice(on);
                if let Err(e) = config::set_bool(&settings_file, "voice", on) { eprintln!("Could not save the setting: {e}") }
            }
            Event::UserEvent(Message::Voice(allowed)) => {
                asking = false;
                let started = if !allowed {
                    Err(anyhow::anyhow!("Allow Faust under Microphone and Speech Recognition in System Settings → Privacy & Security."))
                } else if hub.voice() {
                    Conversation::start(hub.clone(), &settings.voice_language, (settings.voice_pause.clamp(1.0, 30.0) * 1000.0) as u64).map(Some)
                } else {
                    Ok(None)
                };
                match started {
                    Ok(started) => voice = started,
                    Err(e) => {
                        hub.set_voice(false);
                        hub.complain(&format!("Voice is off: {e}"));
                    }
                }
            }
            Event::UserEvent(Message::Full(on)) => {
                full = on;
                let mouse = NSEvent::mouseLocation();
                if let (true, Some(screen)) = (shown, screen_at(mtm, mouse.x, mouse.y)) {
                    panel = place(ns_window, &screen, full, &settings);
                    if !debug_cycle { hide_menu_bar(mtm, full) }
                    // The mouse may end up outside after shrinking; the panel should not close by itself.
                    engaged = true;
                }
            }
            Event::UserEvent(Message::Quit) => *flow = ControlFlow::Exit,
            // Closes when something else is clicked, but not when Mission Control opens.
            Event::WindowEvent { event: WindowEvent::MouseInput { state: ElementState::Pressed, .. }, window_id, .. } if window_id != window.id() => {
                (show, agents, engaged) = (!shown, true, true);
            }
            Event::WindowEvent { event: WindowEvent::Focused(false), window_id, .. } if window_id == window.id() && shown && !debug_show => {
                let swiped = blur::since_swipe() < blur::SWIPE_MS;
                let direct = !swiped && (blur::since_click() < 400 || blur::since_modifier() < 150 || front_app() != before || !blur::dock_layer());
                hide = blur.lost(started.elapsed().as_millis() as u64, direct) == Next::Hide;
                why = "another app was chosen";
            }
            Event::WindowEvent { event: WindowEvent::Focused(true), window_id, .. } if window_id == window.id() => blur.reset(),
            Event::WindowEvent { event: WindowEvent::CloseRequested, window_id, .. } if window_id == window.id() => hide = true,
            Event::MainEventsCleared => {
                let mouse = NSEvent::mouseLocation();
                // Do not query the screens if the mouse has not moved and is not resting on the notch.
                let moved = last_mouse != (mouse.x, mouse.y);
                last_mouse = (mouse.x, mouse.y);
                if moved { moved_at = Instant::now() }
                let now = started.elapsed().as_millis() as u64;
                let away = blur.waiting(now).is_some();
                if let Some(screen) = (moved || in_zone).then(|| screen_at(mtm, mouse.x, mouse.y)).flatten() {
                    let (w, h) = if screen.notch_w > 0.0 { (screen.notch_w, screen.notch_h) } else { (200.0, 3.0) };
                    let inside = hot_zone(screen.frame, w, h).contains(mouse.x, mouse.y);
                    in_zone = inside;
                    if dwell.update(inside, now, if shown { close_wait(screen.frame, mouse.y, settings.hover_ms) } else { settings.hover_ms }) && !away {
                        if !shown {
                            show = true;
                            engaged = false;
                        } else if full && !debug_show {
                            // In full screen, going to the notch again closes the panel.
                            (hide, why) = (true, "the mouse rested on the notch");
                        }
                    }
                }
                let latest = hub.changes();
                let was_locked = locked;
                if (voice.is_some() || asking || locked) && lock_checked.elapsed() > Duration::from_millis(500) {
                    (locked, lock_checked) = (listen::locked(), Instant::now());
                }
                if latest != changes || asking || locked || was_locked {
                    if !hub.voice() || locked {
                        voice = None;
                    } else if voice.is_none() && !asking {
                        asking = true;
                        let allowed = allowed.clone();
                        listen::ask_permission(move |ok| { let _ = allowed.send_event(Message::Voice(ok)); });
                    }
                }
                if let Some(v) = &mut voice { v.tick() }
                if latest != changes || shown != was_shown || bubble.is_some() {
                    if latest != changes { sessions = hub.alert_sessions() }
                    (changes, was_shown) = (latest, shown);
                    let alert = alerts.update(&sessions, shown, now);
                    match (&mut bubble, alert) {
                        (Some(b), Some(a)) if *b.alert() == a && !b.leaving() => {}
                        (current, Some(a)) => {
                            let slide = current.as_ref().is_none_or(Bubble::leaving);
                            // The alert appears on the screen being used.
                            if let Some(s) = screen_at(mtm, mouse.x, mouse.y) {
                                let top = if s.notch_h > 0.0 { s.notch_h } else { s.menu_h };
                                *current = Bubble::new(target, mtm, (s.frame.x + s.frame.w / 2.0, s.frame.y + s.frame.h - top), a, slide)
                                    .inspect_err(|e| eprintln!("Could not show the alert: {e}")).ok();
                            }
                        }
                        (Some(b), None) => b.leave(),
                        (None, None) => {}
                    }
                    if bubble.as_mut().is_some_and(|b| !b.tick()) { bubble = None }
                }
                if std::mem::take(&mut show_now) {
                    show = true;
                }
                if cycle_at.is_some_and(|t| Instant::now() >= t) {
                    (cycle_at, hide) = (None, true);
                }
                if let Some(waited) = blur.waiting(now) {
                    match blur.update(now, blur::dock_layer(), blur::since_swipe(), blur::since_click() < waited) {
                        Next::Keep => {}
                        Next::Hide => (hide, why) = (true, "another app took the focus"),
                        Next::Refocus => refocus = true,
                    }
                }
                if shown && !debug_show && !engaged && !away && !panel.contains(mouse.x, mouse.y) {
                    let since = *outside_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_millis(LEAVE_MS) { (hide, why) = (true, "the mouse left the panel") }
                } else {
                    outside_since = None;
                }
            }
            _ => {}
        }

        if refocus && shown && !hide {
            #[allow(deprecated)]
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
            window.set_focus();
            let _ = webview.focus();
        }
        if show {
            before = front_app();
            bubble = None;
            blur.reset();
            let mouse = NSEvent::mouseLocation();
            if let Some(screen) = screen_at(mtm, mouse.x, mouse.y) {
                panel = place(ns_window, &screen, full, &settings);
                // Clip before showing, or it flashes at full size for a moment.
                bar = screen.notch_h.max(38.0);
                reveal.open(ns_window, bar);
                if debug_cycle { ns_window.orderFrontRegardless() } else { window.set_visible(true) }
                if !debug_cycle {
                    #[allow(deprecated)]
                    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
                    window.set_focus();
                    hide_menu_bar(mtm, full);
                }
                let gap = if screen.notch_w > 0.0 { screen.notch_w + 12.0 } else { 0.0 };
                if !debug_cycle { let _ = webview.focus(); }
                let _ = webview.evaluate_script(&format!("window.faust?.open({gap}, {bar}, {agents})"));
                shown = true;
                hide_at = None;
                outside_since = None;
            }
        } else if hide && shown {
            log_hidden(&hidden_log, why);
            shown = false;
            blur.reset();
            let _ = webview.evaluate_script("window.faust?.close()");
            reveal.close(ns_window, bar);
            hide_at = Some(Instant::now() + CLOSE);
        }

        reveal.tick(ns_window);
        if hide_at.is_some_and(|t| Instant::now() >= t) {
            hide_at = None;
            window.set_visible(false);
            // Gives the focus back to the previous app.
            NSApplication::sharedApplication(mtm).hide(None);
            // Only after hiding, so that it does not take the focus back.
            hide_menu_bar(mtm, false);
        }
        lively = moved_at.elapsed() < ALERT.max(Duration::from_millis(settings.hover_ms * 2)) || hide_at.is_some() || cycle_at.is_some()
            || voice.as_ref().is_some_and(Conversation::busy) || reveal.running() || bubble.as_ref().is_some_and(Bubble::lively) || shown && !debug_show && !engaged
            || blur.waiting(started.elapsed().as_millis() as u64).is_some();
    })
}
