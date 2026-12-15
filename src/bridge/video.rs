//! The built-in player (decision 012): plays a prepared stream in libmpv through the
//! `duckly-video` crate, tells the UI what changed and reports progress to the engine.
//!
//! mpv's threads hand events to a listener here. The listener keeps only the newest value
//! of each kind in an [`Inbox`] and bumps a watch channel; the root wakes up, takes the
//! inbox and the newest frame ([`VideoSession::drain`]) and passes them to the player
//! screen. Progress goes the way of mpv's (decision 008): the same `Tracker` turns it
//! into `PlayerReport`s on the engine's runtime.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use duckly::EngineHandle;
use duckly::model::{ProviderId, SubtitleCandidate};
use duckly::protocol::PlayHandle;
use duckly_video::{End, Event, KeepAwake, Options, Player, Subtitle};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};

use super::mpv::{MpvEvent, Tracker};
use super::player::{check_scheme, target_link};
use crate::action::{PickedSubtitle, SubtitleStyle, VideoAction};
use crate::screens::player::{Ending, Msg, Track, TrackKind};
use crate::settings::AppSettings;

pub use duckly_video::Frame as VideoFrame;

/// Frames are rendered at most this big; the window scales them (decision 012).
const MAX_FRAME: (u32, u32) = (1920, 1080);

/// What the system may show for why it does not sleep.
const AWAKE_REASON: &str = "Duckly is playing a video";

/// Whether the built-in player can run here (libmpv is installed). Loads libmpv on the
/// first call.
pub fn available() -> Result<(), String> {
    duckly_video::available().map_err(|error| error.to_string())
}

/// What changed since the UI last looked: only the newest value of each kind.
#[derive(Debug, Default)]
struct Inbox {
    position: Option<f64>,
    duration: Option<f64>,
    paused: Option<bool>,
    buffering: Option<bool>,
    seeking: Option<bool>,
    cache_fill: Option<u8>,
    speed: Option<u64>,
    volume: Option<f64>,
    muted: Option<bool>,
    tracks: bool,
    frame: bool,
    ending: Option<Ending>,
}

impl Inbox {
    /// Notes one event.
    fn note(&mut self, event: &Event) {
        match event {
            Event::Frame => self.frame = true,
            Event::Loaded | Event::TracksChanged => self.tracks = true,
            Event::Position(seconds) => self.position = Some(*seconds),
            Event::Duration(seconds) => self.duration = Some(*seconds),
            Event::Pause(paused) => self.paused = Some(*paused),
            Event::Buffering(waiting) => self.buffering = Some(*waiting),
            Event::Seeking(seeking) => self.seeking = Some(*seeking),
            Event::CacheFill(percent) => self.cache_fill = Some(*percent),
            Event::Speed(bytes) => self.speed = Some(*bytes),
            Event::Volume(volume) => self.volume = Some(*volume),
            Event::Mute(muted) => self.muted = Some(*muted),
            Event::Ended(End::Finished) => self.ending = Some(Ending::Finished),
            Event::Ended(End::Failed(reason)) => {
                self.ending = Some(Ending::Failed(reason.clone()));
            }
            // Stopped by the app itself (the screen is closing).
            Event::Ended(End::Stopped) => {}
        }
    }

    /// The messages for the screen, oldest kind of news first; empties the inbox except
    /// for the frame flag, which `drain` reads.
    fn messages(&mut self) -> Vec<Msg> {
        let mut msgs = Vec::new();
        msgs.extend(self.duration.take().map(Msg::Duration));
        msgs.extend(self.position.take().map(Msg::Position));
        msgs.extend(self.paused.take().map(Msg::Paused));
        msgs.extend(self.buffering.take().map(Msg::Buffering));
        msgs.extend(self.seeking.take().map(Msg::Seeking));
        msgs.extend(self.cache_fill.take().map(Msg::CacheFill));
        msgs.extend(self.speed.take().map(Msg::Speed));
        msgs.extend(self.volume.take().map(Msg::Volume));
        msgs.extend(self.muted.take().map(Msg::Muted));
        msgs.extend(self.ending.take().map(Msg::Ended));
        msgs
    }
}

