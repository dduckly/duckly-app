//! One playback in libmpv: an mpv instance, a thread that renders its frames into memory,
//! a thread that reads its events, and a thread that hands subtitle files over.
//!
//! `sub-add` waits until mpv has downloaded the file. Done on the event thread it held
//! back every event (the length, the position) for as long as dozens of addon files took
//! to download, so the length showed and seeking worked only after 20 to 30 seconds; done
//! on the caller's thread it would block the window. Files are queued instead, the picked
//! one and those in the preferred language first.

use std::collections::{HashSet, VecDeque};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;

use crate::ffi::{
    self, Api, MpvEvent, MpvEventEndFile, MpvEventProperty, MpvHandle, MpvRenderContext,
    MpvRenderParam,
};
use crate::fit::frame_size;
use crate::options::{self, Options, Subtitle};
use crate::tracks::{self, FIELD_NAMES, Fields, Track, TrackKind};
use crate::{End, Error, Event, Frame, Listener, SubtitleLook, SubtitleStyle};

/// Properties followed while playing: the id mpv reports back, the name and the format.
const OBSERVED: [(u64, &CStr, c_int); 12] = [
    (1, c"time-pos", ffi::FORMAT_DOUBLE),
    (2, c"duration", ffi::FORMAT_DOUBLE),
    (3, c"pause", ffi::FORMAT_FLAG),
    (4, c"paused-for-cache", ffi::FORMAT_FLAG),
    (5, c"volume", ffi::FORMAT_DOUBLE),
    (6, c"mute", ffi::FORMAT_FLAG),
    (7, c"dwidth", ffi::FORMAT_INT64),
    (8, c"dheight", ffi::FORMAT_INT64),
    // Any change to the track list or the selection; no value needed.
    (9, c"track-list", ffi::FORMAT_NONE),
    (10, c"seeking", ffi::FORMAT_FLAG),
    (11, c"cache-buffering-state", ffi::FORMAT_INT64),
    (12, c"cache-speed", ffi::FORMAT_INT64),
];

/// How long the event thread waits for mpv before it checks whether to stop (seconds).
const EVENT_WAIT: f64 = 0.5;

/// Most tracks read from one file; a broken file cannot make the app read forever.
const MAX_TRACKS: usize = 64;

/// A raw pointer that may cross threads. mpv's client API is thread-safe, and the render
/// context is used by one thread at a time (see `render_loop`).
struct Raw<T>(*mut T);

// Not derived: a derive would ask `T: Copy`, and the pointee is opaque.
impl<T> Clone for Raw<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Raw<T> {}

// SAFETY: see the type's comment.
unsafe impl<T> Send for Raw<T> {}
// SAFETY: see the type's comment.
unsafe impl<T> Sync for Raw<T> {}

/// A property value from a change event.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Value {
    /// Unavailable right now, or followed without a value.
    None,
    Flag(bool),
    Int(i64),
    Double(f64),
}

/// Subtitle files of the playback. They can arrive before the file is open (from the
/// engine's handle) or any time after (from the addons); mpv takes them only once it is
/// open.
#[derive(Default)]
struct Subtitles {
    /// The file is open: files go to the subtitle thread at once.
    loaded: bool,
    /// Waiting for the file to open.
    pending: Vec<Subtitle>,
    /// For the subtitle thread, in the order it adds them.
    ready: VecDeque<Subtitle>,
    /// Addresses already queued, so none is added twice.
    seen: HashSet<String>,
}

/// State shared by the player and its two threads.
struct Shared {
    api: &'static Api,
    handle: Raw<MpvHandle>,
    listener: Listener,
    stop: AtomicBool,
    /// Set by mpv's update callback, cleared by the render thread.
    wake: Mutex<bool>,
    woken: Condvar,
    /// The newest frame, until the app takes it.
    frame: Mutex<Option<Frame>>,
    /// The video's display size, `width << 32 | height`; 0 while unknown.
    video_size: AtomicU64,
    max_size: (u32, u32),
    subtitles: Mutex<Subtitles>,
    /// Wakes the subtitle thread: files are ready, or the player closes.
    subtitles_ready: Condvar,
    subtitle_lang: Option<String>,
    /// The file the user picked before playing; shown as soon as it is added.
    chosen_subtitle: Option<String>,
    /// The user picked a subtitle track (or Off): new files no longer switch it.
    chose_subtitles: AtomicBool,
    /// How frames are drawn, for the log: `OpenGL`, or `software` and why.
    renderer: Mutex<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// Wakes the render thread.
    fn wake(&self) {
        *lock(&self.wake) = true;
        self.woken.notify_all();
    }

