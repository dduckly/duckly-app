//! What the app asks of a playback, and the mpv options that come from it. Pure.

/// A subtitle file to add once the video is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtitle {
    /// Where to download it (http or https; the app checks).
    pub url: String,
    /// What the track list calls it.
    pub title: String,
    /// Its language tag, e.g. `en`.
    pub lang: String,
}

/// Everything about one playback besides the address.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Title mpv reports instead of the file name.
    pub title: Option<String>,
    /// Request headers to send with every request for the video: `(name, value)`.
    pub headers: Vec<(String, String)>,
    /// Subtitle files to add.
    pub subtitles: Vec<Subtitle>,
    /// The address of the subtitle file the user picked: shown from the start, before
    /// the preferred language.
    pub chosen_subtitle: Option<String>,
    /// Where to start, in seconds.
    pub start: Option<f64>,
    /// Subtitle size; `None` keeps mpv's own.
    pub sub_scale: Option<f64>,
    /// Audio languages to prefer, best first.
    pub audio_langs: Vec<String>,
    /// Subtitle languages to prefer, best first. A matching subtitle is shown at once.
    pub subtitle_langs: Vec<String>,
    /// Frames are rendered at most this big (pixels); the UI scales them to the window.
    pub max_size: (u32, u32),
    /// Starting volume, 0 to 100; `None` keeps mpv's own.
    pub volume: Option<f64>,
    /// A file for mpv's own detailed log (`log-file`), to find out why audio or video
    /// fails. `None` writes none.
    pub log_file: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: None,
            headers: Vec::new(),
            subtitles: Vec::new(),
            chosen_subtitle: None,
            start: None,
            sub_scale: None,
            audio_langs: Vec::new(),
            subtitle_langs: Vec::new(),
            max_size: (1920, 1080),
            volume: None,
            log_file: None,
        }
    }
}

/// Options set before mpv starts, as `(name, value)`. mpv draws into memory for the app
/// (`vo=libmpv`), plays one file and stays open after it (`idle`), and runs nothing of
/// its own: no scripts, no youtube-dl, no key bindings, no on-screen display.
pub(crate) fn startup(options: &Options) -> Vec<(&'static str, String)> {
    let mut list: Vec<(&'static str, String)> = vec![
        ("vo", "libmpv".to_owned()),
        ("idle", "yes".to_owned()),
        ("keep-open", "no".to_owned()),
        ("ytdl", "no".to_owned()),
        ("load-scripts", "no".to_owned()),
        ("input-default-bindings", "no".to_owned()),
        ("osd-level", "0".to_owned()),
        ("audio-client-name", "Duckly".to_owned()),
        // Frames are converted to BGRA on the CPU. Hardware decoders hand over 8-bit
        // NV12, which the converter has fast code for (10-bit P010 runs in plain C), and
        // the cheaper scaler is plenty for at most 1080p.
        ("hwdec-image-format", "nv12".to_owned()),
        ("sws-scaler", "bilinear".to_owned()),
        ("sws-fast", "yes".to_owned()),
        // Start sooner on slow sources (a torrent that is still finding pieces): read
        // at most 2 MB and 1 s of the file to learn its streams, instead of FFmpeg's 5 MB
        // and 5 s.
        ("demuxer-lavf-probesize", "2000000".to_owned()),
        ("demuxer-lavf-analyzeduration", "1".to_owned()),
        // mpv keeps up to 150 MiB ahead and 50 MiB behind in memory for network streams.
        // Torrents come from the local gateway, already on disk, and direct links play
        // fine with less, so the cache stays small: it was most of the memory that grew
        // while watching.
        ("demuxer-max-bytes", "48MiB".to_owned()),
        ("demuxer-max-back-bytes", "16MiB".to_owned()),
    ];
    if let Some(title) = &options.title {
        list.push(("force-media-title", title.clone()));
    }
    if let Some(start) = options
        .start
        .filter(|start| start.is_finite() && *start > 0.0)
    {
        list.push(("start", format!("+{start:.3}")));
    }
    if let Some(scale) = options
        .sub_scale
        .filter(|scale| scale.is_finite() && *scale > 0.0)
    {
        list.push(("sub-scale", format!("{scale:.2}")));
    }
    if let Some(volume) = options.volume.filter(|volume| volume.is_finite()) {
        list.push(("volume", format!("{:.0}", volume.clamp(0.0, 100.0))));
    }
    if let Some(path) = options.log_file.as_ref().filter(|path| !path.is_empty()) {
        list.push(("log-file", path.clone()));
    }
    let langs = |tags: &[String]| -> Option<String> {
        let clean: Vec<String> = tags
            .iter()
            .map(|tag| {
                tag.chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>()
            })
            .filter(|tag| !tag.is_empty())
            .collect();
        (!clean.is_empty()).then(|| clean.join(","))
    };
    if let Some(alang) = langs(&options.audio_langs) {
        list.push(("alang", alang));
    }
    if let Some(slang) = langs(&options.subtitle_langs) {
        list.push(("slang", slang));
    }
    list
}