/// The progress news in an event, for the `Tracker`.
fn progress(event: &Event) -> Option<MpvEvent> {
    match event {
        Event::Position(seconds) => Some(MpvEvent::Position(*seconds)),
        Event::Duration(seconds) => Some(MpvEvent::Duration(*seconds)),
        Event::Pause(paused) => Some(MpvEvent::Pause(*paused)),
        Event::Ended(End::Finished) => Some(MpvEvent::EndFile(true)),
        // Closed or failed before the end: the position is kept, nothing is marked
        // watched, and a torrent stops being served (engine decision 046).
        Event::Ended(End::Stopped | End::Failed(_)) => Some(MpvEvent::EndFile(false)),
        _ => None,
    }
}

fn track(track: duckly_video::Track) -> Track {
    Track {
        id: track.id,
        kind: match track.kind {
            duckly_video::TrackKind::Audio => TrackKind::Audio,
            duckly_video::TrackKind::Subtitle => TrackKind::Subtitle,
        },
        title: track.title,
        lang: track.lang,
        codec: track.codec,
        channels: track.channels,
        selected: track.selected,
        external: track.external,
    }
}

/// The user's languages, best first.
#[derive(Debug, Clone, Default)]
pub struct Langs {
    /// Audio languages.
    pub audio: Vec<String>,
    /// Subtitle languages.
    pub subtitles: Vec<String>,
}

/// Subtitles as the player takes them, named after the addon they come from. Only http
/// and https files are handed over.
fn subtitles(found: &[SubtitleCandidate], names: &BTreeMap<ProviderId, String>) -> Vec<Subtitle> {
    found
        .iter()
        .filter(|sub| check_scheme(&sub.url).is_ok())
        .map(|sub| Subtitle {
            url: sub.url.as_str().to_owned(),
            title: sub
                .provider
                .as_ref()
                .and_then(|provider| names.get(provider))
                .cloned()
                .unwrap_or_default(),
            lang: sub.lang.as_str().to_owned(),
        })
        .collect()
}

/// The options for one playback: the engine's handle plus the app's settings and the
/// user's languages.
fn options(
    handle: &PlayHandle,
    settings: &AppSettings,
    langs: Langs,
    names: &BTreeMap<ProviderId, String>,
    headers: Vec<(String, String)>,
    picked: Option<PickedSubtitle>,
) -> Options {
    let scale = f64::from(settings.subtitle_size.scale());
    // The picked file goes first, so it is there even when the handle does not list it.
    let picked = picked.filter(|sub| check_scheme(&sub.url).is_ok());
    let chosen_subtitle = picked.as_ref().map(|sub| sub.url.as_str().to_owned());
    let mut files: Vec<Subtitle> = picked
        .into_iter()
        .map(|sub| Subtitle {
            url: sub.url.as_str().to_owned(),
            title: sub.title,
            lang: sub.lang,
        })
        .collect();
    files.extend(subtitles(&handle.subtitles, names));
    Options {
        title: (!handle.title.is_empty()).then(|| handle.title.clone()),
        headers,
        subtitles: files,
        chosen_subtitle,
        start: handle.start_at.map(|start| start.as_secs_f64()),
        sub_scale: ((scale - 1.0).abs() > 1e-6).then_some(scale),
        audio_langs: langs.audio,
        subtitle_langs: langs.subtitles,
        max_size: MAX_FRAME,
        volume: None,
        log_file: mpv_log_file(),
    }
}

/// `DUCKLY_MPV_LOG=/path/file.log`: mpv's detailed log, for finding out why audio or
/// video fails. Debug builds only: the log names the stream's address, which release
/// builds never write down.
fn mpv_log_file() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("DUCKLY_MPV_LOG")
        .ok()
        .filter(|path| !path.trim().is_empty())
}

/// A video playing in the built-in player. Dropping it stops playback; mpv is shut down
/// on a background thread so the window never waits for it.
pub struct VideoSession {
    player: Option<Player>,
    inbox: Arc<Mutex<Inbox>>,
    /// The subtitle size Settings started mpv with; the player's own size goes on top.
    sub_scale: f64,
    /// Keeps the computer from sleeping or locking while the video plays (not while
    /// it is paused or over).
    awake: Mutex<Option<KeepAwake>>,
}

