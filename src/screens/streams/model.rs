//! Presentation model of the streams screen. Pure.
//!
//! Ranking, merging and "unsupported" are the engine's (spec 1, non-goals); this model
//! only turns them into rows and remembers what the user opened.

use std::collections::BTreeMap;

use duckly::model::{
    Codec, Hdr, ProviderId, Resolution, SourceKind, StreamId, Unsupported, VideoRef,
};
use duckly::protocol::{RankedStream, StreamsView};

use crate::action::Action;
use crate::outcomes::{self, Status};

/// One stream, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRow {
    /// Engine id, for playback.
    pub id: StreamId,
    /// Main line: the addon's name for the stream.
    pub title: String,
    /// Second line: the addon's description, if any.
    pub detail: Option<String>,
    /// Short facts: resolution, codec, HDR, source, size, audio.
    pub tags: Vec<String>,
    /// Addon that offered it, plus how many others offered the same.
    pub addon: String,
    /// Why it ranks here, e.g. `1080p +30`.
    pub reasons: Vec<String>,
    /// Why this build cannot play it.
    pub unsupported: Option<String>,
}

/// The "Why?" panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Why {
    /// Closed.
    #[default]
    Closed,
    /// Asked the engine.
    Loading,
    /// The explanation.
    Open(String),
}

/// Where a play request is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Play {
    /// Nothing asked.
    #[default]
    Idle,
    /// The engine prepares this stream.
    Preparing(StreamId),
    /// Handed to a player or the browser; the text says where and warns if needed.
    Started(String),
    /// It could not be played.
    Failed(String),
}

/// What the line under the header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No addon answered yet.
    Looking,
    /// Some streams; more addons may still answer.
    Found {
        /// Playable streams.
        count: usize,
        /// Every addon has answered.
        complete: bool,
    },
    /// Every addon answered, none had a playable stream.
    NoneFound,
}

/// User input and async answers on the streams screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Show or hide the streams this build cannot play.
    ToggleUnsupported,
    /// "Why?" was clicked.
    Why,
    /// The engine explained.
    WhyArrived(String),
    /// Close the "Why?" panel.
    CloseWhy,
    /// "Play" of a playable row.
    Play(usize),
    /// The play request ended.
    Played(Result<String, String>),
    /// "Try again" once every addon has answered.
    Retry,
}

/// State of the streams screen.
#[derive(Debug)]
pub struct StreamsModel {
    video: VideoRef,
    title: String,
    items: Vec<StreamRow>,
    unsupported: Vec<StreamRow>,
    statuses: Vec<Status>,
    complete: bool,
    show_unsupported: bool,
    why: Why,
    play: Play,
    names: BTreeMap<ProviderId, String>,
}

impl StreamsModel {
    /// A screen for `video`, called `title` in the header.
    pub fn new(video: VideoRef, title: String) -> Self {
        Self {
            video,
            title,
            items: Vec::new(),
            unsupported: Vec::new(),
            statuses: Vec::new(),
            complete: false,
            show_unsupported: false,
            why: Why::Closed,
            play: Play::Idle,
            names: BTreeMap::new(),
        }
    }

