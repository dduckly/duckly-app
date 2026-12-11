//! Presentation model of the streams panel on a detail, with its Streams and Subtitles
//! tabs. Pure.
//!
//! Ranking, merging and "unsupported" are the engine's (spec 1, non-goals); this model
//! only turns them into rows and remembers what the user opened and picked.

use std::collections::{BTreeMap, BTreeSet};

use duckly::model::{
    AudioChannels, AudioFormat, Codec, Hdr, ProviderId, Resolution, SourceKind, StreamId,
    SubOrigin, SubtitleCandidate, Unsupported, Url, VideoRef,
};
use duckly::protocol::{RankedStream, StreamsView, SubtitlesView};

use crate::action::{Action, PickedSubtitle};
use crate::languages::language;
use crate::outcomes::{self, Status};

/// The panel's two tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    /// Streams to play.
    #[default]
    Streams,
    /// Subtitle files the addons found for the video.
    Subtitles,
}

/// One subtitle file, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleRow {
    /// Where the file is.
    pub url: Url,
    /// Its language tag as the addon wrote it (`en`, `eng`, `pob`).
    pub lang: String,
    /// The language's name, or the tag in capitals when it is not known.
    pub language: String,
    /// The addon it came from.
    pub addon: String,
    /// Where the addon found it, when that is worth saying.
    pub origin: Option<&'static str>,
}

/// News and input for the Subtitles tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubMsg {
    /// A language was clicked: show or hide its files.
    ToggleLanguage(String),
    /// A row was clicked: pick it to show when the video starts, or drop the pick.
    Pick(usize),
    /// "Why?" was clicked.
    Why,
    /// The engine explained.
    WhyArrived(String),
    /// Close the "Why?" panel.
    CloseWhy,
    /// "Automatic" was clicked: drop the pick, the preferred language is shown.
    Automatic,
    /// "Refresh" once every addon has answered.
    Retry,
}

/// State of the Subtitles tab.
#[derive(Debug, Default)]
pub struct SubtitlesPanel {
    rows: Vec<SubtitleRow>,
    statuses: Vec<Status>,
    complete: bool,
    /// The first snapshot arrived.
    loaded: bool,
    /// The languages the user opened or closed; `None` until the first click, when the
    /// first language and the one with the pick are open.
    open: Option<Vec<String>>,
    picked: Option<Url>,
    why: Why,
}

impl SubtitlesPanel {
    /// Takes a new snapshot from the engine. Returns false when nothing changed.
    fn apply(&mut self, view: &SubtitlesView, names: &BTreeMap<ProviderId, String>) -> bool {
        let rows: Vec<SubtitleRow> = view
            .items
            .iter()
            .map(|candidate| subtitle_row(candidate, names))
            .collect();
        let statuses = outcomes::statuses(&view.outcomes, names);
        let same = self.loaded
            && rows == self.rows
            && statuses == self.statuses
            && view.complete == self.complete;
        if same {
            return false;
        }
        self.rows = rows;
        self.statuses = statuses;
        self.complete = view.complete;
        self.loaded = true;
        true
    }

    /// Every addon has answered.
    pub fn complete(&self) -> bool {
        self.complete
    }

    /// The first answer arrived.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Every file, best first (the engine ranks the preferred languages first).
    pub fn rows(&self) -> &[SubtitleRow] {
        &self.rows
    }

    /// The languages among the files, in the engine's order, with how many each has:
    /// the filter pills.
    pub fn languages(&self) -> Vec<(String, usize)> {
        let mut languages: Vec<(String, usize)> = Vec::new();
        for row in &self.rows {
            match languages.iter_mut().find(|(name, _)| *name == row.language) {
                Some((_, count)) => *count += 1,
                None => languages.push((row.language.clone(), 1)),
            }
        }
        languages
    }

    /// True when the files of `language` are listed under it.
    pub fn is_open(&self, language: &str) -> bool {
        match &self.open {
            Some(open) => open.iter().any(|name| name == language),
            None => {
                self.rows
                    .first()
                    .is_some_and(|row| row.language == language)
                    || self.has_pick(language)
            }
        }
    }