    /// Waits until mpv has something to render; false when the player is closing.
    fn wait_for_work(&self) -> bool {
        let mut pending = lock(&self.wake);
        while !*pending && !self.stop.load(Ordering::Acquire) {
            pending = self
                .woken
                .wait(pending)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *pending = false;
        !self.stop.load(Ordering::Acquire)
    }

    fn video_size(&self) -> (u32, u32) {
        let packed = self.video_size.load(Ordering::Relaxed);
        ((packed >> 32) as u32, packed as u32)
    }

    fn set_video_size(&self, width: Option<i64>, height: Option<i64>) {
        let (old_width, old_height) = self.video_size();
        let side = |value: Option<i64>, old: u32| {
            value.map_or(old, |value| u32::try_from(value).unwrap_or(0))
        };
        let packed =
            (u64::from(side(width, old_width)) << 32) | u64::from(side(height, old_height));
        self.video_size.store(packed, Ordering::Relaxed);
    }

    fn command(&self, args: &[&str]) -> Result<(), Error> {
        command(self.api, self.handle, args)
    }

    /// Queues subtitle files for the subtitle thread, now or once the file is open. Known
    /// addresses are skipped. Never waits for mpv.
    fn queue_subtitles(&self, list: Vec<Subtitle>) {
        let mut state = lock(&self.subtitles);
        let fresh: Vec<Subtitle> = list
            .into_iter()
            .filter(|sub| state.seen.insert(sub.url.clone()))
            .collect();
        if state.loaded {
            self.enqueue(&mut state, fresh);
        } else {
            state.pending.extend(fresh);
        }
    }

    /// The file is open: the subtitles that waited for it go to the subtitle thread.
    fn file_loaded(&self) {
        let mut state = lock(&self.subtitles);
        state.loaded = true;
        let waiting = std::mem::take(&mut state.pending);
        self.enqueue(&mut state, waiting);
    }

    /// Puts files in the subtitle thread's queue: the picked one first, then those in
    /// the preferred language, then the rest in the order they came.
    fn enqueue(&self, state: &mut Subtitles, files: Vec<Subtitle>) {
        if files.is_empty() {
            return;
        }
        state.ready.extend(files);
        // A stable sort: files of the same rank keep their order.
        state.ready.make_contiguous().sort_by_key(|sub| {
            let picked = self.chosen_subtitle.as_deref() == Some(sub.url.as_str());
            let preferred = self
                .subtitle_lang
                .as_deref()
                .is_some_and(|lang| tracks::same_language(lang, &sub.lang));
            (!picked, !preferred)
        });
        self.subtitles_ready.notify_all();
    }

    /// The next file for the subtitle thread; `None` when the player closes.
    fn next_subtitle(&self) -> Option<Subtitle> {
        let mut state = lock(&self.subtitles);
        loop {
            if self.stop.load(Ordering::Acquire) {
                return None;
            }
            if let Some(file) = state.ready.pop_front() {
                return Some(file);
            }
            state = self
                .subtitles_ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Adds one subtitle file. The file picked before playing is shown at once. Without a
    /// pick, a file in the preferred language is shown when no subtitle shows yet and the
    /// user has not chosen one in the player.
    fn add_subtitle(&self, subtitle: &Subtitle) {
        let picked = self.chosen_subtitle.as_deref() == Some(subtitle.url.as_str());
        let preferred = self
            .subtitle_lang
            .as_deref()
            .is_some_and(|lang| tracks::same_language(lang, &subtitle.lang));
        let show = picked
            || (self.chosen_subtitle.is_none()
                && preferred
                && !self.chose_subtitles.load(Ordering::Relaxed)
                && self.get_string("sid").as_deref() == Some("no"));
        let flag = if show { "select" } else { "auto" };
        // A subtitle mpv refuses is skipped; the video plays on.
        let _ = self.command(&[
            "sub-add",
            &subtitle.url,
            flag,
            &subtitle.title,
            &subtitle.lang,
        ]);
    }

    fn get_string(&self, name: &str) -> Option<String> {
        let name = CString::new(name).ok()?;
        // SAFETY: the handle is alive while `Shared` is (destroyed only after both threads
        // ended, in `Player::drop`); `name` is a C string.
        let text = unsafe { (self.api.get_property_string)(self.handle.0, name.as_ptr()) };
        if text.is_null() {
            return None;
        }
        // SAFETY: not NULL: a C string owned by mpv until `mpv_free`.
        let value = unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: frees the string mpv gave out above, once.
        unsafe { (self.api.free)(text.cast::<c_void>()) };
        Some(value)
    }

    fn set_string(&self, name: &str, value: &str) -> Result<(), Error> {
        let name = c_string(name)?;
        let value = c_string(value)?;
        // SAFETY: the handle is alive (see `get_string`); both are C strings.
        let code =
            unsafe { (self.api.set_property_string)(self.handle.0, name.as_ptr(), value.as_ptr()) };
        check(self.api, code)
    }
}

/// A Rust string as a C string; NUL bytes cannot be passed and are refused.
fn c_string(text: &str) -> Result<CString, Error> {
    CString::new(text).map_err(|_| Error::Mpv("text with a NUL byte".to_owned()))
}

fn check(api: &Api, code: c_int) -> Result<(), Error> {
    if code < 0 {
        Err(Error::Mpv(api.error_text(code)))
    } else {
        Ok(())
    }
}

/// Runs an mpv command given as words.
fn command(api: &Api, handle: Raw<MpvHandle>, args: &[&str]) -> Result<(), Error> {
    let words = args
        .iter()
        .map(|arg| c_string(arg))
        .collect::<Result<Vec<_>, _>>()?;
    let mut pointers: Vec<*const c_char> = words.iter().map(|word| word.as_ptr()).collect();
    pointers.push(std::ptr::null());
    // SAFETY: the handle is alive; `pointers` is a NULL-terminated array of C strings that
    // outlive the call (`words`).
    let code = unsafe { (api.command)(handle.0, pointers.as_mut_ptr()) };
    check(api, code)
}

/// The mpv instance until it is handed to a [`Player`]; destroys it on an early return.
struct Instance {
    api: &'static Api,
    handle: Raw<MpvHandle>,
}

impl Instance {
    fn set_option(&self, name: &str, value: &str) -> Result<(), Error> {
        let name = c_string(name)?;
        let value = c_string(value)?;
        // SAFETY: the handle is alive and not initialized yet; both are C strings.
        let code =
            unsafe { (self.api.set_option_string)(self.handle.0, name.as_ptr(), value.as_ptr()) };
        check(self.api, code)
    }

    /// Hands the handle over; the caller destroys it from now on.
    fn release(self) -> Raw<MpvHandle> {
        let handle = self.handle;
        std::mem::forget(self);
        handle
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the handle came from `mpv_create`, no render context or thread uses it.
        unsafe { (self.api.terminate_destroy)(self.handle.0) };
    }
}

/// One playing video. Dropping it stops playback and frees mpv.
pub struct Player {
    shared: Arc<Shared>,
    render: Option<JoinHandle<()>>,
    events: Option<JoinHandle<()>>,
    subtitles: Option<JoinHandle<()>>,
}

impl Player {
    /// Starts playing `url`. Frames and events go to `listener` from mpv's threads; it
    /// must return quickly and never block.
    pub fn open(url: &str, options: &Options, listener: Listener) -> Result<Self, Error> {
        let api = ffi::api().map_err(Error::from)?;
        // SAFETY: takes no arguments; returns NULL or a new handle.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(Error::Mpv("mpv could not be created".to_owned()));
        }
        let instance = Instance {
            api,
            handle: Raw(handle),
        };
        for (name, value) in options::startup(options) {
            let set = instance.set_option(name, &value);
            // Only drawing for the app is essential. Other options may not exist in a
            // given libmpv build (`ytdl` needs Lua); then their feature does not either.
            if name == "vo" {
                set?;
            }
        }
        for hwdec in options::HWDEC {
            if instance.set_option("hwdec", hwdec).is_ok() {
                break;
            }
        }
        // SAFETY: the handle is alive and not initialized yet.
        check(api, unsafe { (api.initialize)(instance.handle.0) })?;
        let handle = instance.release();
        let shared = Arc::new(Shared {
            api,
            handle,
            listener,
            stop: AtomicBool::new(false),
            wake: Mutex::new(false),
            woken: Condvar::new(),
            frame: Mutex::new(None),
            video_size: AtomicU64::new(0),
            max_size: options.max_size,
            subtitles: Mutex::default(),
            subtitles_ready: Condvar::new(),
            subtitle_lang: options.subtitle_langs.first().cloned(),
            chosen_subtitle: options.chosen_subtitle.clone(),
            chose_subtitles: AtomicBool::new(false),
            renderer: Mutex::new(String::new()),
        });
        shared.queue_subtitles(options.subtitles.clone());
        let mut player = Self {
            shared: Arc::clone(&shared),
            render: None,
            events: None,
            subtitles: None,
        };
        // The render thread makes the render context itself: an OpenGL context is
        // current on one thread only. It says when it is ready, or why it is not.
        let (ready, started) = mpsc::channel();
        let renderer = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("duckly-video-render".to_owned())
            .spawn(move || render_thread(&renderer, &ready))
            .map_err(|error| Error::Thread(error.to_string()))?;
        player.render = Some(thread);
        match started.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(Error::Thread("the render thread ended".to_owned())),
        }
        for (id, name, format) in OBSERVED {
            // SAFETY: the handle is alive; `name` is a static C string.
            let code = unsafe { (api.observe_property)(handle.0, id, name.as_ptr(), format) };
            check(api, code)?;
        }
        let reader = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("duckly-video-events".to_owned())
            .spawn(move || event_loop(&reader))
            .map_err(|error| Error::Thread(error.to_string()))?;
        player.events = Some(thread);
        let adder = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("duckly-video-subtitles".to_owned())
            .spawn(move || {
                while let Some(file) = adder.next_subtitle() {
                    adder.add_subtitle(&file);
                }
            })
            .map_err(|error| Error::Thread(error.to_string()))?;
        player.subtitles = Some(thread);
        for (name, value) in &options.headers {
            if let Some(field) = options::header_field(name, value) {
                shared.command(&["change-list", "http-header-fields", "append", &field])?;
            }
        }
        shared.command(&["loadfile", url])?;
        Ok(player)
    }

    /// How frames are drawn, for the log: `OpenGL` (mpv's GPU renderer), or `software`
    /// and why OpenGL could not be used.
    pub fn renderer(&self) -> String {
        lock(&self.shared.renderer).clone()
    }

    /// The newest frame since the last call, if any.
    pub fn take_frame(&self) -> Option<Frame> {
        lock(&self.shared.frame).take()
    }

    /// Pauses or plays.
    pub fn set_pause(&self, paused: bool) -> Result<(), Error> {
        self.shared
            .set_string("pause", if paused { "yes" } else { "no" })
    }

    /// Goes to `seconds` from the start.
    pub fn seek_to(&self, seconds: f64) -> Result<(), Error> {
        let target = format!("{:.3}", seconds.max(0.0));
        self.shared.command(&["seek", &target, "absolute"])
    }

    /// Goes `seconds` forward (or back, when negative).
    pub fn seek_by(&self, seconds: f64) -> Result<(), Error> {
        let step = format!("{seconds:.3}");
        self.shared.command(&["seek", &step, "relative"])
    }

    /// Sets the volume, 0 to 100.
    pub fn set_volume(&self, volume: f64) -> Result<(), Error> {
        let volume = format!("{:.0}", volume.clamp(0.0, 100.0));
        self.shared.set_string("volume", &volume)
    }

    /// Shows subtitles this many seconds later (earlier when negative), for files that
    /// are out of step with the video.
    pub fn set_subtitle_delay(&self, seconds: f64) -> Result<(), Error> {
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        self.shared
            .set_string("sub-delay", &format!("{seconds:.3}"))
    }

    /// Plays at this speed (1.0 is normal), between a quarter and four times.
    pub fn set_speed(&self, speed: f64) -> Result<(), Error> {
        let speed = if speed.is_finite() {
            speed.clamp(0.25, 4.0)
        } else {
            1.0
        };
        self.shared.set_string("speed", &format!("{speed:.2}"))
    }

    /// Plays the sound this many seconds later (earlier when negative).
    pub fn set_audio_delay(&self, seconds: f64) -> Result<(), Error> {
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        self.shared
            .set_string("audio-delay", &format!("{seconds:.3}"))
    }

    /// Draws text subtitles this way: their size (1.0 as the file has it), where they
    /// sit (100 is the bottom edge, 0 the top) and their look.
    pub fn set_subtitle_look(&self, look: &SubtitleLook) -> Result<(), Error> {
        let scale = if look.scale.is_finite() {
            look.scale.clamp(0.3, 3.0)
        } else {
            1.0
        };
        self.shared
            .set_string("sub-scale", &format!("{scale:.2}"))?;
        self.shared
            .set_string("sub-pos", &look.position.min(150).to_string())?;
        let (color, border, back, style) = match look.style {
            SubtitleStyle::Outline => ("#FFFFFFFF", "#FF000000", "#00000000", "outline-and-shadow"),
            SubtitleStyle::Yellow => ("#FFFFE14D", "#FF000000", "#00000000", "outline-and-shadow"),
            SubtitleStyle::Boxed => ("#FFFFFFFF", "#00000000", "#B3000000", "background-box"),
        };
        self.shared.set_string("sub-color", color)?;
        self.shared.set_string("sub-border-color", border)?;
        self.shared.set_string("sub-back-color", back)?;
        // An mpv without this option keeps its own border style; the colours still apply.
        let _ = self.shared.set_string("sub-border-style", style);
        Ok(())
    }

    /// Mutes or unmutes.
    pub fn set_mute(&self, muted: bool) -> Result<(), Error> {
        self.shared
            .set_string("mute", if muted { "yes" } else { "no" })
    }

    /// Adds subtitle files while the video plays (or before it is open). Files already
    /// added are skipped; one in the preferred language is shown if none shows yet and
    /// the user has not picked one.
    pub fn add_subtitles(&self, subtitles: Vec<Subtitle>) {
        self.shared.queue_subtitles(subtitles);
    }

    /// Plays (or shows) track `id` of `kind`; `None` turns that kind off.
    pub fn select(&self, kind: TrackKind, id: Option<i64>) -> Result<(), Error> {
        if kind == TrackKind::Subtitle {
            self.shared.chose_subtitles.store(true, Ordering::Relaxed);
        }
        let value = id.map_or_else(|| "no".to_owned(), |id| id.to_string());
        self.shared.set_string(kind.property(), &value)
    }

    /// The audio and subtitle tracks of the file, as they are now.
    pub fn tracks(&self) -> Vec<Track> {
        let count = self
            .shared
            .get_string("track-list/count")
            .and_then(|count| count.parse::<usize>().ok())
            .unwrap_or(0)
            .min(MAX_TRACKS);
        (0..count)
            .filter_map(|n| {
                let [kind, id, title, lang, codec, channels, selected, external] = FIELD_NAMES
                    .map(|field| self.shared.get_string(&format!("track-list/{n}/{field}")));
                tracks::parse(Fields {
                    kind,
                    id,
                    title,
                    lang,
                    codec,
                    channels,
                    selected,
                    external,
                })
            })
            .collect()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Unload the file first, so mpv closes its video output while the render thread
        // still answers it.
        let _ = self.shared.command(&["stop"]);
        self.shared.stop.store(true, Ordering::Release);
        self.shared.wake();
        {
            // Under the lock, so the subtitle thread cannot miss the wake-up.
            let _state = lock(&self.shared.subtitles);
            self.shared.subtitles_ready.notify_all();
        }
        // SAFETY: the handle is alive until `terminate_destroy` below.
        unsafe { (self.shared.api.wakeup)(self.shared.handle.0) };
        // A `sub-add` in progress ends with the `stop` above (mpv aborts it with the file).
        for thread in [
            self.render.take(),
            self.events.take(),
            self.subtitles.take(),
        ]
        .into_iter()
        .flatten()
        {
            let _ = thread.join();
        }
        // SAFETY: all three threads have ended and the render context is freed (by the render
        // thread, or never created a thread), so nothing else uses the handle.
        unsafe { (self.shared.api.terminate_destroy)(self.shared.handle.0) };
    }
}

fn create_render_context(
    api: &Api,
    handle: Raw<MpvHandle>,
) -> Result<Raw<MpvRenderContext>, Error> {
    let mut params = [
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_API_TYPE,
            data: c"sw".as_ptr().cast_mut().cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_INVALID,
            data: std::ptr::null_mut(),
        },
    ];
    let mut context: *mut MpvRenderContext = std::ptr::null_mut();
    // SAFETY: the handle is initialized; `params` is terminated by INVALID and its data
    // outlives the call; `context` receives the new context.
    let code =
        unsafe { (api.render_context_create)(&raw mut context, handle.0, params.as_mut_ptr()) };
    check(api, code)?;
    if context.is_null() {
        return Err(Error::Mpv("mpv gave no render context".to_owned()));
    }
    Ok(Raw(context))
}

