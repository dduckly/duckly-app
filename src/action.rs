//! What a screen asks the root to do. The Command pattern, one level above the engine's own.

use duckly::model::{StreamId, Url, VideoRef};
use duckly::protocol::{Command, InstallPreview};

use crate::navigator::Route;
use crate::screens::player::TrackKind;
use crate::settings::AppSettings;

/// The result of a user input, returned by a screen model and executed by the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Nothing to do.
    None,
    /// Go to another place.
    Navigate(Route),
    /// Go back one place ("← Back" on a detail).
    Back,
    /// Ask the engine for the streams of a video and show them in the detail's panel.
    ShowStreams {
        /// The movie, or the chosen episode.
        video: VideoRef,
        /// What the panel calls it, e.g. `Show · S1E2 Pilot`.
        title: String,
    },
    /// Fetch an addon manifest and show what it would install. Installs nothing.
    Install {
        /// The manifest URL as typed.
        url: String,
        /// The user says it runs on their machine or LAN.
        local: bool,
    },
    /// Install what the preview showed, after the user confirmed.
    ConfirmInstall(InstallPreview),
    /// Search every addon for this text (already trimmed, never empty).
    Search(String),
    /// Drop the current search.
    ClearSearch,
    /// Load the next page of row `n` of the home feed.
    LoadMoreRow(u32),
    /// Prepare a stream and hand it to a player.
    Play {
        /// A stream from the live streams query.
        stream: StreamId,
        /// The video it plays.
        video: VideoRef,
        /// The subtitle picked in the panel, shown from the start in the built-in player.
        subtitle: Option<PickedSubtitle>,
    },
    /// Keep the app's own settings (and use them from now on).
    SaveSettings(AppSettings),
    /// Something on the Downloads screen.
    Download(DownloadAction),
    /// Something for the video playing in the built-in player.
    Video(VideoAction),
    /// The player asks for the next episode (its button, or the end with autoplay on).
    PlayNext,
    /// Discover picked a catalog (and genre): follow it from its first page.
    DiscoverQuery {
        /// The addon.
        provider: duckly::model::ProviderId,
        /// What the catalog lists.
        content_type: duckly::model::ContentType,
        /// The catalog.
        catalog_id: String,
        /// The genre, when one is picked.
        extras: duckly::model::Extras,
    },
    /// Discover reached the end of what is loaded: the next page.
    DiscoverMore,
    /// Open a web page in the browser (an addon's settings page, a trailer). The address
    /// may carry an addon's token: it is never logged or shown.
    OpenLink(Url),
    /// Ask again: drop the current screen's query and start a new one.
    Reload,
    /// Ask again for the streams in the detail's panel; the details stay.
    ReloadStreams,
    /// Explain the live streams query ("Why?").
    Explain,
    /// Explain the live subtitles query of the panel ("Why?" on its Subtitles tab).
    ExplainSubtitles,
    /// Ask the subtitle addons again for the panel's video.
    ReloadSubtitles,
    /// Send a command to the engine.
    Dispatch(Command),
    /// Tell the user something, in a toast in the corner.
    Notify {
        /// It is a failure (drawn in red).
        error: bool,
        /// What it says.
        text: String,
    },
    /// Ask before doing something, in a toast with Cancel and a button that does it.
    Confirm {
        /// The question.
        text: String,
        /// The button that does it: `Delete`, `Open in browser`.
        yes: String,
        /// It destroys something (the button is red).
        danger: bool,
        /// What the button does.
        then: Box<Action>,
    },
}

/// A subtitle file the user picked in the streams panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedSubtitle {
    /// Where the file is (http or https).
    pub url: Url,
    /// Its language tag.
    pub lang: String,
    /// The addon it came from, as the player's track list names it.
    pub title: String,
}

/// What the built-in player screen asks of the playing video (decision 012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoAction {
    /// Pause (`true`) or play.
    SetPause(bool),
    /// Go to this position, in milliseconds from the start.
    SeekTo(u64),
    /// Volume, 0 to 100.
    SetVolume(u8),
    /// Mute or unmute.
    SetMute(bool),
    /// Show subtitles this many milliseconds later (earlier when negative).
    SetSubtitleDelay(i64),
    /// Play the sound this many milliseconds later (earlier when negative).
    SetAudioDelay(i64),
    /// Playback speed in percent (100 is normal).
    SetSpeed(u16),
    /// How text subtitles look.
    SetSubtitleLook(SubtitleLook),
    /// Play (or show) a track; `None` turns that kind off.
    Select {
        /// Audio or subtitles.
        kind: TrackKind,
        /// The player's track id.
        id: Option<i64>,
    },
}

/// Looks of text subtitles in Duckly's player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SubtitleStyle {
    /// White with a black outline.
    #[default]
    Outline,
    /// Yellow with a black outline.
    Yellow,
    /// White on a dark box.
    Boxed,
}

/// Size, place and look of text subtitles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubtitleLook {
    /// Size in percent of the file's own (and the setting's).
    pub scale: u16,
    /// Height on the picture: 100 is the bottom edge, 0 the top.
    pub position: u8,
    /// Colours.
    pub style: SubtitleStyle,
}

impl Default for SubtitleLook {
    fn default() -> Self {
        Self {
            scale: 100,
            position: 100,
            style: SubtitleStyle::Outline,
        }
    }
}

/// What the Downloads screen asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadAction {
    /// Keep a download after watching, or give it back to the cache.
    Keep {
        /// Download id.
        id: String,
        /// Keep it.
        keep: bool,
    },
    /// Stop or go on downloading (or sharing) one download; the keep choice stays.
    Pause {
        /// Download id.
        id: String,
        /// Stop it.
        paused: bool,
    },
    /// Stop every download.
    PauseAll,
    /// Let every download go on.
    ResumeAll,
    /// Delete a download and its files.
    Remove(String),
    /// Play a download through the engine, finished or not.
    Play {
        /// Download id.
        id: String,
        /// The video it was played as, for subtitles; `None` for old downloads.
        video: Option<VideoRef>,
    },
    /// Show the downloads folder in the file manager.
    OpenFolder,
}