/// Wakes the UI when the session has news. Ends when the session is dropped.
pub struct VideoFeed {
    rx: watch::Receiver<u64>,
}

impl VideoFeed {
    /// Waits for news; false once the player is gone.
    pub async fn next(&mut self) -> bool {
        self.rx.changed().await.is_ok()
    }
}

/// Starts playing a prepared stream. `runtime` runs the progress reporter.
pub fn open(
    runtime: &Handle,
    engine: EngineHandle,
    handle: &PlayHandle,
    settings: &AppSettings,
    langs: Langs,
    names: &BTreeMap<ProviderId, String>,
    picked: Option<PickedSubtitle>,
) -> Result<(VideoSession, VideoFeed), String> {
    let (url, headers) = target_link(&handle.target)?;
    check_scheme(url)?;
    let options = options(handle, settings, langs, names, headers.to_vec(), picked);
    let inbox = Arc::new(Mutex::new(Inbox::default()));
    let (notify, rx) = watch::channel(0_u64);
    let (reports, events) = mpsc::unbounded_channel();
    let listener = {
        let inbox = Arc::clone(&inbox);
        Arc::new(move |event: Event| {
            if let Some(news) = progress(&event) {
                // The reporter is gone only when the engine stopped; nothing to do then.
                let _ = reports.send(news);
            }
            inbox
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .note(&event);
            notify.send_modify(|count| *count = count.wrapping_add(1));
        })
    };
    // The stream address can hold a token: it is never logged (spec 10).
    let player =
        Player::open(url.as_str(), &options, listener).map_err(|error| error.to_string())?;
    tracing::info!(renderer = %player.renderer(), "playing in the built-in player");
    runtime.spawn(report(events, engine));
    Ok((
        VideoSession {
            player: Some(player),
            inbox,
            sub_scale: options.sub_scale.unwrap_or(1.0),
            awake: Mutex::new(KeepAwake::new(AWAKE_REASON)),
        },
        VideoFeed { rx },
    ))
}

/// Sends progress to the engine until the player is gone (its listener, holding the
/// sender, is dropped with it).
async fn report(mut events: mpsc::UnboundedReceiver<MpvEvent>, engine: EngineHandle) {
    let mut tracker = Tracker::default();
    while let Some(event) = events.recv().await {
        for report in tracker.on(event) {
            if engine.report(report).await.is_err() {
                return;
            }
        }
    }
    for report in tracker.closed() {
        if engine.report(report).await.is_err() {
            break;
        }
    }
}

impl VideoSession {
    /// The news since the last call, and the newest frame if there is one.
    pub fn drain(&self) -> (Vec<Msg>, Option<VideoFrame>) {
        let (mut msgs, tracks, frame) = {
            let mut inbox = self.inbox.lock().unwrap_or_else(PoisonError::into_inner);
            let tracks = std::mem::take(&mut inbox.tracks);
            let frame = std::mem::take(&mut inbox.frame);
            (inbox.messages(), tracks, frame)
        };
        self.follow_pause(&msgs);
        let Some(player) = &self.player else {
            return (msgs, None);
        };
        if tracks {
            msgs.push(Msg::Tracks(
                player.tracks().into_iter().map(track).collect(),
            ));
        }
        let frame = if frame { player.take_frame() } else { None };
        (msgs, frame)
    }

    /// Asks the system to stay awake while the video plays, and lets it sleep again
    /// when it is paused or over.
    fn follow_pause(&self, msgs: &[Msg]) {
        let playing = msgs.iter().rev().find_map(|msg| match msg {
            Msg::Paused(paused) => Some(!paused),
            Msg::Ended(_) => Some(false),
            _ => None,
        });
        let Some(playing) = playing else {
            return;
        };
        let mut awake = self.awake.lock().unwrap_or_else(PoisonError::into_inner);
        if !playing {
            *awake = None;
        } else if awake.is_none() {
            *awake = KeepAwake::new(AWAKE_REASON);
        }
    }