/// mpv's update callback: there may be a new frame. It must not call mpv, only wake the
/// render thread.
unsafe extern "C" fn on_update(shared: *mut c_void) {
    // SAFETY: the pointer is the `Shared` given to `mpv_render_context_set_update_callback`,
    // alive until the context is freed (after which mpv never calls this).
    if let Some(shared) = unsafe { shared.cast::<Shared>().cast_const().as_ref() } {
        shared.wake();
    }
}

/// How frames are drawn.
enum Renderer {
    /// mpv's software renderer, straight into memory.
    Software,
    /// mpv's GPU renderer into our offscreen OpenGL framebuffer, then read back.
    #[cfg(any(target_os = "macos", windows))]
    OpenGl(crate::gl::Target),
}

/// The render thread: makes the render context (OpenGL where it can, software
/// otherwise), says so through `ready`, then renders until the player closes.
fn render_thread(shared: &Arc<Shared>, ready: &mpsc::Sender<Result<(), Error>>) {
    let (context, mut renderer) = match start_renderer(shared) {
        Ok(started) => started,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    // SAFETY: the context is alive; the callback only touches `Shared`, which this thread
    // keeps alive (`shared`) until it frees the context below.
    unsafe {
        (shared.api.render_context_set_update_callback)(
            context.0,
            Some(on_update),
            Arc::as_ptr(shared).cast_mut().cast::<c_void>(),
        );
    }
    let _ = ready.send(Ok(()));
    render_loop(shared, context, &mut renderer);
    // `renderer` (and with it the OpenGL context) goes when this returns, after
    // `render_loop` freed mpv's render context, which still used it.
}

/// mpv's GPU renderer on our OpenGL context, else its software renderer.
/// `DUCKLY_SOFTWARE_VIDEO=1` forces software, to compare.
fn start_renderer(shared: &Shared) -> Result<(Raw<MpvRenderContext>, Renderer), Error> {
    #[cfg(any(target_os = "macos", windows))]
    if std::env::var_os("DUCKLY_SOFTWARE_VIDEO").is_none() {
        match opengl_renderer(shared) {
            Ok(started) => {
                *lock(&shared.renderer) = "OpenGL".to_owned();
                return Ok(started);
            }
            Err(reason) => *lock(&shared.renderer) = format!("software (OpenGL: {reason})"),
        }
    }
    let context = create_render_context(shared.api, shared.handle)?;
    let mut renderer = lock(&shared.renderer);
    if renderer.is_empty() {
        *renderer = "software".to_owned();
    }
    Ok((context, Renderer::Software))
}

#[cfg(any(target_os = "macos", windows))]
fn opengl_renderer(shared: &Shared) -> Result<(Raw<MpvRenderContext>, Renderer), String> {
    let target = crate::gl::Target::new()?;
    let mut init = ffi::MpvOpenglInitParams {
        get_proc_address: Some(crate::gl::get_proc_address),
        get_proc_address_ctx: std::ptr::null_mut(),
    };
    let mut params = [
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_API_TYPE,
            data: c"opengl".as_ptr().cast_mut().cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_OPENGL_INIT_PARAMS,
            data: (&raw mut init).cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_INVALID,
            data: std::ptr::null_mut(),
        },
    ];
    let mut context: *mut MpvRenderContext = std::ptr::null_mut();
    // SAFETY: the handle is initialized; our OpenGL context is current on this thread;
    // `params` is terminated by INVALID and its data outlives the call.
    let code = unsafe {
        (shared.api.render_context_create)(&raw mut context, shared.handle.0, params.as_mut_ptr())
    };
    if code < 0 || context.is_null() {
        // `target` goes here, on the thread its context is current on.
        return Err(shared.api.error_text(code));
    }
    // The GPU renderer takes 10-bit frames from the hardware decoder as they are; only
    // the software renderer needed them as 8-bit.
    let _ = shared.set_string("hwdec-image-format", "no");
    Ok((Raw(context), Renderer::OpenGl(target)))
}