    /// Which addon is called what.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>) {
        self.names = names;
    }

    /// Takes a new snapshot from the engine. Returns false when nothing changed.
    pub fn apply(&mut self, view: &StreamsView) -> bool {
        let items: Vec<StreamRow> = view.items.iter().map(|s| self.row(s)).collect();
        let unsupported: Vec<StreamRow> = view.unsupported.iter().map(|s| self.row(s)).collect();
        let statuses = outcomes::statuses(&view.outcomes, &self.names);
        let same = items == self.items
            && unsupported == self.unsupported
            && statuses == self.statuses
            && view.complete == self.complete;
        if same {
            return false;
        }
        self.items = items;
        self.unsupported = unsupported;
        self.statuses = statuses;
        self.complete = view.complete;
        true
    }

    /// Every addon has answered.
    pub fn complete(&self) -> bool {
        self.complete
    }

    /// Header title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Playable streams, best first.
    pub fn items(&self) -> &[StreamRow] {
        &self.items
    }

    /// Streams this build cannot play.
    pub fn unsupported(&self) -> &[StreamRow] {
        &self.unsupported
    }

    /// True when the unsupported streams are shown.
    pub fn showing_unsupported(&self) -> bool {
        self.show_unsupported
    }

    /// One line per addon.
    pub fn statuses(&self) -> &[Status] {
        &self.statuses
    }

    /// The "Why?" panel.
    pub fn why(&self) -> &Why {
        &self.why
    }

    /// Where a play request is.
    pub fn play(&self) -> &Play {
        &self.play
    }

    /// What the line under the header says.
    pub fn phase(&self) -> Phase {
        match (self.items.len(), self.complete) {
            (0, true) => Phase::NoneFound,
            (0, false) => Phase::Looking,
            (count, complete) => Phase::Found { count, complete },
        }
    }

    /// Answers a user input or an async answer.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::ToggleUnsupported => {
                self.show_unsupported = !self.show_unsupported;
                Action::None
            }
            Msg::Why => {
                if self.why == Why::Loading {
                    return Action::None;
                }
                self.why = Why::Loading;
                Action::Explain
            }
            Msg::WhyArrived(text) => {
                if self.why == Why::Loading {
                    self.why = Why::Open(text);
                }
                Action::None
            }
            Msg::CloseWhy => {
                self.why = Why::Closed;
                Action::None
            }
            Msg::Play(index) => {
                if matches!(self.play, Play::Preparing(_)) {
                    return Action::None;
                }
                let Some(row) = self.items.get(index) else {
                    return Action::None;
                };
                self.play = Play::Preparing(row.id.clone());
                Action::Play {
                    stream: row.id.clone(),
                    video: self.video.clone(),
                }
            }
            Msg::Retry => {
                if !self.complete {
                    return Action::None;
                }
                self.complete = false;
                self.items.clear();
                self.unsupported.clear();
                self.why = Why::Closed;
                self.play = Play::Idle;
                Action::Reload
            }
            Msg::Played(result) => {
                if matches!(self.play, Play::Preparing(_)) {
                    self.play = match result {
                        Ok(text) => Play::Started(text),
                        Err(text) => Play::Failed(text),
                    };
                }
                Action::None
            }
        }
    }

    fn row(&self, ranked: &RankedStream) -> StreamRow {
        let stream = &ranked.stream;
        let title = stream
            .raw_name
            .as_deref()
            .map(one_line)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| stream.source.label().to_owned());
        let detail = stream
            .raw_title
            .as_deref()
            .map(one_line)
            .filter(|text| !text.is_empty());
        let name = self
            .names
            .get(&stream.provider)
            .cloned()
            .unwrap_or_else(|| stream.provider.to_string());
        let addon = match ranked.also_from.len() {
            0 => name,
            others => format!("{name} +{others}"),
        };
        StreamRow {
            id: stream.id.clone(),
            title,
            detail,
            tags: tags(ranked),
            addon,
            reasons: ranked
                .reasons
                .iter()
                .map(|reason| format!("{} {:+}", reason.label, reason.points))
                .collect(),
            unsupported: ranked.unsupported.as_ref().map(unsupported_text),
        }
    }
}