    /// The files of one language, each with its index in `rows`.
    pub fn in_language(&self, language: &str) -> Vec<(usize, &SubtitleRow)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.language == language)
            .collect()
    }

    /// True when the picked file is in `language`.
    pub fn has_pick(&self, language: &str) -> bool {
        self.rows
            .iter()
            .any(|row| row.language == language && self.is_picked(row))
    }

    /// The pick as the panel header says it: `English · SubSource`.
    pub fn picked_label(&self) -> Option<String> {
        let url = self.picked.as_ref()?;
        let row = self.rows.iter().find(|row| &row.url == url)?;
        Some(format!("{} · {}", row.language, row.addon))
    }

    /// The addons that found files, for the footer.
    pub fn sources(&self) -> Vec<&str> {
        let mut sources: Vec<&str> = Vec::new();
        for row in &self.rows {
            if !sources.contains(&row.addon.as_str()) {
                sources.push(&row.addon);
            }
        }
        sources
    }

    /// True when this row is the picked file.
    pub fn is_picked(&self, row: &SubtitleRow) -> bool {
        self.picked.as_ref() == Some(&row.url)
    }

    /// The picked file, for the player.
    pub fn picked(&self) -> Option<PickedSubtitle> {
        let url = self.picked.as_ref()?;
        let row = self.rows.iter().find(|row| &row.url == url)?;
        Some(PickedSubtitle {
            url: row.url.clone(),
            lang: row.lang.clone(),
            title: row.addon.clone(),
        })
    }

    /// One line per addon.
    pub fn statuses(&self) -> &[Status] {
        &self.statuses
    }

    /// The "Why?" panel.
    pub fn why(&self) -> &Why {
        &self.why
    }

    fn update(&mut self, msg: SubMsg) -> Action {
        match msg {
            SubMsg::ToggleLanguage(language) => {
                let mut open: Vec<String> = match self.open.take() {
                    Some(open) => open,
                    None => self
                        .languages()
                        .into_iter()
                        .map(|(name, _)| name)
                        .filter(|name| self.is_open(name))
                        .collect(),
                };
                match open.iter().position(|name| *name == language) {
                    Some(at) => {
                        open.remove(at);
                    }
                    None => open.push(language),
                }
                self.open = Some(open);
            }
            SubMsg::Pick(index) => {
                if let Some(row) = self.rows.get(index) {
                    self.picked = if self.picked.as_ref() == Some(&row.url) {
                        None
                    } else {
                        Some(row.url.clone())
                    };
                }
            }
            SubMsg::Automatic => self.picked = None,
            SubMsg::Why => {
                if self.why != Why::Loading {
                    self.why = Why::Loading;
                    return Action::ExplainSubtitles;
                }
            }
            SubMsg::WhyArrived(text) => {
                if self.why == Why::Loading {
                    self.why = Why::Open(text);
                }
            }
            SubMsg::CloseWhy => self.why = Why::Closed,
            SubMsg::Retry => {
                if self.complete {
                    // The pick stays: the same file usually comes back.
                    self.rows.clear();
                    self.statuses.clear();
                    self.complete = false;
                    self.loaded = false;
                    self.open = None;
                    self.why = Why::Closed;
                    return Action::ReloadSubtitles;
                }
            }
        }
        Action::None
    }
}

fn subtitle_row(
    candidate: &SubtitleCandidate,
    names: &BTreeMap<ProviderId, String>,
) -> SubtitleRow {
    let lang = candidate.lang.as_str().to_owned();
    let addon = candidate
        .provider
        .as_ref()
        .map(|provider| {
            names
                .get(provider)
                .cloned()
                .unwrap_or_else(|| provider.to_string())
        })
        .unwrap_or_else(|| "Unknown addon".to_owned());
    let origin = match candidate.origin {
        SubOrigin::EmbeddedInStream => Some("listed with the stream"),
        _ => None,
    };
    SubtitleRow {
        url: candidate.url.clone(),
        language: language(&lang).unwrap_or_else(|| {
            if lang.trim().is_empty() {
                "Unknown language".to_owned()
            } else {
                lang.to_uppercase()
            }
        }),
        lang,
        addon,
        origin,
    }
}