/// Renders every new frame and hands it out, until the player closes; then frees the
/// render context. Only this thread calls the render functions.
fn render_loop(shared: &Shared, context: Raw<MpvRenderContext>, renderer: &mut Renderer) {
    while shared.wait_for_work() {
        // SAFETY: the context is alive (freed below, after the loop).
        let flags = unsafe { (shared.api.render_context_update)(context.0) };
        if flags & ffi::RENDER_UPDATE_FRAME == 0 {
            continue;
        }
        let (width, height) = frame_size(shared.video_size(), shared.max_size);
        let frame = match renderer {
            Renderer::Software => render_software(shared, context, width, height),
            #[cfg(any(target_os = "macos", windows))]
            Renderer::OpenGl(target) => render_opengl(shared, context, target, width, height),
        };
        if let Some(frame) = frame {
            *lock(&shared.frame) = Some(frame);
            (shared.listener)(Event::Frame);
        }
    }
    // SAFETY: the context is alive and no other thread uses it; freed once (with the
    // OpenGL context, if any, still current).
    unsafe { (shared.api.render_context_free)(context.0) };
}

fn render_software(
    shared: &Shared,
    context: Raw<MpvRenderContext>,
    width: u32,
    height: u32,
) -> Option<Frame> {
    let mut size = [c_int::try_from(width).ok()?, c_int::try_from(height).ok()?];
    let mut stride = usize::try_from(width).ok()?.checked_mul(4)?;
    let mut pixels = vec![0_u8; stride.checked_mul(usize::try_from(height).ok()?)?];
    let mut params = [
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_SW_SIZE,
            data: size.as_mut_ptr().cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_SW_FORMAT,
            // Blue, green, red, padding: the byte order GPUI's images use.
            data: c"bgr0".as_ptr().cast_mut().cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_SW_STRIDE,
            data: (&raw mut stride).cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_SW_POINTER,
            data: pixels.as_mut_ptr().cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_INVALID,
            data: std::ptr::null_mut(),
        },
    ];
    // SAFETY: the context is alive; `params` is terminated by INVALID; `pixels` holds
    // `stride * height` bytes and every value outlives the call.
    let code = unsafe { (shared.api.render_context_render)(context.0, params.as_mut_ptr()) };
    if code < 0 {
        return None;
    }
    Some(opaque(width, height, pixels))
}