/// Lines of an addon text joined with " · ", blank lines dropped.
fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn tags(ranked: &RankedStream) -> Vec<String> {
    let attrs = &ranked.stream.attrs;
    let mut tags = Vec::new();
    if let Some(resolution) = attrs.resolution {
        tags.push(
            match resolution {
                Resolution::P480 => "480p",
                Resolution::P720 => "720p",
                Resolution::P1080 => "1080p",
                Resolution::P2160 => "4K",
                _ => "other resolution",
            }
            .to_owned(),
        );
    }
    if let Some(hdr) = attrs.hdr {
        tags.push(
            match hdr {
                Hdr::Hdr10 => "HDR10",
                Hdr::Hdr10Plus => "HDR10+",
                Hdr::DolbyVision => "Dolby Vision",
                _ => "HDR",
            }
            .to_owned(),
        );
    }
    if let Some(codec) = attrs.codec {
        tags.push(
            match codec {
                Codec::H264 => "H.264",
                Codec::Hevc => "HEVC",
                Codec::Av1 => "AV1",
                _ => "other codec",
            }
            .to_owned(),
        );
    }
    if let Some(kind) = attrs.source_kind {
        tags.push(
            match kind {
                SourceKind::WebDl => "WEB-DL",
                SourceKind::WebRip => "WEBRip",
                SourceKind::BluRay => "Blu-ray",
                SourceKind::BdRip => "BDRip",
                SourceKind::Hdtv => "HDTV",
                SourceKind::Cam => "CAM",
                _ => "other source",
            }
            .to_owned(),
        );
    }
    if let Some(bytes) = attrs.size_bytes.or(ranked.stream.hints.video_size) {
        tags.push(human_size(bytes));
    }
    if !attrs.audio_langs.is_empty() {
        let langs: Vec<String> = attrs
            .audio_langs
            .iter()
            .map(|lang| lang.as_str().to_uppercase())
            .collect();
        tags.push(langs.join("/"));
    }
    tags
}

/// `1.4 GB`, `700 MB`; decimal units, one decimal place for GB.
pub fn human_size(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    if bytes >= GB {
        let tenths = bytes / (GB / 10);
        format!("{}.{} GB", tenths / 10, tenths % 10)
    } else {
        format!("{} MB", bytes.div_ceil(MB))
    }
}

