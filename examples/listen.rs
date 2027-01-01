//! Tries the speech recognition on its own. Needs an app bundle for the permissions: scripts/listen.sh
//!
//! `listen LOG`: writes what the microphone hears. `listen LOG FILE...`: recognizes sound files and quits.
use block2::RcBlock;
use faust::{listen::{ask_permission, prepare, read, recognizer, Listener}, voice::{after_name, meaning, Ear, Script}};
use objc2::AnyThread;
use objc2_foundation::{NSDate, NSError, NSRunLoop, NSString, NSURL};
use objc2_speech::{SFSpeechRecognitionResult, SFSpeechURLRecognitionRequest};
use std::{cell::RefCell, fs::File, io::Write, rc::Rc, sync::mpsc, time::{Duration, Instant}};

const LANGUAGE: &str = "tr-TR";

fn turn() { NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.05)); }

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut log = File::create(args.next().expect("log file"))?;
    let (tell, told) = mpsc::channel();
    writeln!(log, "Waiting for permission…")?;
    ask_permission(move |ok| { let _ = tell.send(ok); });
    let granted = loop { if let Ok(ok) = told.try_recv() { break ok } turn(); };
    if !granted { writeln!(log, "NOT ALLOWED")?; return Ok(()) }

    let mut files: Vec<String> = args.collect();
    let trace = files.first().is_some_and(|f| f == "--trace");
    if trace { files.remove(0); }
    let mut language = LANGUAGE.to_string();
    for path in &files {
        // A language among the files applies to the ones after it.
        if !path.contains('/') { language = path.clone(); continue }
        let started = Instant::now();
        let ear = recognizer(&language)?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let request = unsafe { SFSpeechURLRecognitionRequest::initWithURL(SFSpeechURLRecognitionRequest::alloc(), &url) };
        prepare(&request);
        let state = Rc::new(RefCell::new((Script::default(), false)));
        let to = state.clone();
        let block = RcBlock::new(move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
            let mut to = to.borrow_mut();
            if let Some(r) = unsafe { result.as_ref() } {
                if trace { eprintln!("{} {:?}", unsafe { r.isFinal() }, unsafe { r.bestTranscription().formattedString() }.to_string()) }
                read(r, &mut to.0);
                to.1 |= unsafe { r.isFinal() };
            }
            if let Some(e) = unsafe { error.as_ref() } { to.0.report(&format!("[error: {e}]"), true); to.1 = true }
        });
        let _task = unsafe { ear.recognitionTaskWithRequest_resultHandler(&request, &block) };
        while !state.borrow().1 && started.elapsed() < Duration::from_secs(8) { turn() }
        let text = state.borrow().0.text();
        let name = path.rsplit('/').next().unwrap_or(path);
        writeln!(log, "{language} {name} ({} ms): {text:?} → {:?}", started.elapsed().as_millis(), after_name(&text).map(meaning))?;
    }
    if !files.is_empty() { writeln!(log, "DONE")?; return Ok(()) }

    let mut listener = match Listener::start(LANGUAGE) {
        Ok(l) => l,
        Err(e) => { writeln!(log, "ERROR: {e}")?; return Ok(()) }
    };
    writeln!(log, "Listening. Say \"Hey Asistan, testleri çalıştır\".")?;
    // Forgotten in the background, it should not listen forever.
    let until = Instant::now() + Duration::from_secs(120);
    let mut ear = Ear::default();
    while Instant::now() < until {
        turn();
        let (text, now) = (listener.text(), listener.now());
        ear.hear(&text, now);
        if let Some((text, said)) = ear.pause(now) {
            listener.renew();
            match said {
                Some(said) => writeln!(log, "HEARD    {text:?} → {said:?}")?,
                None => writeln!(log, "(not for me) {text:?}")?,
            }
        }
    }
    writeln!(log, "Two minutes are over.\nDONE")?;
    Ok(())
}