/// One line of the streams list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// What sits above the streams: the play result, "Why?", the loading rows.
    Top,
    /// An addon's name and how many of the shown streams are its; a click folds its
    /// streams away or opens them again.
    Group {
        /// The addon.
        addon: String,
        /// Its streams.
        count: usize,
        /// Folded: its streams are not listed.
        collapsed: bool,
    },
    /// A playable stream, by its index in `items`.
    Stream(usize),
    /// "Show / Hide N unsupported".
    UnsupportedToggle(usize),
    /// A stream this build cannot play, by its index in `unsupported`.
    Unsupported(usize),
    /// One status line per addon.
    Statuses,
}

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
    /// File size, `1.4 GB`, when known (also among the tags).
    pub size: Option<String>,
    /// Addon that offered it, plus how many others offered the same.
    pub addon: String,
    /// Addon that offered it: the group the panel puts it in.
    pub source: String,
    /// Resolution as the quality column and the filter pills write it (`4K`, `1080p`).
    pub quality: Option<String>,
    /// Why it ranks here, e.g. `1080p +30`.
    pub reasons: Vec<String>,
    /// Why this build cannot play it.
    pub unsupported: Option<String>,
    /// File size in bytes, when known, for sorting.
    pub size_bytes: Option<u64>,
    /// Seeders an addon reported for a torrent, for sorting.
    pub seeders: Option<u32>,
    /// Picture height (2160 for 4K), 0 when unknown, for sorting.
    pub height: u16,
}

impl StreamRow {
    /// The tags after the quality, joined: `HEVC · 1.4 GB`. The quality has its own
    /// column.
    pub fn facts(&self) -> String {
        self.tags
            .iter()
            .filter(|tag| Some(tag.as_str()) != self.quality.as_deref())
            .filter(|tag| Some(tag.as_str()) != self.size.as_deref())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ")
    }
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
    /// The engine prepares this stream. How it ended is told in a toast.
    Preparing(StreamId),
}

/// Streams of one addon, as the panel groups them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamGroup<'a> {
    /// Addon name.
    pub addon: &'a str,
    /// The streams, best first, each with its index in `StreamsModel::items`.
    pub rows: Vec<(usize, &'a StreamRow)>,
}

/// Qualities in the order the filter pills show them.
const QUALITIES: [&str; 4] = ["4K", "1080p", "720p", "480p"];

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
    /// The prepared stream is a web page and Settings say to ask first (in a toast).
    External(Url),
    /// A quality pill was clicked; `None` is "All".
    Filter(Option<String>),
    /// A tab was clicked.
    Tab(Tab),
    /// Something on the Subtitles tab.
    Subtitles(SubMsg),
    /// Another order was picked.
    Sort(StreamSort),
    /// An addon's header was clicked: fold its streams away, or open them.
    ToggleGroup(String),
}

/// How the streams of each addon are ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamSort {
    /// The engine's ranking (preferences, quality, health).
    #[default]
    Best,
    /// Highest resolution first, the ranking after that.
    Quality,
    /// Largest file first.
    Largest,
    /// Smallest file first.
    Smallest,
    /// Most seeders first.
    Seeders,
}

impl StreamSort {
    /// Every order, as the menu lists them.
    pub const ALL: [Self; 5] = [
        Self::Best,
        Self::Quality,
        Self::Largest,
        Self::Smallest,
        Self::Seeders,
    ];

    /// The name in the sort control.
    pub fn label(self) -> &'static str {
        match self {
            Self::Best => "Best match",
            Self::Quality => "Quality",
            Self::Largest => "Largest",
            Self::Smallest => "Smallest",
            Self::Seeders => "Seeders",
        }
    }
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
    /// Only streams of this quality are drawn; `None` draws all.
    filter: Option<String>,
    names: BTreeMap<ProviderId, String>,
    tab: Tab,
    subtitles: SubtitlesPanel,
    /// The order inside each addon's group.
    sort: StreamSort,
    /// Addons whose streams are folded away.
    collapsed: BTreeSet<String>,
}

