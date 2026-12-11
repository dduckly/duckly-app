//! The built-in player screen (decision 012): what it shows and what input asks for.
//! Pure: the player's news arrives as `Msg`s from the bridge (through the root), and the
//! user's input returns `Action`s for the root to carry out.

use crate::action::{Action, SubtitleLook, SubtitleStyle, VideoAction};
use crate::languages::language;

/// Arrow keys and the ±10 buttons move this far (seconds).
pub const SEEK_STEP: f64 = 10.0;

/// Up and down change the volume this much (of 100).
pub const VOLUME_STEP: f64 = 5.0;

/// What a track carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    /// Sound.
    Audio,
    /// Subtitles.
    Subtitle,
}

/// An audio or subtitle track of the playing video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// The player's id, unique per kind.
    pub id: i64,
    /// Audio or subtitles.
    pub kind: TrackKind,
    /// Its title, if the file names it.
    pub title: Option<String>,
    /// Its language tag (`eng`, `en`).
    pub lang: Option<String>,
    /// Codec name (`eac3`, `subrip`).
    pub codec: Option<String>,
    /// Audio channels.
    pub channels: Option<u32>,
    /// Plays (or shows) now.
    pub selected: bool,
    /// From an addon, not inside the file.
    pub external: bool,
}

/// How a playback ended, as far as the screen cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// Played to the end.
    Finished,
    /// The player could not play it; its reason.
    Failed(String),
}

/// News from the player and input from the user.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Position in seconds.
    Position(f64),
    /// Length in seconds.
    Duration(f64),
    /// Paused or playing.
    Paused(bool),
    /// Waiting for the network.
    Buffering(bool),
    /// Looking for a new position after a seek.
    Seeking(bool),
    /// While buffering: how full the cache is, 0 to 100.
    CacheFill(u8),
    /// How fast the video arrives, in bytes per second.
    Speed(u64),
    /// The torrent being played, from the engine's downloads list: how it fetches.
    Torrent(TorrentState),
    /// Volume, 0 to 100.
    Volume(f64),
    /// Muted or not.
    Muted(bool),
    /// The tracks as they are now.
    Tracks(Vec<Track>),
    /// A frame is on screen.
    FirstFrame,
    /// The playback ended.
    Ended(Ending),
    /// Space, a click on the picture, the play button.
    TogglePause,
    /// ±10 s.
    SeekBy(f64),
    /// The seek bar was pressed at this fraction of its width.
    ScrubStart(f64),
    /// The pressed seek bar was dragged to this fraction.
    ScrubMove(f64),
    /// The seek bar was let go.
    ScrubEnd,
    /// Up and down.
    VolumeBy(f64),
    /// The volume bar was pressed or dragged at this fraction.
    VolumeAt(f64),
    /// The speaker button, `m`.
    ToggleMute,
    /// A track was picked; `None` turns subtitles off.
    Select(TrackKind, Option<i64>),
    /// The audio and subtitles panel.
    TogglePanel,
    /// The mouse moved: show the controls.
    Activity,
    /// Nothing happened for a while: hide the controls while playing.
    Idle,
    /// Back to where the video was started.
    Close,
    /// The episode after this one, by name, and whether it starts by itself at the end.
    Next {
        /// `S1 E3 · Name`.
        label: String,
        /// Start it at the end without a click.
        autoplay: bool,
    },
    /// The "Next episode" button.
    PlayNext,
    /// Subtitles later by this many seconds (earlier when negative).
    SubtitleDelayBy(f64),
    /// Subtitles back in step as the file has them.
    ResetSubtitleDelay,
    /// Sound later by this many seconds (earlier when negative).
    AudioDelayBy(f64),
    /// Sound back in step.
    ResetAudioDelay,
    /// Play at this speed, in percent.
    PlaySpeed(u16),
    /// The next speed up (1) or down (-1) in [`SPEEDS`].
    SpeedStep(i8),
    /// How subtitles look.
    SubtitleStyle(SubtitleStyle),
    /// Subtitles bigger or smaller by this many percent.
    SubtitleSizeBy(i16),
    /// Subtitles higher (negative) or lower on the picture.
    SubtitlePositionBy(i16),
    /// The keyboard shortcuts, shown over the video.
    ToggleHelp,
    /// The card's close button: no next episode this time.
    DismissNext,
}

/// The "Next episode" card near the end of an episode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextCard {
    /// `S1 E3 · Name`.
    pub label: String,
    /// Seconds until it starts by itself; `None` without autoplay.
    pub in_seconds: Option<u32>,
}

/// Speeds the player offers, in percent.
pub const SPEEDS: [u16; 6] = [50, 75, 100, 125, 150, 200];

/// The keyboard shortcuts the help lists: keys, what they do.
pub const SHORTCUTS: [(&str, &str); 12] = [
    ("Space / K", "Play or pause"),
    ("← / →", "Back or forward 10 s"),
    ("↑ / ↓", "Volume"),
    ("M", "Mute"),
    ("F / double click", "Full screen"),
    ("C / S", "Subtitles and audio"),
    ("Z / X", "Subtitles earlier or later"),
    ("[ / ]", "Slower or faster"),
    ("Backspace", "Normal speed"),
    ("Esc", "Leave full screen, then close"),
    ("?", "This list"),
    ("⌘K", "Search"),
];