fn unsupported_text(reason: &Unsupported) -> String {
    match reason {
        Unsupported::NeedsResolver { kind } => {
            format!("{kind} streams are not supported in this build")
        }
        Unsupported::NeedsGateway => "needs a streaming gateway, not in this build".to_owned(),
        _ => "not supported in this build".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use duckly::model::{
        ContentType, StreamAttrs, StreamCandidate, StreamHints, StreamSource, Url,
    };
    use duckly::protocol::{AddonOutcome, ScoreReason, TargetOutcome};

    use super::*;

    fn video() -> VideoRef {
        VideoRef::new(ContentType::movie(), "m")
    }

    fn ranked(id: &str, unsupported: Option<Unsupported>) -> RankedStream {
        let attrs = StreamAttrs {
            resolution: Some(Resolution::P1080),
            codec: Some(Codec::Hevc),
            size_bytes: Some(1_450_000_000),
            ..StreamAttrs::default()
        };
        RankedStream {
            stream: StreamCandidate {
                id: StreamId::new(id),
                provider: ProviderId::new("p"),
                source: StreamSource::Url {
                    url: Url::parse("https://example.test/v.mp4").unwrap(),
                },
                raw_name: Some("Addon\n1080p".to_owned()),
                raw_title: Some("Movie.2020.1080p\n\n1.4 GB".to_owned()),
                attrs,
                hints: StreamHints::default(),
                embedded_subtitles: Vec::new(),
            },
            score: 35,
            reasons: vec![ScoreReason {
                label: "resolution 1080p".to_owned(),
                points: 30,
            }],
            also_from: vec![ProviderId::new("q")],
            unsupported,
            can_keep: false,
        }
    }

    fn view(
        items: Vec<RankedStream>,
        unsupported: Vec<RankedStream>,
        complete: bool,
    ) -> StreamsView {
        StreamsView {
            items,
            unsupported,
            outcomes: vec![TargetOutcome {
                provider: ProviderId::new("p"),
                target: "stream".to_owned(),
                outcome: if complete {
                    AddonOutcome::Ok {
                        count: 1,
                        elapsed: Duration::from_millis(9),
                    }
                } else {
                    AddonOutcome::Pending
                },
            }],
            complete,
        }
    }

    fn model_with(view_: &StreamsView) -> StreamsModel {
        let mut model = StreamsModel::new(video(), "Film".to_owned());
        model.apply(view_);
        model
    }

    #[test]
    fn a_stream_becomes_a_row_with_tags_and_reasons() {
        let model = model_with(&view(vec![ranked("a", None)], Vec::new(), true));
        let row = &model.items()[0];
        assert_eq!(row.title, "Addon · 1080p");
        assert_eq!(row.detail.as_deref(), Some("Movie.2020.1080p · 1.4 GB"));
        assert_eq!(row.tags, vec!["1080p", "HEVC", "1.4 GB"]);
        assert_eq!(row.addon, "p +1");
        assert_eq!(row.reasons, vec!["resolution 1080p +30"]);
    }

    #[test]
    fn unsupported_streams_carry_the_reason_and_stay_hidden() {
        let reason = Unsupported::NeedsResolver {
            kind: "torrent".to_owned(),
        };
        let mut model = model_with(&view(Vec::new(), vec![ranked("t", Some(reason))], true));
        assert_eq!(
            model.unsupported()[0].unsupported.as_deref(),
            Some("torrent streams are not supported in this build")
        );
        assert!(!model.showing_unsupported());
        model.update(Msg::ToggleUnsupported);
        assert!(model.showing_unsupported());
        assert_eq!(model.phase(), Phase::NoneFound);
    }

    #[test]
    fn phases_follow_the_answers() {
        assert_eq!(
            model_with(&view(Vec::new(), Vec::new(), false)).phase(),
            Phase::Looking
        );
        assert_eq!(
            model_with(&view(vec![ranked("a", None)], Vec::new(), false)).phase(),
            Phase::Found {
                count: 1,
                complete: false
            }
        );
    }

    #[test]
    fn play_asks_once_and_shows_the_result() {
        let mut model = model_with(&view(vec![ranked("a", None)], Vec::new(), true));
        assert_eq!(
            model.update(Msg::Play(0)),
            Action::Play {
                stream: StreamId::new("a"),
                video: video(),
            }
        );
        assert_eq!(model.update(Msg::Play(0)), Action::None);
        model.update(Msg::Played(Ok("Opened in mpv.".to_owned())));
        assert_eq!(model.play(), &Play::Started("Opened in mpv.".to_owned()));
        assert_eq!(model.update(Msg::Play(9)), Action::None);
    }

    #[test]
    fn why_asks_the_engine_once() {
        let mut model = model_with(&view(Vec::new(), Vec::new(), true));
        assert_eq!(model.update(Msg::Why), Action::Explain);
        assert_eq!(model.update(Msg::Why), Action::None);
        model.update(Msg::WhyArrived("p: 1 stream".to_owned()));
        assert_eq!(model.why(), &Why::Open("p: 1 stream".to_owned()));
        model.update(Msg::CloseWhy);
        assert_eq!(model.why(), &Why::Closed);
    }

    #[test]
    fn retry_once_complete_and_back_to_looking() {
        let mut model = model_with(&view(Vec::new(), Vec::new(), false));
        assert_eq!(model.update(Msg::Retry), Action::None);
        let mut model = model_with(&view(Vec::new(), Vec::new(), true));
        assert_eq!(model.update(Msg::Retry), Action::Reload);
        assert_eq!(model.phase(), Phase::Looking);
    }

    #[test]
    fn sizes_read_like_a_human_wrote_them() {
        assert_eq!(human_size(1_450_000_000), "1.4 GB");
        assert_eq!(human_size(700_000_000), "700 MB");
        assert_eq!(human_size(1), "1 MB");
    }

    #[test]
    fn the_same_snapshot_asks_for_no_redraw() {
        let snapshot = view(vec![ranked("a", None)], Vec::new(), true);
        let mut model = model_with(&snapshot);
        assert!(!model.apply(&snapshot));
    }
}