impl StreamsModel {
    /// A panel for `video`, called `title` in the header. `show_unsupported` opens the
    /// streams this build cannot play from the start (a setting).
    pub fn new(video: VideoRef, title: String, show_unsupported: bool) -> Self {
        Self {
            video,
            title,
            items: Vec::new(),
            unsupported: Vec::new(),
            statuses: Vec::new(),
            complete: false,
            show_unsupported,
            why: Why::Closed,
            play: Play::Idle,
            filter: None,
            names: BTreeMap::new(),
            tab: Tab::Streams,
            subtitles: SubtitlesPanel::default(),
            sort: StreamSort::Best,
            collapsed: BTreeSet::new(),
        }
    }

    /// The order inside each addon's group.
    pub fn sort(&self) -> StreamSort {
        self.sort
    }

    /// The open tab.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The Subtitles tab.
    pub fn subtitles(&self) -> &SubtitlesPanel {
        &self.subtitles
    }

    /// Takes a new snapshot of the subtitles query. Returns false when nothing changed.
    pub fn apply_subtitles(&mut self, view: &SubtitlesView) -> bool {
        self.subtitles.apply(view, &self.names)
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

    /// The qualities among the playable streams, best first: the filter pills.
    pub fn qualities(&self) -> Vec<&'static str> {
        QUALITIES
            .into_iter()
            .filter(|quality| {
                self.items
                    .iter()
                    .any(|row| row.quality.as_deref() == Some(*quality))
            })
            .collect()
    }

    /// How many playable streams a quality pill keeps; `None` is "All".
    pub fn quality_count(&self, quality: Option<&str>) -> usize {
        self.items
            .iter()
            .filter(|row| quality.is_none_or(|quality| row.quality.as_deref() == Some(quality)))
            .count()
    }

    /// The selected quality; `None` is "All".
    pub fn filter(&self) -> Option<&str> {
        self.filter.as_deref()
    }