/// One step of the subtitle timing, in seconds.
pub const SUBTITLE_STEP: f64 = 0.1;

/// The subtitle timing goes no further than this either way, in seconds.
const SUBTITLE_DELAY_MAX: f64 = 60.0;

/// How long before the end the card shows.
const NEXT_CARD_AT: f64 = 30.0;

/// How the torrent behind a playback fetches, while the player waits for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TorrentState {
    /// Still checking the files already on disk.
    pub checking: bool,
    /// Peers connected now.
    pub peers: u32,
    /// Download speed, bytes per second.
    pub down_rate: u64,
}

/// What a key does on the player screen.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyCommand {
    /// Handled by the model.
    Msg(Msg),
    /// Full screen on or off (the window's business, not the model's).
    Fullscreen,
}

/// The key for a key name as GPUI reports it (`space`, `left`, `f`), without modifiers.
pub fn key(name: &str) -> Option<KeyCommand> {
    let msg = match name {
        "space" | "k" => Msg::TogglePause,
        "left" | "j" => Msg::SeekBy(-SEEK_STEP),
        "right" | "l" => Msg::SeekBy(SEEK_STEP),
        "up" => Msg::VolumeBy(VOLUME_STEP),
        "down" => Msg::VolumeBy(-VOLUME_STEP),
        "m" => Msg::ToggleMute,
        "c" | "s" => Msg::TogglePanel,
        // As in mpv: subtitles earlier or later by a tenth of a second.
        "z" => Msg::SubtitleDelayBy(-SUBTITLE_STEP),
        "x" => Msg::SubtitleDelayBy(SUBTITLE_STEP),
        // Slower and faster (as in mpv), normal speed, the shortcuts.
        "[" => Msg::SpeedStep(-1),
        "]" => Msg::SpeedStep(1),
        "backspace" => Msg::PlaySpeed(100),
        "?" | "/" => Msg::ToggleHelp,
        "f" => return Some(KeyCommand::Fullscreen),
        _ => return None,
    };
    Some(KeyCommand::Msg(msg))
}

/// The player screen's state.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerModel {
    title: String,
    position: f64,
    duration: Option<f64>,
    paused: bool,
    buffering: bool,
    seeking: bool,
    cache_fill: Option<u8>,
    speed: u64,
    torrent: Option<TorrentState>,
    started: bool,
    volume: f64,
    muted: bool,
    tracks: Vec<Track>,
    ending: Option<Ending>,
    panel: bool,
    controls: bool,
    scrub: Option<f64>,
    /// The next episode's label and autoplay, when there is one.
    next: Option<(String, bool)>,
    /// The card was closed.
    next_dismissed: bool,
    /// The next episode was asked for; its streams are being found.
    next_pending: bool,
    /// Subtitles shown this many seconds later (earlier when negative).
    subtitle_delay: f64,
    /// Sound played this many seconds later (earlier when negative).
    audio_delay: f64,
    /// Playback speed in percent.
    speed_percent: u16,
    /// How subtitles look.
    look: SubtitleLook,
    /// The shortcuts are shown.
    help: bool,
}

impl PlayerModel {
    /// A player about to show `title`.
    pub fn new(title: String) -> Self {
        Self {
            title,
            position: 0.0,
            duration: None,
            paused: false,
            buffering: false,
            seeking: false,
            cache_fill: None,
            speed: 0,
            torrent: None,
            started: false,
            volume: 100.0,
            muted: false,
            tracks: Vec::new(),
            ending: None,
            panel: false,
            controls: true,
            scrub: None,
            next: None,
            next_dismissed: false,
            next_pending: false,
            subtitle_delay: 0.0,
            audio_delay: 0.0,
            speed_percent: 100,
            look: SubtitleLook::default(),
            help: false,
        }
    }