#[cfg(any(target_os = "macos", windows))]
fn render_opengl(
    shared: &Shared,
    context: Raw<MpvRenderContext>,
    target: &mut crate::gl::Target,
    width: u32,
    height: u32,
) -> Option<Frame> {
    target.pump();
    let mut fbo = ffi::MpvOpenglFbo {
        fbo: target.framebuffer(width, height)?,
        w: c_int::try_from(width).ok()?,
        h: c_int::try_from(height).ok()?,
        internal_format: crate::gl::Target::internal_format(),
    };
    // Not flipped: mpv draws into a framebuffer with its first row at the top of the
    // picture, and that row is also the first that glReadPixels returns.
    let mut flip: c_int = 0;
    let mut params = [
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_OPENGL_FBO,
            data: (&raw mut fbo).cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_FLIP_Y,
            data: (&raw mut flip).cast::<c_void>(),
        },
        MpvRenderParam {
            kind: ffi::RENDER_PARAM_INVALID,
            data: std::ptr::null_mut(),
        },
    ];
    // SAFETY: the context is alive and our OpenGL context is current on this thread;
    // `params` is terminated by INVALID and every value outlives the call.
    let code = unsafe { (shared.api.render_context_render)(context.0, params.as_mut_ptr()) };
    if code < 0 {
        return None;
    }
    Some(opaque(width, height, target.read()?))
}