    /// Adds subtitles the addons found while the video plays. Ones already added (by
    /// address) are skipped by the player.
    pub fn add_subtitles(&self, found: &[SubtitleCandidate], names: &BTreeMap<ProviderId, String>) {
        if let Some(player) = &self.player {
            player.add_subtitles(subtitles(found, names));
        }
    }

    /// Carries out what the player screen asked for.
    pub fn control(&self, action: &VideoAction) -> Result<(), String> {
        let Some(player) = &self.player else {
            return Ok(());
        };
        let done = match action {
            VideoAction::SetPause(paused) => player.set_pause(*paused),
            VideoAction::SeekTo(millis) => player.seek_to(*millis as f64 / 1000.0),
            VideoAction::SetVolume(volume) => player.set_volume(f64::from(*volume)),
            VideoAction::SetMute(muted) => player.set_mute(*muted),
            VideoAction::SetSubtitleDelay(millis) => {
                player.set_subtitle_delay(*millis as f64 / 1000.0)
            }
            VideoAction::SetAudioDelay(millis) => player.set_audio_delay(*millis as f64 / 1000.0),
            VideoAction::SetSpeed(percent) => player.set_speed(f64::from(*percent) / 100.0),
            VideoAction::SetSubtitleLook(look) => {
                player.set_subtitle_look(&duckly_video::SubtitleLook {
                    // On top of the size from Settings, which mpv started with.
                    scale: self.sub_scale * f64::from(look.scale) / 100.0,
                    position: u32::from(look.position),
                    style: match look.style {
                        SubtitleStyle::Outline => duckly_video::SubtitleStyle::Outline,
                        SubtitleStyle::Yellow => duckly_video::SubtitleStyle::Yellow,
                        SubtitleStyle::Boxed => duckly_video::SubtitleStyle::Boxed,
                    },
                })
            }
            VideoAction::Select { kind, id } => {
                let kind = match kind {
                    TrackKind::Audio => duckly_video::TrackKind::Audio,
                    TrackKind::Subtitle => duckly_video::TrackKind::Subtitle,
                };
                player.select(kind, *id)
            }
        };
        done.map_err(|error| error.to_string())
    }
}

impl Drop for VideoSession {
    fn drop(&mut self) {
        let Some(player) = self.player.take() else {
            return;
        };
        // Stopping mpv waits for its threads; do it off the UI thread. If no thread can
        // be started, the closure (and the player) is dropped here instead.
        let _ = std::thread::Builder::new()
            .name("duckly-video-close".to_owned())
            .spawn(move || drop(player));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_news_of_each_kind_reaches_the_screen() {
        let mut inbox = Inbox::default();
        inbox.note(&Event::Position(1.0));
        inbox.note(&Event::Position(2.0));
        inbox.note(&Event::Duration(100.0));
        inbox.note(&Event::Pause(true));
        inbox.note(&Event::Frame);
        inbox.note(&Event::Ended(End::Stopped));
        assert_eq!(
            inbox.messages(),
            vec![Msg::Duration(100.0), Msg::Position(2.0), Msg::Paused(true)]
        );
        assert!(inbox.frame);
        assert!(inbox.messages().is_empty());
    }

    #[test]
    fn a_failure_is_shown_and_tracks_are_asked_for_once_loaded() {
        let mut inbox = Inbox::default();
        inbox.note(&Event::Loaded);
        inbox.note(&Event::Ended(End::Failed("loading failed".to_owned())));
        assert!(inbox.tracks);
        assert_eq!(
            inbox.messages(),
            vec![Msg::Ended(Ending::Failed("loading failed".to_owned()))]
        );
    }

    #[test]
    fn progress_follows_the_external_mpv_rules() {
        assert_eq!(
            progress(&Event::Position(3.0)),
            Some(MpvEvent::Position(3.0))
        );
        assert_eq!(
            progress(&Event::Ended(End::Finished)),
            Some(MpvEvent::EndFile(true))
        );
        assert_eq!(
            progress(&Event::Ended(End::Failed(String::new()))),
            Some(MpvEvent::EndFile(false))
        );
        assert_eq!(progress(&Event::Frame), None);
        assert_eq!(progress(&Event::Volume(50.0)), None);
    }
}