    /// Applies one message; returns what the root must do.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::Position(seconds) => {
                if seconds.is_finite() {
                    self.position = seconds.max(0.0);
                }
            }
            Msg::Duration(seconds) => {
                self.duration = (seconds.is_finite() && seconds > 0.0).then_some(seconds);
            }
            Msg::Paused(paused) => {
                self.paused = paused;
                if paused {
                    self.controls = true;
                }
            }
            Msg::Buffering(waiting) => {
                self.buffering = waiting;
                if !waiting {
                    self.cache_fill = None;
                }
            }
            Msg::Seeking(seeking) => self.seeking = seeking,
            Msg::CacheFill(percent) => self.cache_fill = Some(percent.min(100)),
            Msg::Speed(bytes) => self.speed = bytes,
            Msg::Torrent(state) => self.torrent = Some(state),
            Msg::Volume(volume) => {
                if volume.is_finite() {
                    self.volume = volume.clamp(0.0, 100.0);
                }
            }
            Msg::Muted(muted) => self.muted = muted,
            Msg::Tracks(tracks) => self.tracks = tracks,
            Msg::FirstFrame => self.started = true,
            Msg::Ended(Ending::Finished) => {
                self.ending = Some(Ending::Finished);
                if matches!(self.next, Some((_, true))) && !self.next_dismissed {
                    self.next_pending = true;
                    return Action::PlayNext;
                }
                return Action::Back;
            }
            Msg::Next { label, autoplay } => self.next = Some((label, autoplay)),
            Msg::PlayNext => {
                if self.next.is_none() || self.next_pending {
                    return Action::None;
                }
                self.next_pending = true;
                return Action::PlayNext;
            }
            Msg::DismissNext => self.next_dismissed = true,
            Msg::SubtitleDelayBy(step) => {
                // Rounded to whole steps, so repeated tenths stay exact.
                let delay = ((self.subtitle_delay + step) * 10.0).round() / 10.0;
                return self.set_subtitle_delay(delay);
            }
            Msg::ResetSubtitleDelay => return self.set_subtitle_delay(0.0),
            Msg::AudioDelayBy(step) => {
                let delay = ((self.audio_delay + step) * 10.0).round() / 10.0;
                return self.set_audio_delay(delay);
            }
            Msg::ResetAudioDelay => return self.set_audio_delay(0.0),
            Msg::PlaySpeed(percent) => {
                self.speed_percent = percent.clamp(25, 400);
                return Action::Video(VideoAction::SetSpeed(self.speed_percent));
            }
            Msg::SpeedStep(step) => {
                let last = SPEEDS.len() - 1;
                let at = SPEEDS
                    .iter()
                    .position(|speed| *speed >= self.speed_percent)
                    .unwrap_or(last);
                let next = if step > 0 {
                    // Past the current one when it is a listed speed.
                    let past = usize::from(SPEEDS.get(at) == Some(&self.speed_percent));
                    at.saturating_add(past).min(last)
                } else {
                    at.saturating_sub(1)
                };
                let percent = SPEEDS.get(next).copied().unwrap_or(100);
                return self.update(Msg::PlaySpeed(percent));
            }
            Msg::SubtitleStyle(style) => {
                self.look.style = style;
                return Action::Video(VideoAction::SetSubtitleLook(self.look));
            }
            Msg::SubtitleSizeBy(step) => {
                let scale = i32::from(self.look.scale) + i32::from(step);
                self.look.scale = u16::try_from(scale.clamp(50, 250)).unwrap_or(100);
                return Action::Video(VideoAction::SetSubtitleLook(self.look));
            }
            Msg::SubtitlePositionBy(step) => {
                let position = i32::from(self.look.position) + i32::from(step);
                self.look.position = u8::try_from(position.clamp(50, 100)).unwrap_or(100);
                return Action::Video(VideoAction::SetSubtitleLook(self.look));
            }
            Msg::ToggleHelp => self.help = !self.help,
            Msg::Ended(ending) => {
                self.ending = Some(ending);
                self.controls = true;
            }
            Msg::TogglePause => {
                if self.ending.is_some() {
                    return Action::None;
                }
                self.paused = !self.paused;
                self.controls = true;
                return Action::Video(VideoAction::SetPause(self.paused));
            }
            Msg::SeekBy(step) => {
                if self.ending.is_some() {
                    return Action::None;
                }
                return self.seek(self.position + step);
            }
            Msg::ScrubStart(fraction) => {
                if self.duration.is_some() {
                    self.scrub = Some(fraction.clamp(0.0, 1.0));
                    self.controls = true;
                }
            }
            Msg::ScrubMove(fraction) => {
                if self.scrub.is_some() {
                    self.scrub = Some(fraction.clamp(0.0, 1.0));
                }
            }
            Msg::ScrubEnd => {
                if let (Some(fraction), Some(duration)) = (self.scrub.take(), self.duration) {
                    return self.seek(fraction * duration);
                }
            }
            Msg::VolumeBy(step) => return self.set_volume(self.volume + step),
            Msg::VolumeAt(fraction) => return self.set_volume(fraction.clamp(0.0, 1.0) * 100.0),
            Msg::ToggleMute => {
                self.muted = !self.muted;
                return Action::Video(VideoAction::SetMute(self.muted));
            }
            Msg::Select(kind, id) => {
                for track in self.tracks.iter_mut().filter(|track| track.kind == kind) {
                    track.selected = Some(track.id) == id;
                }
                return Action::Video(VideoAction::Select { kind, id });
            }
            Msg::TogglePanel => {
                self.panel = !self.panel;
                self.controls = true;
            }
            Msg::Activity => self.controls = true,
            Msg::Idle => {
                let busy = self.paused
                    || self.panel
                    || self.scrub.is_some()
                    || !self.started
                    || self.ending.is_some();
                if !busy {
                    self.controls = false;
                }
            }
            Msg::Close => return Action::Back,
        }
        Action::None
    }

    fn seek(&mut self, seconds: f64) -> Action {
        let end = self.duration.unwrap_or(f64::MAX);
        let target = seconds.clamp(0.0, end);
        self.position = target;
        self.controls = true;
        // Whole milliseconds; positions are hours at most.
        Action::Video(VideoAction::SeekTo((target * 1000.0).round() as u64))
    }

    fn set_volume(&mut self, volume: f64) -> Action {
        self.volume = volume.clamp(0.0, 100.0);
        self.controls = true;
        // Changing the volume unmutes, as players do.
        if self.muted && self.volume > 0.0 {
            self.muted = false;
        }
        Action::Video(VideoAction::SetVolume(self.volume.round() as u8))
    }

    /// The video's title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Paused by the user.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// What the box in the middle says while the player waits, with how fast the video
    /// arrives, as IINA shows it: `Buffering… 42% · 2.4 MB/s`. `None` while it plays.
    pub fn waiting_text(&self) -> Option<String> {
        if self.next_pending {
            return Some("Starting the next episode…".to_owned());
        }
        if self.ending.is_some() {
            return None;
        }
        // A torrent says what it is waiting for, as long as nothing plays yet.
        if let (false, Some(torrent)) = (self.started, self.torrent) {
            if torrent.checking {
                return Some("Checking the files…".to_owned());
            }
            if torrent.peers == 0 {
                return Some("Looking for peers…".to_owned());
            }
        }
        let what = if !self.started {
            "Loading…".to_owned()
        } else if self.buffering {
            match self.cache_fill {
                Some(percent) => format!("Buffering… {percent}%"),
                None => "Buffering…".to_owned(),
            }
        } else if self.seeking {
            "Seeking…".to_owned()
        } else {
            return None;
        };
        // The torrent's own speed and peers when it is one: mpv only sees what the
        // gateway hands it, which is little until the first pieces are in.
        let (rate, peers) = match self.torrent {
            Some(torrent) => (torrent.down_rate.max(self.speed), Some(torrent.peers)),
            None => (self.speed, None),
        };
        let mut text = what;
        if let Some(peers) = peers {
            let noun = if peers == 1 { "peer" } else { "peers" };
            text = format!("{text} · {peers} {noun}");
        }
        if let Some(speed) = speed(rate) {
            text = format!("{text} · {speed}");
        }
        Some(text)
    }

    /// The subtitle timing as the panel shows it: `+0.3 s`, `−1.2 s`; `None` in step.
    pub fn subtitle_delay_text(&self) -> Option<String> {
        shift_text(self.subtitle_delay)
    }

    /// The sound's timing as the panel shows it; `None` in step.
    pub fn audio_delay_text(&self) -> Option<String> {
        shift_text(self.audio_delay)
    }

    /// Playback speed in percent.
    pub fn speed_percent(&self) -> u16 {
        self.speed_percent
    }

    /// How subtitles look now.
    pub fn subtitle_look(&self) -> SubtitleLook {
        self.look
    }

    /// The shortcuts are shown.
    pub fn help_open(&self) -> bool {
        self.help
    }

    fn set_audio_delay(&mut self, seconds: f64) -> Action {
        self.audio_delay = seconds.clamp(-SUBTITLE_DELAY_MAX, SUBTITLE_DELAY_MAX);
        // At most a minute: the cast to milliseconds cannot overflow.
        Action::Video(VideoAction::SetAudioDelay(
            (self.audio_delay * 1000.0).round() as i64,
        ))
    }

    fn set_subtitle_delay(&mut self, seconds: f64) -> Action {
        self.subtitle_delay = seconds.clamp(-SUBTITLE_DELAY_MAX, SUBTITLE_DELAY_MAX);
        // At most a minute: the cast to milliseconds cannot overflow.
        Action::Video(VideoAction::SetSubtitleDelay(
            (self.subtitle_delay * 1000.0).round() as i64,
        ))
    }

    /// The "Next episode" card: in the last half minute of an episode that has a next
    /// one, unless it was closed or the next one is already on its way.
    pub fn next_card(&self) -> Option<NextCard> {
        let (label, autoplay) = self.next.as_ref()?;
        if self.next_dismissed || self.next_pending || self.ending.is_some() {
            return None;
        }
        let left = self.duration? - self.position;
        if !(0.0..=NEXT_CARD_AT).contains(&left) {
            return None;
        }
        Some(NextCard {
            label: label.clone(),
            // `left` is at most half a minute here.
            in_seconds: autoplay.then(|| left.ceil() as u32),
        })
    }

    /// Show the controls.
    pub fn controls_visible(&self) -> bool {
        self.controls
    }

    /// The audio and subtitles panel is open.
    pub fn panel_open(&self) -> bool {
        self.panel
    }

    /// How it ended, while the screen still shows.
    pub fn ending(&self) -> Option<&Ending> {
        self.ending.as_ref()
    }

    /// Muted, or the volume is at zero.
    pub fn silent(&self) -> bool {
        self.muted || self.volume <= 0.0
    }

    /// Volume as a fraction of the bar.
    pub fn volume_fraction(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            (self.volume / 100.0) as f32
        }
    }

    /// How far the seek bar is filled: the dragged spot while scrubbing.
    pub fn progress(&self) -> f32 {
        match (self.scrub, self.duration) {
            (Some(fraction), _) => fraction as f32,
            (None, Some(duration)) => (self.position / duration).clamp(0.0, 1.0) as f32,
            (None, None) => 0.0,
        }
    }

    /// Where the bar is, in seconds: the dragged spot while scrubbing.
    fn shown_position(&self) -> f64 {
        match (self.scrub, self.duration) {
            (Some(fraction), Some(duration)) => fraction * duration,
            _ => self.position,
        }
    }

    /// The time left of the seek bar: `51:07`.
    pub fn elapsed_text(&self) -> String {
        clock(self.shown_position())
    }

    /// The time right of the seek bar, what is left: `−1:23:15`; nothing while the length
    /// is unknown.
    pub fn remaining_text(&self) -> Option<String> {
        let duration = self.duration?;
        let left = (duration - self.shown_position()).max(0.0);
        Some(format!("\u{2212}{}", clock(left)))
    }

    /// The shown subtitle for the CC button: its label, or `Off`.
    pub fn subtitle_label(&self) -> String {
        self.tracks
            .iter()
            .find(|track| track.kind == TrackKind::Subtitle && track.selected)
            .map_or_else(|| "Off".to_owned(), track_label)
    }

    /// The tracks of one kind, in the player's order.
    pub fn tracks(&self, kind: TrackKind) -> Vec<&Track> {
        self.tracks
            .iter()
            .filter(|track| track.kind == kind)
            .collect()
    }

    /// No subtitle track is shown.
    pub fn subtitles_off(&self) -> bool {
        !self
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Subtitle && track.selected)
    }
}