/// A frame with every alpha byte at 255 (mpv leaves it undefined or 0).
fn opaque(width: u32, height: u32, mut bgra: Vec<u8>) -> Frame {
    for alpha in bgra.iter_mut().skip(3).step_by(4) {
        *alpha = u8::MAX;
    }
    Frame {
        width,
        height,
        bgra,
    }
}

/// Reads mpv's events and turns them into [`Event`]s, until the player closes.
fn event_loop(shared: &Shared) {
    let mut width = None;
    let mut height = None;
    while !shared.stop.load(Ordering::Acquire) {
        // SAFETY: the handle is alive while this thread runs; only this thread waits.
        let event = unsafe { (shared.api.wait_event)(shared.handle.0, EVENT_WAIT) };
        // SAFETY: NULL or an event valid until the next `wait_event` on this handle.
        let Some(event) = (unsafe { event.as_ref() }) else {
            continue;
        };
        match event.event_id {
            ffi::EVENT_SHUTDOWN => break,
            ffi::EVENT_PROPERTY_CHANGE => {
                // SAFETY: a property-change event carries an `mpv_event_property`.
                let value = unsafe { property(event) };
                match (event.reply_userdata, value) {
                    (7, Value::Int(value)) => {
                        width = Some(value);
                        shared.set_video_size(width, height);
                    }
                    (8, Value::Int(value)) => {
                        height = Some(value);
                        shared.set_video_size(width, height);
                    }
                    (id, value) => {
                        if let Some(event) = observed(id, value) {
                            (shared.listener)(event);
                        }
                    }
                }
            }
            ffi::EVENT_FILE_LOADED => {
                shared.file_loaded();
                (shared.listener)(Event::Loaded);
            }
            ffi::EVENT_END_FILE => {
                // SAFETY: an end-file event carries an `mpv_event_end_file` (or NULL).
                let end = unsafe { event.data.cast::<MpvEventEndFile>().as_ref() };
                if let Some(end) = end.and_then(|end| ended(shared.api, end.reason, end.error)) {
                    (shared.listener)(Event::Ended(end));
                }
            }
            _ => {}
        }
    }
}

