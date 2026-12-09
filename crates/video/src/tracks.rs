//! Audio and subtitle tracks of the playing file, as mpv lists them. Pure.

/// What a track carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    /// Sound.
    Audio,
    /// Subtitles.
    Subtitle,
}

impl TrackKind {
    /// mpv's property that selects a track of this kind.
    pub(crate) fn property(self) -> &'static str {
        match self {
            Self::Audio => "aid",
            Self::Subtitle => "sid",
        }
    }
}

/// One track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// mpv's id, unique per kind.
    pub id: i64,
    /// Audio or subtitles.
    pub kind: TrackKind,
    /// Its title, if the file names it.
    pub title: Option<String>,
    /// Its language tag, e.g. `eng`.
    pub lang: Option<String>,
    /// Codec name, e.g. `eac3` or `subrip`.
    pub codec: Option<String>,
    /// Number of audio channels.
    pub channels: Option<u32>,
    /// It plays (or shows) now.
    pub selected: bool,
    /// Added from a file next to the video (an addon's subtitles), not inside it.
    pub external: bool,
}

/// The properties of track `n` in mpv's `track-list`, as mpv's strings.
#[derive(Debug, Default)]
pub(crate) struct Fields {
    pub kind: Option<String>,
    pub id: Option<String>,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<String>,
    pub selected: Option<String>,
    pub external: Option<String>,
}

/// The names of those properties, in the order of [`Fields`].
pub(crate) const FIELD_NAMES: [&str; 8] = [
    "type",
    "id",
    "title",
    "lang",
    "codec",
    "demux-channel-count",
    "selected",
    "external",
];

/// A track from its properties; `None` for video tracks and anything unreadable.
pub(crate) fn parse(fields: Fields) -> Option<Track> {
    let kind = match fields.kind.as_deref()? {
        "audio" => TrackKind::Audio,
        "sub" => TrackKind::Subtitle,
        _ => return None,
    };
    let text = |value: Option<String>| value.filter(|text| !text.trim().is_empty());
    Some(Track {
        id: fields.id?.parse().ok()?,
        kind,
        title: text(fields.title),
        lang: text(fields.lang),
        codec: text(fields.codec),
        channels: fields.channels.and_then(|count| count.parse().ok()),
        selected: fields.selected.as_deref() == Some("yes"),
        external: fields.external.as_deref() == Some("yes"),
    })
}

/// True when a subtitle's language tag and a preferred language mean the same language,
/// as far as two-letter prefixes tell (`en`, `eng`, `en-US`).
pub(crate) fn same_language(a: &str, b: &str) -> bool {
    let prefix = |tag: &str| -> String {
        tag.trim()
            .chars()
            .take(2)
            .flat_map(char::to_lowercase)
            .collect()
    };
    let (a, b) = (prefix(a), prefix(b));
    a.len() == 2 && a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(kind: &str, id: &str) -> Fields {
        Fields {
            kind: Some(kind.to_owned()),
            id: Some(id.to_owned()),
            ..Fields::default()
        }
    }

    #[test]
    fn audio_and_subtitles_are_read_and_video_is_skipped() {
        let mut audio = fields("audio", "2");
        audio.lang = Some("eng".to_owned());
        audio.codec = Some("eac3".to_owned());
        audio.channels = Some("6".to_owned());
        audio.selected = Some("yes".to_owned());
        let track = parse(audio).unwrap();
        assert_eq!(track.kind, TrackKind::Audio);
        assert_eq!(track.id, 2);
        assert_eq!(track.channels, Some(6));
        assert!(track.selected && !track.external);
        let mut sub = fields("sub", "1");
        sub.title = Some("  ".to_owned());
        sub.external = Some("yes".to_owned());
        let track = parse(sub).unwrap();
        assert_eq!(track.title, None);
        assert!(track.external);
        assert_eq!(parse(fields("video", "1")), None);
        assert_eq!(parse(fields("audio", "x")), None);
        assert_eq!(parse(Fields::default()), None);
    }

    #[test]
    fn languages_match_on_their_first_two_letters() {
        assert!(same_language("en", "eng"));
        assert!(same_language("SR", "srp"));
        assert!(same_language("en-US", "en"));
        assert!(!same_language("de", "en"));
        assert!(!same_language("", ""));
    }

    #[test]
    fn each_kind_has_its_property() {
        assert_eq!(TrackKind::Audio.property(), "aid");
        assert_eq!(TrackKind::Subtitle.property(), "sid");
    }
}