    /// The playable streams of the selected quality, grouped by addon. Groups come in the
    /// order of their best stream, so the engine's best match leads.
    pub fn groups(&self) -> Vec<StreamGroup<'_>> {
        let mut groups: Vec<StreamGroup<'_>> = Vec::new();
        let shown = self.items.iter().enumerate().filter(|(_, row)| {
            self.filter
                .as_ref()
                .is_none_or(|quality| row.quality.as_ref() == Some(quality))
        });
        for (index, row) in shown {
            let found = groups.iter().position(|group| group.addon == row.source);
            match found.and_then(|at| groups.get_mut(at)) {
                Some(group) => group.rows.push((index, row)),
                None => groups.push(StreamGroup {
                    addon: &row.source,
                    rows: vec![(index, row)],
                }),
            }
        }
        // Inside a group, the chosen order; ties keep the engine's ranking (the sort is
        // stable and the rows come ranked).
        for group in &mut groups {
            match self.sort {
                StreamSort::Best => {}
                StreamSort::Quality => {
                    group
                        .rows
                        .sort_by_key(|(_, row)| std::cmp::Reverse(row.height));
                }
                StreamSort::Largest => group
                    .rows
                    .sort_by_key(|(_, row)| std::cmp::Reverse(row.size_bytes.unwrap_or(0))),
                StreamSort::Smallest => group
                    .rows
                    .sort_by_key(|(_, row)| row.size_bytes.unwrap_or(u64::MAX)),
                StreamSort::Seeders => group
                    .rows
                    .sort_by_key(|(_, row)| std::cmp::Reverse(row.seeders.unwrap_or(0))),
            }
        }
        groups
    }

    /// How many addons offered the playable streams.
    pub fn addon_count(&self) -> usize {
        let mut addons: Vec<&str> = Vec::new();
        for row in &self.items {
            if !addons.contains(&row.source.as_str()) {
                addons.push(&row.source);
            }
        }
        addons.len()
    }

    /// The lines of the streams list, in order. The view draws only those in sight, so
    /// hundreds of streams stay smooth.
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries = vec![Entry::Top];
        for group in self.groups() {
            let collapsed = self.collapsed.contains(group.addon);
            entries.push(Entry::Group {
                addon: group.addon.to_owned(),
                count: group.rows.len(),
                collapsed,
            });
            if !collapsed {
                entries.extend(group.rows.iter().map(|(index, _)| Entry::Stream(*index)));
            }
        }
        if !self.unsupported.is_empty() {
            entries.push(Entry::UnsupportedToggle(self.unsupported.len()));
            if self.show_unsupported {
                entries.extend((0..self.unsupported.len()).map(Entry::Unsupported));
            }
        }
        entries.push(Entry::Statuses);
        entries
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
                    subtitle: self.subtitles.picked(),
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
                self.filter = None;
                Action::ReloadStreams
            }
            Msg::Filter(quality) => {
                self.filter = quality;
                Action::None
            }
            Msg::Tab(tab) => {
                self.tab = tab;
                Action::None
            }
            Msg::Subtitles(msg) => self.subtitles.update(msg),
            Msg::Sort(sort) => {
                self.sort = sort;
                Action::None
            }
            Msg::ToggleGroup(addon) => {
                if !self.collapsed.remove(&addon) {
                    self.collapsed.insert(addon);
                }
                Action::None
            }
            Msg::External(url) => {
                if !matches!(self.play, Play::Preparing(_)) {
                    return Action::None;
                }
                self.play = Play::Idle;
                Action::Confirm {
                    text: "This stream is a web page, not a video. Open it in your browser?"
                        .to_owned(),
                    yes: "Open in browser".to_owned(),
                    danger: false,
                    then: Box::new(Action::OpenLink(url)),
                }
            }
            Msg::Played(result) => {
                if !matches!(self.play, Play::Preparing(_)) {
                    return Action::None;
                }
                self.play = Play::Idle;
                match result {
                    Ok(text) => Action::Notify { error: false, text },
                    Err(text) => Action::Notify {
                        error: true,
                        text: format!("Could not play: {text}"),
                    },
                }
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
            0 => name.clone(),
            others => format!("{name} +{others}"),
        };
        let quality = stream.attrs.resolution.and_then(quality_of);
        StreamRow {
            id: stream.id.clone(),
            title,
            detail,
            tags: tags(ranked),
            size: stream
                .attrs
                .size_bytes
                .or(stream.hints.video_size)
                .map(human_size),
            addon,
            source: name,
            quality,
            reasons: ranked
                .reasons
                .iter()
                .map(|reason| format!("{} {:+}", reason.label, reason.points))
                .collect(),
            unsupported: ranked.unsupported.as_ref().map(unsupported_text),
            size_bytes: stream.attrs.size_bytes.or(stream.hints.video_size),
            seeders: stream.attrs.seeders,
            height: match stream.attrs.resolution {
                Some(Resolution::P480) => 480,
                Some(Resolution::P720) => 720,
                Some(Resolution::P1080) => 1080,
                Some(Resolution::P2160) => 2160,
                _ => 0,
            },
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
    // Audio (engine decision 050): `DD+ Atmos`, `TrueHD`, `Atmos`, then `5.1`.
    let format = attrs.audio.and_then(audio_label);
    match (format, attrs.atmos) {
        (Some(format), true) => tags.push(format!("{format} Atmos")),
        (Some(format), false) => tags.push(format.to_owned()),
        (None, true) => tags.push("Atmos".to_owned()),
        (None, false) => {}
    }
    if let Some(channels) = attrs.channels.and_then(channels_label) {
        tags.push(channels.to_owned());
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

/// How a stream row names an audio format.
fn audio_label(format: AudioFormat) -> Option<&'static str> {
    Some(match format {
        AudioFormat::TrueHd => "TrueHD",
        AudioFormat::DtsX => "DTS:X",
        AudioFormat::DtsHdMa => "DTS-HD MA",
        AudioFormat::Dts => "DTS",
        AudioFormat::Eac3 => "DD+",
        AudioFormat::Ac3 => "DD",
        AudioFormat::Flac => "FLAC",
        AudioFormat::Aac => "AAC",
        AudioFormat::Opus => "Opus",
        AudioFormat::Mp3 => "MP3",
        _ => return None,
    })
}

/// How a stream row names a channel layout.
fn channels_label(channels: AudioChannels) -> Option<&'static str> {
    Some(match channels {
        AudioChannels::Mono => "1.0",
        AudioChannels::Stereo => "2.0",
        AudioChannels::Surround51 => "5.1",
        AudioChannels::Surround71 => "7.1",
        _ => return None,
    })
}