/// The value in a property-change event.
///
/// # Safety
///
/// `event` must be a property-change event from `mpv_wait_event`, still valid.
unsafe fn property(event: &MpvEvent) -> Value {
    // SAFETY: the caller promises a property event, whose data is NULL or a property.
    let Some(property) = (unsafe { event.data.cast::<MpvEventProperty>().as_ref() }) else {
        return Value::None;
    };
    if property.data.is_null() {
        return Value::None;
    }
    // SAFETY: for each format mpv's data points to a value of that C type.
    unsafe {
        match property.format {
            ffi::FORMAT_FLAG => Value::Flag(*property.data.cast::<c_int>() != 0),
            ffi::FORMAT_INT64 => Value::Int(*property.data.cast::<i64>()),
            ffi::FORMAT_DOUBLE => Value::Double(*property.data.cast::<f64>()),
            _ => Value::None,
        }
    }
}

/// The event for a followed property's new value.
fn observed(id: u64, value: Value) -> Option<Event> {
    match (id, value) {
        (1, Value::Double(seconds)) => Some(Event::Position(seconds)),
        (2, Value::Double(seconds)) => Some(Event::Duration(seconds)),
        (3, Value::Flag(paused)) => Some(Event::Pause(paused)),
        (4, Value::Flag(waiting)) => Some(Event::Buffering(waiting)),
        (5, Value::Double(volume)) => Some(Event::Volume(volume)),
        (6, Value::Flag(muted)) => Some(Event::Mute(muted)),
        (9, _) => Some(Event::TracksChanged),
        (10, Value::Flag(seeking)) => Some(Event::Seeking(seeking)),
        (11, Value::Int(percent)) => Some(Event::CacheFill(percent.clamp(0, 100) as u8)),
        (12, Value::Int(speed)) => Some(Event::Speed(u64::try_from(speed).unwrap_or(0))),
        _ => None,
    }
}