/// The player's title. The engine sends `Show - Episode name` (or the video id in place
/// of the name, for older downloads); for an episode, whose id ends in season and number
/// (`tt1:2:5`), this becomes `Show · S2 E5 · Episode name`. Other titles stay as they are.
pub fn player_title(title: &str, video_id: Option<&str>) -> String {
    let Some((season, episode)) = video_id.and_then(season_and_episode) else {
        return title.to_owned();
    };
    let mark = format!("S{season} E{episode}");
    let (show, name) = match title.split_once(" - ") {
        Some((show, name)) => (show.trim(), name.trim()),
        None => (title.trim(), ""),
    };
    if name.is_empty() || Some(name) == video_id {
        format!("{show} · {mark}")
    } else {
        format!("{show} · {mark} · {name}")
    }
}

/// A timing shift as the panel shows it: `+0.3 s`, `−1.2 s`; `None` for none.
fn shift_text(seconds: f64) -> Option<String> {
    if seconds.abs() < 0.05 {
        return None;
    }
    let sign = if seconds > 0.0 { "+" } else { "−" };
    Some(format!("{sign}{:.1} s", seconds.abs()))
}

/// A speed as players write it: `1×`, `1.25×`, `0.5×`.
pub fn speed_text(percent: u16) -> String {
    let speed = format!("{:.2}", f64::from(percent) / 100.0);
    let speed = speed.trim_end_matches('0').trim_end_matches('.');
    format!("{speed}×")
}

