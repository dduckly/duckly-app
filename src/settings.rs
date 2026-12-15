//! The app's own settings: presentation and this device (preferences decision, engine
//! decision 045). Pure: the text format is read and written here; the bridge keeps the
//! file in the app data folder.
//!
//! The format is one `key = value` per line. Unknown keys and bad values are ignored, so
//! an older or newer file always loads; a missing file gives the defaults. No JSON crate
//! is needed for six flat values (spec section 4).

/// The screen the app opens on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StartScreen {
    /// Home once an addon is installed, Addons before that.
    #[default]
    Automatic,
    /// Always Home.
    Home,
    /// Always the Library.
    Library,
    /// Always Addons.
    Addons,
}

/// Which program plays a stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlayerChoice {
    /// Duckly's own player when libmpv is installed (decision 012); otherwise IINA, then
    /// mpv, then the system player (mpv first when a stream needs headers).
    #[default]
    Automatic,
    /// Duckly's own player, inside the window; an external one when libmpv is missing.
    BuiltIn,
    /// IINA (macOS), when installed.
    Iina,
    /// mpv, when installed; with the built-in player the only ones whose progress is
    /// followed.
    Mpv,
    /// Whatever the system opens videos with.
    System,
}

/// Size of subtitles in the built-in player and mpv.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SubtitleSize {
    /// 80 %.
    Small,
    /// mpv's own size.
    #[default]
    Medium,
    /// 130 %.
    Large,
}

impl SubtitleSize {
    /// mpv's `sub-scale`.
    pub fn scale(self) -> f32 {
        match self {
            Self::Small => 0.8,
            Self::Medium => 1.0,
            Self::Large => 1.3,
        }
    }
}

/// Every app setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    /// Where the app opens.
    pub start_screen: StartScreen,
    /// Which program plays streams.
    pub player: PlayerChoice,
    /// Subtitle size in the built-in player and mpv.
    pub subtitle_size: SubtitleSize,
    /// The streams panel shows the streams this build cannot play from the start.
    pub show_unsupported: bool,
    /// A stream that is a web page opens only after a confirmation.
    pub ask_external: bool,
    /// At the end of an episode, Duckly's player starts the next one.
    pub autoplay_next: bool,
    /// A download watched to the end goes after a few minutes, unless it is kept
    /// (engine decision 055).
    pub delete_watched: bool,
    /// Most gigabytes the downloads that are not kept may take together.
    pub cache_gb: u32,
}

/// The cache sizes Settings offers, in gigabytes.
pub const CACHE_SIZES: [u32; 4] = [5, 10, 20, 50];

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            start_screen: StartScreen::Automatic,
            player: PlayerChoice::Automatic,
            subtitle_size: SubtitleSize::Medium,
            show_unsupported: false,
            ask_external: true,
            autoplay_next: true,
            delete_watched: true,
            cache_gb: 10,
        }
    }
}

/// Words for each value, as the file writes them.
const START: [(StartScreen, &str); 4] = [
    (StartScreen::Automatic, "automatic"),
    (StartScreen::Home, "home"),
    (StartScreen::Library, "library"),
    (StartScreen::Addons, "addons"),
];
const PLAYER: [(PlayerChoice, &str); 5] = [
    (PlayerChoice::Automatic, "automatic"),
    (PlayerChoice::BuiltIn, "builtin"),
    (PlayerChoice::Iina, "iina"),
    (PlayerChoice::Mpv, "mpv"),
    (PlayerChoice::System, "system"),
];
const SIZE: [(SubtitleSize, &str); 3] = [
    (SubtitleSize::Small, "small"),
    (SubtitleSize::Medium, "medium"),
    (SubtitleSize::Large, "large"),
];

fn word<T: Copy + PartialEq>(table: &[(T, &'static str)], value: T) -> &'static str {
    table
        .iter()
        .find(|(item, _)| *item == value)
        .map_or("", |(_, name)| name)
}

fn value<T: Copy>(table: &[(T, &'static str)], text: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, name)| *name == text)
        .map(|(item, _)| *item)
}

fn flag(text: &str) -> Option<bool> {
    match text {
        "true" | "yes" | "on" => Some(true),
        "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl AppSettings {
    /// Reads the file's text; anything it does not understand keeps its default.
    pub fn from_text(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, raw)) = line.split_once('=') else {
                continue;
            };
            let raw = raw.trim().to_lowercase();
            match key.trim() {
                "start_screen" => {
                    if let Some(start) = value(&START, &raw) {
                        settings.start_screen = start;
                    }
                }
                "player" => {
                    if let Some(player) = value(&PLAYER, &raw) {
                        settings.player = player;
                    }
                }
                "subtitle_size" => {
                    if let Some(size) = value(&SIZE, &raw) {
                        settings.subtitle_size = size;
                    }
                }
                "show_unsupported" => {
                    if let Some(on) = flag(&raw) {
                        settings.show_unsupported = on;
                    }
                }
                "ask_external" => {
                    if let Some(on) = flag(&raw) {
                        settings.ask_external = on;
                    }
                }
                "autoplay_next" => {
                    if let Some(on) = flag(&raw) {
                        settings.autoplay_next = on;
                    }
                }
                "delete_watched" => {
                    if let Some(on) = flag(&raw) {
                        settings.delete_watched = on;
                    }
                }
                "cache_gb" => {
                    if let Some(gb) = raw.parse().ok().filter(|gb| CACHE_SIZES.contains(gb)) {
                        settings.cache_gb = gb;
                    }
                }
                _ => {}
            }
        }
        settings
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        format!(
            "# Duckly app settings (this device). The engine keeps its own in data.db.\n\
             start_screen = {}\n\
             player = {}\n\
             subtitle_size = {}\n\
             show_unsupported = {}\n\
             ask_external = {}\n\
             autoplay_next = {}\n\
             delete_watched = {}\n\
             cache_gb = {}\n",
            word(&START, self.start_screen),
            word(&PLAYER, self.player),
            word(&SIZE, self.subtitle_size),
            self.show_unsupported,
            self.ask_external,
            self.autoplay_next,
            self.delete_watched,
            self.cache_gb,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let settings = AppSettings {
            start_screen: StartScreen::Library,
            player: PlayerChoice::Mpv,
            subtitle_size: SubtitleSize::Large,
            show_unsupported: true,
            ask_external: false,
            autoplay_next: false,
            delete_watched: false,
            cache_gb: 20,
        };
        assert_eq!(AppSettings::from_text(&settings.to_text()), settings);
        let defaults = AppSettings::default();
        assert_eq!(AppSettings::from_text(&defaults.to_text()), defaults);
    }

    #[test]
    fn unknown_keys_and_bad_values_keep_the_defaults() {
        let text = "player = vlc\nfuture_option = 3\nnot a line\n  ask_external = off  \n";
        let settings = AppSettings::from_text(text);
        assert_eq!(settings.player, PlayerChoice::Automatic);
        assert!(!settings.ask_external);
        assert_eq!(AppSettings::from_text(""), AppSettings::default());
    }

    #[test]
    fn the_built_in_player_is_kept() {
        let settings = AppSettings {
            player: PlayerChoice::BuiltIn,
            ..AppSettings::default()
        };
        assert!(settings.to_text().contains("player = builtin"));
        assert_eq!(AppSettings::from_text(&settings.to_text()), settings);
    }

    #[test]
    fn subtitle_sizes_scale_mpv() {
        assert!((SubtitleSize::Large.scale() - 1.3).abs() < 1e-6);
    }
}