/// Hardware decoding, most capable first. The frames are copied back to memory, which the
/// software renderer needs; an mpv too old for a value refuses it and the next is tried.
pub(crate) const HWDEC: [&str; 2] = ["auto-copy-safe", "auto-copy"];

/// One request header as mpv's `http-header-fields` takes it, or `None` for a header that
/// could break the list (a line break) or has no name.
pub(crate) fn header_field(name: &str, value: &str) -> Option<String> {
    let bad = |text: &str| text.contains(['\r', '\n', '\0']);
    let name = name.trim();
    if name.is_empty() || name.contains(':') || bad(name) || bad(value) {
        return None;
    }
    Some(format!("{name}: {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(list: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
        list.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn mpv_draws_for_the_app_and_runs_nothing_of_its_own() {
        let list = startup(&Options::default());
        assert_eq!(value(&list, "vo"), Some("libmpv"));
        assert_eq!(value(&list, "ytdl"), Some("no"));
        assert_eq!(value(&list, "load-scripts"), Some("no"));
        assert_eq!(value(&list, "hwdec-image-format"), Some("nv12"));
        assert_eq!(value(&list, "start"), None);
    }

    #[test]
    fn title_start_size_and_languages_become_options() {
        let options = Options {
            title: Some("Film".to_owned()),
            start: Some(95.5),
            sub_scale: Some(1.3),
            volume: Some(140.0),
            audio_langs: vec!["sr".to_owned(), "en".to_owned()],
            subtitle_langs: vec!["en;rm -rf".to_owned()],
            ..Options::default()
        };
        let list = startup(&options);
        assert_eq!(value(&list, "force-media-title"), Some("Film"));
        assert_eq!(value(&list, "start"), Some("+95.500"));
        assert_eq!(value(&list, "sub-scale"), Some("1.30"));
        assert_eq!(value(&list, "volume"), Some("100"));
        assert_eq!(value(&list, "alang"), Some("sr,en"));
        assert_eq!(value(&list, "slang"), Some("enrm-rf"));
    }

    #[test]
    fn a_log_file_is_written_only_when_asked() {
        assert_eq!(value(&startup(&Options::default()), "log-file"), None);
        let options = Options {
            log_file: Some("/tmp/mpv.log".to_owned()),
            ..Options::default()
        };
        assert_eq!(value(&startup(&options), "log-file"), Some("/tmp/mpv.log"));
    }

    #[test]
    fn broken_numbers_are_left_out() {
        let options = Options {
            start: Some(f64::NAN),
            sub_scale: Some(-1.0),
            ..Options::default()
        };
        let list = startup(&options);
        assert_eq!(value(&list, "start"), None);
        assert_eq!(value(&list, "sub-scale"), None);
    }

    #[test]
    fn headers_cannot_inject_lines() {
        assert_eq!(
            header_field("Referer", "https://a.test/"),
            Some("Referer: https://a.test/".to_owned())
        );
        assert_eq!(header_field("X", "a\r\nHost: evil"), None);
        assert_eq!(header_field("", "a"), None);
        assert_eq!(header_field("A:B", "a"), None);
    }
}