/// How a file ended; `None` when mpv follows a redirect and plays on.
fn ended(api: &Api, reason: c_int, error: c_int) -> Option<End> {
    match reason {
        ffi::END_FILE_EOF => Some(End::Finished),
        ffi::END_FILE_ERROR => Some(End::Failed(api.error_text(error))),
        ffi::END_FILE_REDIRECT => None,
        _ => Some(End::Stopped),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn followed_properties_become_events() {
        assert_eq!(
            observed(1, Value::Double(12.5)),
            Some(Event::Position(12.5))
        );
        assert_eq!(observed(3, Value::Flag(true)), Some(Event::Pause(true)));
        assert_eq!(
            observed(4, Value::Flag(false)),
            Some(Event::Buffering(false))
        );
        assert_eq!(observed(9, Value::None), Some(Event::TracksChanged));
        assert_eq!(observed(10, Value::Flag(true)), Some(Event::Seeking(true)));
        assert_eq!(observed(11, Value::Int(140)), Some(Event::CacheFill(100)));
        assert_eq!(observed(12, Value::Int(-1)), Some(Event::Speed(0)));
        // Unavailable values (before a file is open) say nothing.
        assert_eq!(observed(1, Value::None), None);
        assert_eq!(observed(42, Value::Flag(true)), None);
    }

    #[test]
    fn every_followed_id_is_unique() {
        let mut ids: Vec<u64> = OBSERVED.iter().map(|(id, _, _)| *id).collect();
        ids.dedup();
        assert_eq!(ids.len(), OBSERVED.len());
    }
}