/// The quality label of a resolution; none for resolutions without a pill.
fn quality_of(resolution: Resolution) -> Option<String> {
    let label = match resolution {
        Resolution::P480 => "480p",
        Resolution::P720 => "720p",
        Resolution::P1080 => "1080p",
        Resolution::P2160 => "4K",
        _ => return None,
    };
    Some(label.to_owned())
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
        let mut model = StreamsModel::new(video(), "Film".to_owned(), false);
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
        assert_eq!(row.source, "p");
        assert_eq!(row.quality.as_deref(), Some("1080p"));
        assert_eq!(row.facts(), "HEVC");
        assert_eq!(row.size.as_deref(), Some("1.4 GB"));
        assert_eq!(row.reasons, vec!["resolution 1080p +30"]);
    }

    fn from(id: &str, provider: &str, resolution: Resolution) -> RankedStream {
        let mut stream = ranked(id, None);
        stream.stream.provider = ProviderId::new(provider);
        stream.stream.attrs.resolution = Some(resolution);
        stream
    }

    #[test]
    fn streams_group_by_addon_in_rank_order_and_filter_by_quality() {
        let mut model = model_with(&view(
            vec![
                from("a", "p", Resolution::P1080),
                from("b", "q", Resolution::P2160),
                from("c", "p", Resolution::P720),
            ],
            Vec::new(),
            true,
        ));
        assert_eq!(model.qualities(), ["4K", "1080p", "720p"]);
        assert_eq!(model.addon_count(), 2);
        let heads: Vec<(&str, Vec<usize>)> = model
            .groups()
            .iter()
            .map(|group| (group.addon, group.rows.iter().map(|(i, _)| *i).collect()))
            .collect();
        assert_eq!(heads, [("p", vec![0, 2]), ("q", vec![1])]);
        model.update(Msg::Filter(Some("4K".to_owned())));
        let groups = model.groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(model.filter(), Some("4K"));
        // Play keeps using the index into all streams, whatever the filter.
        assert_eq!(
            model.update(Msg::Play(1)),
            Action::Play {
                stream: StreamId::new("b"),
                video: video(),
                subtitle: None,
            }
        );
    }

    #[test]
    fn each_group_can_be_sorted_and_folded() {
        let mut big = from("big", "p", Resolution::P1080);
        big.stream.attrs.size_bytes = Some(9_000_000_000);
        big.stream.attrs.seeders = Some(3);
        let mut small = from("small", "p", Resolution::P2160);
        small.stream.attrs.size_bytes = Some(1_000_000_000);
        small.stream.attrs.seeders = Some(80);
        let mut unknown = from("unknown", "p", Resolution::P720);
        unknown.stream.attrs.size_bytes = None;
        let mut model = model_with(&view(vec![unknown, big, small], Vec::new(), true));
        let order = |model: &StreamsModel| -> Vec<String> {
            model.groups()[0]
                .rows
                .iter()
                .map(|(_, row)| row.id.to_string())
                .collect()
        };
        assert_eq!(
            order(&model),
            ["unknown", "big", "small"],
            "the engine's order"
        );
        model.update(Msg::Sort(StreamSort::Quality));
        assert_eq!(order(&model), ["small", "big", "unknown"]);
        model.update(Msg::Sort(StreamSort::Largest));
        assert_eq!(order(&model), ["big", "small", "unknown"]);
        model.update(Msg::Sort(StreamSort::Smallest));
        assert_eq!(order(&model), ["small", "big", "unknown"]);
        model.update(Msg::Sort(StreamSort::Seeders));
        assert_eq!(order(&model), ["small", "big", "unknown"]);
        assert_eq!(model.sort(), StreamSort::Seeders);

        let addon = model.items()[0].source.clone();
        model.update(Msg::ToggleGroup(addon.clone()));
        assert_eq!(
            model.entries(),
            vec![
                Entry::Top,
                Entry::Group {
                    addon: addon.clone(),
                    count: 3,
                    collapsed: true
                },
                Entry::Statuses,
            ]
        );
        model.update(Msg::ToggleGroup(addon));
        assert_eq!(
            model.entries().len(),
            6,
            "open again: header and three streams"
        );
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
    fn the_list_has_a_line_per_group_and_stream() {
        let reason = Unsupported::NeedsResolver {
            kind: "torrent".to_owned(),
        };
        let mut model = model_with(&view(
            vec![ranked("a", None), ranked("b", None)],
            vec![ranked("t", Some(reason))],
            true,
        ));
        let group = Entry::Group {
            addon: model.items()[0].source.clone(),
            count: 2,
            collapsed: false,
        };
        assert_eq!(
            model.entries(),
            vec![
                Entry::Top,
                group.clone(),
                Entry::Stream(0),
                Entry::Stream(1),
                Entry::UnsupportedToggle(1),
                Entry::Statuses,
            ]
        );
        model.update(Msg::ToggleUnsupported);
        assert_eq!(
            model.entries(),
            vec![
                Entry::Top,
                group,
                Entry::Stream(0),
                Entry::Stream(1),
                Entry::UnsupportedToggle(1),
                Entry::Unsupported(0),
                Entry::Statuses,
            ]
        );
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
                subtitle: None,
            }
        );
        assert_eq!(model.update(Msg::Play(0)), Action::None);
        assert_eq!(
            model.update(Msg::Played(Ok("Opened in mpv.".to_owned()))),
            Action::Notify {
                error: false,
                text: "Opened in mpv.".to_owned(),
            }
        );
        assert_eq!(model.play(), &Play::Idle);
        assert_eq!(model.update(Msg::Play(9)), Action::None);
    }

    fn subtitle(url: &str, lang: &str, provider: Option<&str>) -> SubtitleCandidate {
        SubtitleCandidate {
            url: Url::parse(url).unwrap(),
            lang: duckly::model::LangTag::new(lang),
            origin: SubOrigin::Provider,
            provider: provider.map(ProviderId::new),
        }
    }

    fn subtitles_view(items: Vec<SubtitleCandidate>, complete: bool) -> SubtitlesView {
        SubtitlesView {
            items,
            outcomes: Vec::new(),
            complete,
        }
    }

    #[test]
    fn subtitles_are_named_by_language_and_addon() {
        let mut model = model_with(&view(Vec::new(), Vec::new(), true));
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("os"), "OpenSubtitles".to_owned());
        model.set_names(names);
        assert!(!model.subtitles().loaded());
        let found = vec![
            subtitle("https://s.test/1.srt", "eng", Some("os")),
            subtitle("https://s.test/2.srt", "sr", Some("os")),
            subtitle("https://s.test/3.srt", "en", None),
            subtitle("https://s.test/4.srt", "xyz", Some("other")),
        ];
        assert!(model.apply_subtitles(&subtitles_view(found.clone(), true)));
        let rows = model.subtitles().rows();
        assert_eq!(rows[0].language, "English");
        assert_eq!(rows[0].addon, "OpenSubtitles");
        assert_eq!(rows[2].addon, "Unknown addon");
        assert_eq!(rows[3].language, "XYZ");
        assert_eq!(rows[3].addon, "other");
        assert_eq!(
            model.subtitles().languages(),
            vec![
                ("English".to_owned(), 2),
                ("Serbian".to_owned(), 1),
                ("XYZ".to_owned(), 1)
            ]
        );
        let english: Vec<usize> = model
            .subtitles()
            .in_language("English")
            .iter()
            .map(|(i, _)| *i)
            .collect();
        assert_eq!(english, vec![0, 2]);
        // The best language starts open; a click opens or closes one.
        assert!(model.subtitles().is_open("English"));
        assert!(!model.subtitles().is_open("Serbian"));
        model.update(Msg::Subtitles(SubMsg::ToggleLanguage("Serbian".to_owned())));
        model.update(Msg::Subtitles(SubMsg::ToggleLanguage("English".to_owned())));
        assert!(model.subtitles().is_open("Serbian"));
        assert!(!model.subtitles().is_open("English"));
        assert_eq!(
            model.subtitles().sources(),
            vec!["OpenSubtitles", "Unknown addon", "other"]
        );
        // The same snapshot again asks for no redraw.
        assert!(!model.apply_subtitles(&subtitles_view(found, true)));
    }

    #[test]
    fn a_picked_subtitle_goes_with_play_and_a_second_click_drops_it() {
        let mut model = model_with(&view(vec![ranked("a", None)], Vec::new(), true));
        model.apply_subtitles(&subtitles_view(
            vec![subtitle("https://s.test/1.srt", "eng", Some("os"))],
            true,
        ));
        model.update(Msg::Tab(Tab::Subtitles));
        assert_eq!(model.tab(), Tab::Subtitles);
        model.update(Msg::Subtitles(SubMsg::Pick(0)));
        assert!(model.subtitles().is_picked(&model.subtitles().rows()[0]));
        assert!(model.subtitles().has_pick("English"));
        assert_eq!(
            model.subtitles().picked_label().as_deref(),
            Some("English · os")
        );
        let Action::Play { subtitle, .. } = model.update(Msg::Play(0)) else {
            panic!("play");
        };
        let picked = subtitle.unwrap();
        assert_eq!(picked.url.as_str(), "https://s.test/1.srt");
        assert_eq!(picked.lang, "eng");
        model.update(Msg::Subtitles(SubMsg::Pick(0)));
        assert_eq!(model.subtitles().picked(), None);
        model.update(Msg::Subtitles(SubMsg::Pick(0)));
        model.update(Msg::Subtitles(SubMsg::Automatic));
        assert_eq!(model.subtitles().picked(), None);
    }

    #[test]
    fn subtitles_have_their_own_why_and_refresh() {
        let mut model = model_with(&view(Vec::new(), Vec::new(), true));
        model.apply_subtitles(&subtitles_view(Vec::new(), false));
        assert_eq!(model.update(Msg::Subtitles(SubMsg::Retry)), Action::None);
        model.apply_subtitles(&subtitles_view(Vec::new(), true));
        assert_eq!(
            model.update(Msg::Subtitles(SubMsg::Why)),
            Action::ExplainSubtitles
        );
        assert_eq!(model.update(Msg::Subtitles(SubMsg::Why)), Action::None);
        model.update(Msg::Subtitles(SubMsg::WhyArrived("os: 0".to_owned())));
        assert_eq!(model.subtitles().why(), &Why::Open("os: 0".to_owned()));
        assert_eq!(
            model.update(Msg::Subtitles(SubMsg::Retry)),
            Action::ReloadSubtitles
        );
        assert!(!model.subtitles().loaded());
        // The streams' Why is separate.
        assert_eq!(model.why(), &Why::Closed);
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
        assert_eq!(model.update(Msg::Retry), Action::ReloadStreams);
        assert_eq!(model.phase(), Phase::Looking);
    }

    #[test]
    fn a_web_page_stream_asks_before_it_opens() {
        let mut model = model_with(&view(vec![ranked("a", None)], Vec::new(), true));
        model.update(Msg::Play(0));
        let page = Url::parse("https://page.invalid/watch").unwrap();
        let Action::Confirm { then, danger, .. } = model.update(Msg::External(page.clone())) else {
            panic!("a web page should ask first");
        };
        assert!(!danger);
        assert_eq!(*then, Action::OpenLink(page.clone()));
        assert_eq!(model.play(), &Play::Idle);
        // Nothing is asked when nothing was being prepared.
        assert_eq!(model.update(Msg::External(page)), Action::None);
    }

    #[test]
    fn audio_reads_like_the_design() {
        let mut stream = ranked("a", None);
        stream.stream.attrs.hdr = Some(Hdr::Hdr10);
        stream.stream.attrs.audio = Some(AudioFormat::Eac3);
        stream.stream.attrs.atmos = true;
        stream.stream.attrs.channels = Some(AudioChannels::Surround51);
        let model = model_with(&view(vec![stream], Vec::new(), true));
        assert_eq!(model.items()[0].facts(), "HDR10 · HEVC · DD+ Atmos · 5.1");
        let mut atmos_only = ranked("b", None);
        atmos_only.stream.attrs.atmos = true;
        let model = model_with(&view(vec![atmos_only], Vec::new(), true));
        assert_eq!(model.items()[0].facts(), "HEVC · Atmos");
    }

    #[test]
    fn unsupported_streams_can_start_open() {
        let model = StreamsModel::new(video(), "Film".to_owned(), true);
        assert!(model.showing_unsupported());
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