/// Season and episode from a video id that ends in them: `tt1:2:5` → (2, 5).
fn season_and_episode(id: &str) -> Option<(u32, u32)> {
    let mut parts = id.rsplit(':');
    let episode = parts.next()?.parse().ok()?;
    let season = parts.next()?.parse().ok()?;
    // At least the title's own id before them.
    parts.next().filter(|rest| !rest.is_empty())?;
    Some((season, episode))
}

/// A network speed as people read it: `850 KB/s`, `2.4 MB/s`; `None` for nothing.
pub fn speed(bytes_per_second: u64) -> Option<String> {
    const KB: f64 = 1000.0;
    let bytes = bytes_per_second as f64;
    match bytes_per_second {
        0 => None,
        1..1_000 => Some(format!("{bytes_per_second} B/s")),
        1_000..1_000_000 => Some(format!("{:.0} KB/s", bytes / KB)),
        _ => Some(format!("{:.1} MB/s", bytes / (KB * KB))),
    }
}

/// `m:ss`, or `h:mm:ss` from an hour on.
pub fn clock(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as u64
    } else {
        0
    };
    let (hours, minutes, secs) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// What the panel calls a track: its title, else its language, else its number.
pub fn track_label(track: &Track) -> String {
    let lang = track.lang.as_deref().and_then(language);
    match (&track.title, lang) {
        (Some(title), Some(lang)) if !title.contains(&lang) => format!("{lang} · {title}"),
        (Some(title), _) => title.clone(),
        (None, Some(lang)) => lang,
        (None, None) => format!("Track {}", track.id),
    }
}

