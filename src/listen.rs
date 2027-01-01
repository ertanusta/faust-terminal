//! Hears through the microphone with the speech recognition built into macOS.
//!
//! Recognition runs on this Mac only; if the language is not available offline, it does not start.
use objc2_core_foundation::{CFBoolean, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use crate::voice::{Loudness, Script};
use block2::RcBlock;
use objc2::{rc::Retained, runtime::{AnyClass, Bool}, AnyThread};
use objc2_avf_audio::{AVAudioApplication, AVAudioEngine, AVAudioPCMBuffer, AVAudioTime};
use objc2_foundation::{NSArray, NSError, NSLocale, NSString};
use objc2_speech::{
    SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionRequest, SFSpeechRecognitionResult, SFSpeechRecognitionTask,
    SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus,
};
use std::{cell::RefCell, ptr::NonNull, rc::Rc, sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex}, time::Instant};

/// A recognition is renewed in silence after this long; it would otherwise keep growing.
const RENEW_MS: u64 = 50_000;
/// Wait before trying again after an error.
const RETRY_MS: u64 = 500;

/// Words the recognizer should expect.
const HINTS: [&str; 7] = ["Hey Asistan", "Hey Claude", "Claude", "commit", "push", "deploy", "branch"];

/// What the recognizer reported for the current request. Written and read on the main thread.
#[derive(Default)]
struct Report { round: u64, script: Script, over: bool }

/// The request the microphone is feeding. The audio thread appends, the main thread replaces it.
struct Feed(Mutex<Option<Retained<SFSpeechAudioBufferRecognitionRequest>>>);
// Apple allows appending audio from any thread; the mutex keeps the replacing apart from it.
unsafe impl Send for Feed {}
unsafe impl Sync for Feed {}

pub struct Listener {
    engine: Retained<AVAudioEngine>,
    recognizer: Retained<SFSpeechRecognizer>,
    task: Option<Retained<SFSpeechRecognitionTask>>,
    feed: Arc<Feed>,
    report: Rc<RefCell<Report>>,
    start: Instant,
    round_since: u64,
    /// The loudest sound since it was last read, as written by `level`.
    level: Arc<AtomicU32>,
    loudness: Loudness,
    measured: Instant,
}

/// The loudness of a piece of sound in hundredths of dB above -120, so that it fits an atomic number.
fn level(buffer: &AVAudioPCMBuffer) -> u32 {
    let (samples, n) = unsafe { (buffer.floatChannelData(), buffer.frameLength() as usize) };
    if samples.is_null() || n == 0 { return 0 }
    // The first channel, `frameLength` samples long.
    let samples = unsafe { std::slice::from_raw_parts((*samples).as_ptr(), n) };
    let power = samples.iter().map(|s| s * s).sum::<f32>() / n as f32;
    ((10.0 * power.max(1e-12).log10() + 120.0) * 100.0) as u32
}

pub fn recognizer(language: &str) -> anyhow::Result<Retained<SFSpeechRecognizer>> {
    let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(language));
    let found = unsafe { SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale) }
        .ok_or_else(|| anyhow::anyhow!("macOS does not recognize speech in {language}"))?;
    anyhow::ensure!(unsafe { found.supportsOnDeviceRecognition() }, "speech recognition for {language} is not installed on this Mac");
    Ok(found)
}

/// Settings shared by everything that is recognized.
pub fn prepare(request: &SFSpeechRecognitionRequest) {
    let hints = HINTS.map(NSString::from_str);
    unsafe {
        request.setRequiresOnDeviceRecognition(true);
        request.setShouldReportPartialResults(true);
        request.setContextualStrings(&NSArray::from_retained_slice(&hints));
    }
}

/// Asks for speech recognition, then for the microphone. `done` may be called on another thread.
pub fn ask_permission(done: impl Fn(bool) + Clone + 'static) {
    let block = RcBlock::new(move |status: SFSpeechRecognizerAuthorizationStatus| {
        if status != SFSpeechRecognizerAuthorizationStatus::Authorized { return done(false) }
        // Before macOS 14 the microphone is asked for when the engine starts.
        if AnyClass::get(c"AVAudioApplication").is_none() { return done(true) }
        let done = done.clone();
        let block = RcBlock::new(move |granted: Bool| done(granted.as_bool()));
        unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block) }
    });
    unsafe { SFSpeechRecognizer::requestAuthorization(&block) }
}

pub fn read(result: &SFSpeechRecognitionResult, script: &mut Script) {
    let best = unsafe { result.bestTranscription() };
    // Words get their times only when the recognizer is done with a part.
    let closed = unsafe { best.segments() }.lastObject().is_some_and(|s| unsafe { s.timestamp() } > 0.0 || unsafe { result.isFinal() });
    script.report(&unsafe { best.formattedString() }.to_string(), closed);
}

impl Listener {
    /// Call on the main thread, after permission is given.
    pub fn start(language: &str) -> anyhow::Result<Listener> {
        let recognizer = recognizer(language)?;
        let engine = unsafe { AVAudioEngine::new() };
        let feed = Arc::new(Feed(Mutex::new(None)));
        let input = unsafe { engine.inputNode() };
        let format = unsafe { input.outputFormatForBus(0) };
        // Without a microphone the format is empty, and installing the tap would crash the app.
        anyhow::ensure!(unsafe { format.sampleRate() } > 0.0 && unsafe { format.channelCount() } > 0, "no microphone");
        let to = feed.clone();
        let loudest = Arc::new(AtomicU32::new(0));
        let measure = loudest.clone();
        let tap = RcBlock::new(move |buffer: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
            measure.fetch_max(level(unsafe { buffer.as_ref() }), Ordering::Relaxed);
            if let Some(request) = &*to.0.lock().unwrap() { unsafe { request.appendAudioPCMBuffer(buffer.as_ref()) } }
        });
        unsafe { input.installTapOnBus_bufferSize_format_block(0, 2048, Some(&format), RcBlock::as_ptr(&tap)) };
        let mut listener = Listener {
            engine, recognizer, task: None, feed, report: Rc::default(), start: Instant::now(), round_since: 0,
            level: loudest, loudness: Loudness::default(), measured: Instant::now(),
        };
        listener.renew();
        unsafe { listener.engine.prepare() };
        unsafe { listener.engine.startAndReturnError() }.map_err(|e| anyhow::anyhow!("the microphone did not start: {e}"))?;
        Ok(listener)
    }

    /// Forgets what was heard and begins a new recognition.
    pub fn renew(&mut self) { self.recognize(Script::default()) }

    /// `script`: what was heard so far and is to be continued.
    fn recognize(&mut self, script: Script) {
        let now = self.now();
        if let Some(task) = self.task.take() { unsafe { task.cancel() } }
        let request = unsafe { SFSpeechAudioBufferRecognitionRequest::new() };
        prepare(&request);
        let round = self.report.borrow().round + 1;
        *self.report.borrow_mut() = Report { round, script, over: false };
        let report = self.report.clone();
        // The recognizer calls back on the main queue.
        let block = RcBlock::new(move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
            let mut report = report.borrow_mut();
            // A canceled request still reports its end.
            if report.round != round { return }
            if let Some(result) = unsafe { result.as_ref() } {
                read(result, &mut report.script);
                report.over |= unsafe { result.isFinal() };
            }
            report.over |= !error.is_null();
        });
        self.task = Some(unsafe { self.recognizer.recognitionTaskWithRequest_resultHandler(&request, &block) });
        *self.feed.0.lock().unwrap() = Some(request);
        self.round_since = now;
    }

    /// Plugging in headphones, for one, stops the microphone; then a new listener is needed.
    pub fn alive(&self) -> bool { unsafe { self.engine.isRunning() } }

    /// Milliseconds since listening began; never 0.
    pub fn now(&self) -> u64 { self.start.elapsed().as_millis() as u64 + 1 }

    /// Whether a voice was picked up since the last call.
    pub fn voice(&mut self) -> bool {
        let level = self.level.swap(0, Ordering::Relaxed);
        // No sound has arrived since.
        if level == 0 { return false }
        let secs = self.measured.elapsed().as_secs_f32();
        self.measured = Instant::now();
        self.loudness.is_voice(level as f32 / 100.0 - 120.0, secs)
    }

    /// What has been said since the last renewal. Call a few times a second.
    pub fn text(&mut self) -> String {
        let (text, over) = { let r = self.report.borrow(); (r.script.text(), r.over) };
        let age = self.now() - self.round_since;
        if text.is_empty() && (age > RENEW_MS || (over && age > RETRY_MS)) { self.renew() }
        // It may stop in the middle of a sentence, too; the rest would not be heard.
        else if over && age > RETRY_MS {
            let mut script = std::mem::take(&mut self.report.borrow_mut().script);
            script.close();
            self.recognize(script);
        }
        text
    }
}

/// The screen is locked, or another user is at the Mac. Faust must not listen then: anyone in the room
/// could give Claude Code orders.
pub fn locked() -> bool {
    let Some(session) = CGSessionCopyCurrentDictionary() else { return true };
    // The keys are strings.
    let session = unsafe { session.cast_unchecked::<CFString, CFType>() };
    let flag = |key: &'static str| session.get(&CFString::from_static_str(key)).and_then(|v| v.downcast::<CFBoolean>().ok()).map(|b| b.as_bool());
    flag("CGSSessionScreenIsLocked") == Some(true) || flag("kCGSSessionOnConsoleKey") == Some(false)
}

impl Drop for Listener {
    fn drop(&mut self) {
        *self.feed.0.lock().unwrap() = None;
        if let Some(task) = self.task.take() { unsafe { task.cancel() } }
        unsafe {
            self.engine.inputNode().removeTapOnBus(0);
            self.engine.stop();
        }
    }
}