/// The quieter second line: codec, channels, and whether an addon added it.
pub fn track_detail(track: &Track) -> Option<String> {
    let channels = track.channels.map(|count| match count {
        1 => "mono".to_owned(),
        2 => "stereo".to_owned(),
        6 => "5.1".to_owned(),
        8 => "7.1".to_owned(),
        other => format!("{other} ch"),
    });
    let parts: Vec<String> = [
        track.codec.as_ref().map(|codec| codec.to_uppercase()),
        channels,
        track.external.then(|| "from an addon".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Where an image of `image` size sits inside `container`, kept whole and centred:
/// `(x, y, width, height)` relative to the container.
pub fn contain(container: (f32, f32), image: (f32, f32)) -> (f32, f32, f32, f32) {
    let (cw, ch) = container;
    let (iw, ih) = image;
    if iw <= 0.0 || ih <= 0.0 || cw <= 0.0 || ch <= 0.0 {
        return (0.0, 0.0, cw.max(0.0), ch.max(0.0));
    }
    let scale = (cw / iw).min(ch / ih);
    let (w, h) = (iw * scale, ih * scale);
    ((cw - w) / 2.0, (ch - h) / 2.0, w, h)
}

/// The fraction of a bar of `width` at `x`, both measured from the bar's left edge.
pub fn fraction(x: f32, width: f32) -> f64 {
    if width <= 0.0 {
        return 0.0;
    }
    f64::from((x / width).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> PlayerModel {
        let mut model = PlayerModel::new("Film".to_owned());
        model.update(Msg::Duration(100.0));
        model.update(Msg::Position(40.0));
        model.update(Msg::FirstFrame);
        model
    }

    fn track(kind: TrackKind, id: i64, selected: bool) -> Track {
        Track {
            id,
            kind,
            title: None,
            lang: None,
            codec: None,
            channels: None,
            selected,
            external: false,
        }
    }

    #[test]
    fn space_pauses_and_plays() {
        let mut model = playing();
        assert_eq!(
            model.update(Msg::TogglePause),
            Action::Video(VideoAction::SetPause(true))
        );
        assert!(model.paused());
        assert_eq!(
            model.update(Msg::TogglePause),
            Action::Video(VideoAction::SetPause(false))
        );
    }

    #[test]
    fn seeking_stays_inside_the_video() {
        let mut model = playing();
        assert_eq!(
            model.update(Msg::SeekBy(SEEK_STEP)),
            Action::Video(VideoAction::SeekTo(50_000))
        );
        model.update(Msg::Position(95.0));
        assert_eq!(
            model.update(Msg::SeekBy(SEEK_STEP)),
            Action::Video(VideoAction::SeekTo(100_000))
        );
        model.update(Msg::Position(3.0));
        assert_eq!(
            model.update(Msg::SeekBy(-SEEK_STEP)),
            Action::Video(VideoAction::SeekTo(0))
        );
    }

    #[test]
    fn dragging_the_seek_bar_seeks_once_on_release() {
        let mut model = playing();
        assert_eq!(model.update(Msg::ScrubStart(0.5)), Action::None);
        assert_eq!(model.update(Msg::ScrubMove(0.25)), Action::None);
        assert!((model.progress() - 0.25).abs() < 1e-6);
        assert_eq!(model.elapsed_text(), "0:25");
        assert_eq!(model.remaining_text().as_deref(), Some("\u{2212}1:15"));
        // The player keeps reporting the old position while dragging; the bar stays put.
        model.update(Msg::Position(41.0));
        assert!((model.progress() - 0.25).abs() < 1e-6);
        assert_eq!(
            model.update(Msg::ScrubEnd),
            Action::Video(VideoAction::SeekTo(25_000))
        );
        assert_eq!(model.update(Msg::ScrubEnd), Action::None);
    }

    #[test]
    fn a_video_without_length_cannot_be_scrubbed() {
        let mut model = PlayerModel::new("Live".to_owned());
        model.update(Msg::ScrubStart(0.5));
        assert_eq!(model.update(Msg::ScrubEnd), Action::None);
        model.update(Msg::Position(75.0));
        assert_eq!(model.elapsed_text(), "1:15");
        assert_eq!(model.remaining_text(), None);
    }

    #[test]
    fn volume_moves_in_steps_and_unmutes() {
        let mut model = playing();
        assert_eq!(
            model.update(Msg::ToggleMute),
            Action::Video(VideoAction::SetMute(true))
        );
        assert!(model.silent());
        assert_eq!(
            model.update(Msg::VolumeBy(-VOLUME_STEP)),
            Action::Video(VideoAction::SetVolume(95))
        );
        assert!(!model.silent());
        model.update(Msg::VolumeBy(50.0));
        assert!((model.volume_fraction() - 1.0).abs() < 1e-6);
        assert_eq!(
            model.update(Msg::VolumeAt(0.3)),
            Action::Video(VideoAction::SetVolume(30))
        );
    }

    #[test]
    fn picking_a_track_marks_only_it() {
        let mut model = playing();
        model.update(Msg::Tracks(vec![
            track(TrackKind::Audio, 1, true),
            track(TrackKind::Subtitle, 1, false),
            track(TrackKind::Subtitle, 2, true),
        ]));
        assert!(!model.subtitles_off());
        assert_eq!(
            model.update(Msg::Select(TrackKind::Subtitle, Some(1))),
            Action::Video(VideoAction::Select {
                kind: TrackKind::Subtitle,
                id: Some(1),
            })
        );
        let subs = model.tracks(TrackKind::Subtitle);
        assert!(subs[0].selected && !subs[1].selected);
        // The audio track is untouched.
        assert!(model.tracks(TrackKind::Audio)[0].selected);
        assert_ne!(model.subtitle_label(), "Off");
        model.update(Msg::Select(TrackKind::Subtitle, None));
        assert!(model.subtitles_off());
        assert_eq!(model.subtitle_label(), "Off");
    }

    #[test]
    fn controls_hide_only_while_playing() {
        let mut model = playing();
        model.update(Msg::Idle);
        assert!(!model.controls_visible());
        model.update(Msg::Activity);
        assert!(model.controls_visible());
        model.update(Msg::TogglePanel);
        model.update(Msg::Idle);
        assert!(model.controls_visible());
        model.update(Msg::TogglePanel);
        model.update(Msg::TogglePause);
        model.update(Msg::Idle);
        assert!(model.controls_visible());
        // Before the first frame the controls stay too.
        let mut fresh = PlayerModel::new("Film".to_owned());
        fresh.update(Msg::Idle);
        assert!(fresh.controls_visible());
        assert!(fresh.waiting_text().is_some());
    }

    #[test]
    fn the_box_says_what_the_player_waits_for() {
        let mut model = PlayerModel::new("Film".to_owned());
        assert_eq!(model.waiting_text().as_deref(), Some("Loading…"));
        model.update(Msg::FirstFrame);
        assert_eq!(model.waiting_text(), None);
        model.update(Msg::Duration(100.0));
        model.update(Msg::SeekBy(SEEK_STEP));
        // Only the player says when it is seeking: a quick seek may never show.
        assert_eq!(model.waiting_text(), None);
        model.update(Msg::Seeking(true));
        assert_eq!(model.waiting_text().as_deref(), Some("Seeking…"));
        model.update(Msg::Seeking(false));
        assert_eq!(model.waiting_text(), None);
        model.update(Msg::Buffering(true));
        assert_eq!(model.waiting_text().as_deref(), Some("Buffering…"));
        model.update(Msg::CacheFill(42));
        assert_eq!(model.waiting_text().as_deref(), Some("Buffering… 42%"));
        model.update(Msg::Speed(2_400_000));
        assert_eq!(
            model.waiting_text().as_deref(),
            Some("Buffering… 42% · 2.4 MB/s")
        );
        model.update(Msg::Speed(0));
        model.update(Msg::Buffering(false));
        assert_eq!(model.waiting_text(), None);
        // A failure is shown instead.
        model.update(Msg::Buffering(true));
        model.update(Msg::Ended(Ending::Failed("x".to_owned())));
        assert_eq!(model.waiting_text(), None);
    }

    #[test]
    fn the_end_goes_back_and_a_failure_stays_to_be_read() {
        let mut model = playing();
        assert_eq!(model.update(Msg::Ended(Ending::Finished)), Action::Back);
        let mut model = playing();
        let failed = Ending::Failed("loading failed".to_owned());
        assert_eq!(model.update(Msg::Ended(failed.clone())), Action::None);
        assert_eq!(model.ending(), Some(&failed));
        assert_eq!(model.waiting_text(), None);
        assert_eq!(model.update(Msg::TogglePause), Action::None);
        assert_eq!(model.update(Msg::Close), Action::Back);
    }

    #[test]
    fn keys_map_to_player_commands() {
        assert_eq!(key("space"), Some(KeyCommand::Msg(Msg::TogglePause)));
        assert_eq!(key("left"), Some(KeyCommand::Msg(Msg::SeekBy(-SEEK_STEP))));
        assert_eq!(key("f"), Some(KeyCommand::Fullscreen));
        assert_eq!(key("q"), None);
    }

    #[test]
    fn speeds_read_like_iina_writes_them() {
        assert_eq!(speed(0), None);
        assert_eq!(speed(512).as_deref(), Some("512 B/s"));
        assert_eq!(speed(850_000).as_deref(), Some("850 KB/s"));
        assert_eq!(speed(2_449_999).as_deref(), Some("2.4 MB/s"));
        assert_eq!(speed(12_000_000).as_deref(), Some("12.0 MB/s"));
    }

    #[test]
    fn clocks_read_like_players_write_them() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(f64::NAN), "0:00");
    }

    #[test]
    fn tracks_are_named_by_title_language_or_number() {
        let mut audio = track(TrackKind::Audio, 2, true);
        audio.lang = Some("eng".to_owned());
        audio.codec = Some("eac3".to_owned());
        audio.channels = Some(6);
        assert_eq!(track_label(&audio), "English");
        assert_eq!(track_detail(&audio).as_deref(), Some("EAC3 · 5.1"));
        audio.title = Some("Commentary".to_owned());
        assert_eq!(track_label(&audio), "English · Commentary");
        let mut sub = track(TrackKind::Subtitle, 3, false);
        assert_eq!(track_label(&sub), "Track 3");
        sub.lang = Some("srp".to_owned());
        sub.external = true;
        assert_eq!(track_label(&sub), "Serbian");
        assert_eq!(track_detail(&sub).as_deref(), Some("from an addon"));
        sub.lang = Some("und".to_owned());
        assert_eq!(track_label(&sub), "Track 3");
    }

    #[test]
    fn a_frame_fits_whole_and_centred() {
        assert_eq!(
            contain((200.0, 100.0), (100.0, 100.0)),
            (50.0, 0.0, 100.0, 100.0)
        );
        assert_eq!(contain((100.0, 200.0), (160.0, 90.0)).1, 71.875);
        assert_eq!(
            contain((100.0, 100.0), (0.0, 0.0)),
            (0.0, 0.0, 100.0, 100.0)
        );
        assert!((fraction(25.0, 100.0) - 0.25).abs() < 1e-9);
        assert_eq!(fraction(-5.0, 100.0), 0.0);
        assert_eq!(fraction(5.0, 0.0), 0.0);
    }

    #[test]
    fn an_episode_title_names_its_season_and_number() {
        assert_eq!(
            player_title("Loki - Glorious Purpose", Some("tt9140554:1:1")),
            "Loki · S1 E1 · Glorious Purpose"
        );
        assert_eq!(
            player_title("Dexter - tt32252772:1:1", Some("tt32252772:1:1")),
            "Dexter · S1 E1"
        );
        assert_eq!(player_title("Loki", Some("tt9140554:2:3")), "Loki · S2 E3");
        assert_eq!(player_title("The Film", Some("tt0000001")), "The Film");
        assert_eq!(player_title("Anime - Ep", Some("kitsu:12")), "Anime - Ep");
        assert_eq!(player_title("Film", None), "Film");
    }

    #[test]
    fn a_torrent_says_what_the_player_waits_for() {
        let mut model = PlayerModel::new("Film".to_owned());
        model.update(Msg::Torrent(TorrentState {
            checking: true,
            ..TorrentState::default()
        }));
        assert_eq!(model.waiting_text().as_deref(), Some("Checking the files…"));
        model.update(Msg::Torrent(TorrentState::default()));
        assert_eq!(model.waiting_text().as_deref(), Some("Looking for peers…"));
        model.update(Msg::Torrent(TorrentState {
            checking: false,
            peers: 14,
            down_rate: 3_200_000,
        }));
        assert_eq!(
            model.waiting_text().as_deref(),
            Some("Loading… · 14 peers · 3.2 MB/s")
        );
        model.update(Msg::FirstFrame);
        assert_eq!(model.waiting_text(), None, "playing: the box goes");
    }

    #[test]
    fn the_next_episode_shows_near_the_end_and_starts_by_itself() {
        let mut model = PlayerModel::new("Show".to_owned());
        model.update(Msg::FirstFrame);
        model.update(Msg::Duration(1000.0));
        model.update(Msg::Next {
            label: "S1 E2 · Two".to_owned(),
            autoplay: true,
        });
        model.update(Msg::Position(900.0));
        assert_eq!(model.next_card(), None, "too early");
        model.update(Msg::Position(988.2));
        assert_eq!(
            model.next_card(),
            Some(NextCard {
                label: "S1 E2 · Two".to_owned(),
                in_seconds: Some(12),
            })
        );
        assert_eq!(model.update(Msg::Ended(Ending::Finished)), Action::PlayNext);
        assert_eq!(model.next_card(), None);
        assert_eq!(
            model.waiting_text().as_deref(),
            Some("Starting the next episode…")
        );
    }

    #[test]
    fn a_closed_card_or_no_autoplay_ends_as_before() {
        let mut model = PlayerModel::new("Show".to_owned());
        model.update(Msg::Duration(100.0));
        model.update(Msg::Position(95.0));
        model.update(Msg::Next {
            label: "S1 E2".to_owned(),
            autoplay: false,
        });
        assert_eq!(model.next_card().and_then(|card| card.in_seconds), None);
        assert_eq!(model.update(Msg::PlayNext), Action::PlayNext);
        assert_eq!(model.update(Msg::PlayNext), Action::None, "asked once");

        let mut closed = PlayerModel::new("Show".to_owned());
        closed.update(Msg::Next {
            label: "S1 E2".to_owned(),
            autoplay: true,
        });
        closed.update(Msg::DismissNext);
        assert_eq!(closed.update(Msg::Ended(Ending::Finished)), Action::Back);
    }

    #[test]
    fn subtitles_move_in_tenths_and_come_back_in_step() {
        let mut model = PlayerModel::new("Film".to_owned());
        assert_eq!(model.subtitle_delay_text(), None);
        for _ in 0..3 {
            model.update(Msg::SubtitleDelayBy(SUBTITLE_STEP));
        }
        assert_eq!(model.subtitle_delay_text().as_deref(), Some("+0.3 s"));
        assert_eq!(
            model.update(Msg::SubtitleDelayBy(-1.0)),
            Action::Video(VideoAction::SetSubtitleDelay(-700))
        );
        assert_eq!(model.subtitle_delay_text().as_deref(), Some("−0.7 s"));
        assert_eq!(
            model.update(Msg::ResetSubtitleDelay),
            Action::Video(VideoAction::SetSubtitleDelay(0))
        );
        assert_eq!(model.subtitle_delay_text(), None);
        assert!(matches!(
            key("z"),
            Some(KeyCommand::Msg(Msg::SubtitleDelayBy(_)))
        ));
    }

    #[test]
    fn speed_steps_through_the_list_and_reads_like_players_write_it() {
        let mut model = PlayerModel::new("Film".to_owned());
        assert_eq!(
            model.update(Msg::SpeedStep(1)),
            Action::Video(VideoAction::SetSpeed(125))
        );
        model.update(Msg::SpeedStep(1));
        assert_eq!(model.speed_percent(), 150);
        model.update(Msg::SpeedStep(-1));
        model.update(Msg::SpeedStep(-1));
        model.update(Msg::SpeedStep(-1));
        assert_eq!(model.speed_percent(), 75);
        assert_eq!(speed_text(100), "1×");
        assert_eq!(speed_text(125), "1.25×");
        assert_eq!(speed_text(50), "0.5×");
        assert!(matches!(key("]"), Some(KeyCommand::Msg(Msg::SpeedStep(1)))));
    }

    #[test]
    fn subtitles_change_their_look_and_sound_its_timing() {
        let mut model = PlayerModel::new("Film".to_owned());
        model.update(Msg::SubtitleSizeBy(20));
        model.update(Msg::SubtitlePositionBy(-10));
        let action = model.update(Msg::SubtitleStyle(SubtitleStyle::Boxed));
        let look = SubtitleLook {
            scale: 120,
            position: 90,
            style: SubtitleStyle::Boxed,
        };
        assert_eq!(action, Action::Video(VideoAction::SetSubtitleLook(look)));
        model.update(Msg::SubtitlePositionBy(-90));
        assert_eq!(
            model.subtitle_look().position,
            50,
            "no higher than the middle"
        );
        assert_eq!(
            model.update(Msg::AudioDelayBy(-0.2)),
            Action::Video(VideoAction::SetAudioDelay(-200))
        );
        assert_eq!(model.audio_delay_text().as_deref(), Some("−0.2 s"));
        model.update(Msg::ToggleHelp);
        assert!(model.help_open());
    }
}
