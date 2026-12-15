//! Presentation model of the detail screen. Pure.

use std::collections::{BTreeMap, HashMap};

use duckly::model::{ProviderId, Url, VideoRef};
use duckly::protocol::{Command, Loadable, MetaView, ProgressView};

use crate::action::Action;
use crate::outcomes::{self, Status};

/// One episode of a series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    /// What to ask streams for.
    pub video: VideoRef,
    /// Season; 0 when the addon did not say (shown as "Specials").
    pub season: u32,
    /// Episode number, if known.
    pub episode: Option<u32>,
    /// Display title.
    pub title: String,
    /// Short description.
    pub overview: Option<String>,
    /// Still from the episode; the image itself comes from the engine.
    pub thumbnail: Option<Url>,
}

/// The episode after the one playing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextEpisode {
    /// What to ask streams for.
    pub video: VideoRef,
    /// The streams panel's title: `Show · S1E3 Name`.
    pub title: String,
    /// The player's card: `S1 E3 · Name`.
    pub label: String,
}

/// What the screen shows once loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    /// Display title.
    pub title: String,
    /// Long description.
    pub description: Option<String>,
    /// Genres.
    pub genres: Vec<String>,
    /// Release year and runtime text, as sent by the addon.
    pub facts: Vec<String>,
    /// Rating text as sent by the addon, e.g. `7.8`.
    pub rating: Option<String>,
    /// Cast members.
    pub cast: Vec<String>,
    /// Directors.
    pub directors: Vec<String>,
    /// Episodes, ordered by season and number. Empty for a movie.
    pub episodes: Vec<Episode>,
    /// Name of the addon the details came from.
    pub source: String,
    /// The video to play when there are no episodes (a movie).
    pub movie: Option<VideoRef>,
    /// Poster address; the image itself comes from the engine.
    pub poster: Option<Url>,
    /// Background address; drawn behind the title (the poster stands in without one).
    pub background: Option<Url>,
    /// The first trailer: a YouTube page the engine built from a checked id (engine
    /// decision 051), opened in the browser.
    pub trailer: Option<Url>,
}

/// How far a video was watched (engine decision 054).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Watch {
    /// Never started.
    #[default]
    New,
    /// Started; how far in percent, when the length is known.
    Started(Option<u8>),
    /// Watched to the end, or marked so.
    Watched,
}

impl Watch {
    fn of(watched: bool, position_ms: u64, duration_ms: Option<u64>) -> Self {
        if watched {
            return Self::Watched;
        }
        if position_ms == 0 {
            return Self::New;
        }
        let percent = duration_ms.filter(|d| *d > 0).map(|duration| {
            let percent = position_ms.saturating_mul(100) / duration;
            u8::try_from(percent.clamp(1, 99)).unwrap_or(99)
        });
        Self::Started(percent)
    }

    /// True once watched to the end.
    pub fn is_watched(self) -> bool {
        self == Self::Watched
    }
}

/// Loading state of the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    /// Waiting for an addon.
    #[default]
    Loading,
    /// No addon could answer.
    Failed(String),
    /// Here it is.
    Ready(Box<Details>),
}

/// User input on the detail screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    /// A season chip was clicked.
    SelectSeason(u32),
    /// An episode of the selected season was clicked.
    OpenEpisode(usize),
    /// Scrolled near the bottom, or "Show more" clicked: draw more episodes.
    MoreEpisodes,
    /// "Try again" after a failed load.
    Retry,
    /// The check on an episode of the selected season: mark it watched, or not.
    ToggleWatched(usize),
    /// Mark the whole selected season watched (`true`) or not.
    MarkSeason(bool),
    /// The movie's "Watched" button.
    ToggleMovieWatched,
}

/// Episodes drawn at first, and added per step. Some anime seasons have hundreds.
pub const EPISODES_STEP: usize = 40;

/// State of the detail screen.
#[derive(Debug, Default)]
pub struct DetailModel {
    state: State,
    season: Option<u32>,
    /// Episodes drawn beyond the first `EPISODES_STEP` of the season.
    extra_episodes: usize,
    statuses: Vec<Status>,
    names: BTreeMap<ProviderId, String>,
    /// The episode whose streams the panel shows.
    selected: Option<VideoRef>,
    /// What was watched, by video id (all videos of one title share the type).
    progress: HashMap<String, Watch>,
    /// The user picked a season (or an episode); the screen stops choosing it.
    season_chosen: bool,
}

impl DetailModel {
    /// What to draw.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Which addon is called what, for status lines.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>) {
        self.names = names;
    }

    /// One line per addon that was asked or skipped.
    pub fn statuses(&self) -> &[Status] {
        &self.statuses
    }

    /// Advice when no installed addon could even be asked for details.
    pub fn hint(&self) -> Option<&'static str> {
        let nobody_asked = self.statuses.iter().all(|status| status.skipped);
        (matches!(self.state, State::Failed(_)) && nobody_asked).then_some(
            "None of your addons offers details for this title. \
             Install one that provides details (meta) for this kind of content.",
        )
    }

    /// Takes a new snapshot from the engine.
    pub fn apply(&mut self, view: &MetaView) {
        self.statuses = outcomes::statuses(&view.outcomes, &self.names);
        self.state = match &view.state {
            Loadable::Idle | Loadable::Loading => State::Loading,
            Loadable::Failed(error) => State::Failed(error.message.clone()),
            Loadable::Ready(details) => {
                let mut episodes: Vec<Episode> = details
                    .videos
                    .iter()
                    .map(|video| Episode {
                        video: VideoRef::new(details.media.content_type.clone(), video.id.clone()),
                        season: video.season.unwrap_or(0),
                        episode: video.episode,
                        title: episode_name(&video.title, &video.id, video.episode),
                        overview: video.overview.clone(),
                        thumbnail: video.thumbnail.clone(),
                    })
                    .collect();
                episodes.sort_by_key(|e| (e.season, e.episode.unwrap_or(u32::MAX)));
                State::Ready(Box::new(Details {
                    title: details.title.clone(),
                    description: details.description.clone(),
                    genres: details.genres.clone(),
                    facts: details
                        .released
                        .map(|date| year_of(date.as_unix_millis()).to_string())
                        .into_iter()
                        .chain(details.runtime_text.clone())
                        .collect(),
                    rating: details
                        .rating_text
                        .as_deref()
                        .map(str::trim)
                        .filter(|rating| !rating.is_empty())
                        .map(str::to_owned),
                    cast: details.cast.clone(),
                    directors: details.directors.clone(),
                    episodes,
                    source: self
                        .names
                        .get(&details.provider)
                        .cloned()
                        .unwrap_or_else(|| details.provider.to_string()),
                    movie: details.videos.is_empty().then(|| details.movie_video()),
                    poster: details.poster.clone(),
                    background: details.background.clone(),
                    trailer: details.trailers.first().map(|trailer| trailer.url.clone()),
                }))
            }
        };
        let seasons = self.seasons();
        let keep = self.season.is_some_and(|s| seasons.contains(&s));
        if !keep {
            self.season = seasons
                .iter()
                .copied()
                .find(|s| *s > 0)
                .or_else(|| seasons.first().copied());
        }
        self.follow_up_next();
    }

    /// Takes what was watched from the engine. True when anything changed.
    pub fn apply_progress(&mut self, view: &ProgressView) -> bool {
        let progress: HashMap<String, Watch> = view
            .videos
            .iter()
            .map(|v| {
                let watch = Watch::of(v.watched, v.position_ms, v.duration_ms);
                (v.video.id.clone(), watch)
            })
            .filter(|(_, watch)| *watch != Watch::New)
            .collect();
        if progress == self.progress {
            return false;
        }
        self.progress = progress;
        self.follow_up_next();
        true
    }

    /// How far a video was watched.
    pub fn watch(&self, video: &VideoRef) -> Watch {
        self.progress.get(&video.id).copied().unwrap_or_default()
    }

    /// The episode to watch next: the first one not watched after the last one that
    /// was watched or started. `None` before anything was watched, or once all were.
    pub fn up_next(&self) -> Option<&Episode> {
        let State::Ready(details) = &self.state else {
            return None;
        };
        let last = details
            .episodes
            .iter()
            .rposition(|e| self.watch(&e.video) != Watch::New)?;
        details
            .episodes
            .iter()
            .skip(last)
            .find(|e| !self.watch(&e.video).is_watched())
    }

    /// True when every episode of the selected season was watched.
    pub fn season_watched(&self) -> bool {
        let episodes = self.season_episodes();
        !episodes.is_empty() && episodes.iter().all(|e| self.watch(&e.video).is_watched())
    }

    /// Opens the season of the episode up next, until the user picks one.
    fn follow_up_next(&mut self) {
        if self.season_chosen {
            return;
        }
        if let Some(season) = self.up_next().map(|e| e.season) {
            if self.season != Some(season) {
                self.season = Some(season);
                self.extra_episodes = 0;
            }
        }
        // Draw far enough down that the episode up next is in the list.
        let Some(up_next) = self.up_next().map(|e| e.video.clone()) else {
            return;
        };
        if let Some(at) = self
            .season_episodes()
            .iter()
            .position(|e| e.video == up_next)
        {
            while EPISODES_STEP.saturating_add(self.extra_episodes) <= at {
                self.extra_episodes = self.extra_episodes.saturating_add(EPISODES_STEP);
            }
        }
    }

    /// Seasons that have episodes, ascending.
    pub fn seasons(&self) -> Vec<u32> {
        let State::Ready(details) = &self.state else {
            return Vec::new();
        };
        let mut seasons: Vec<u32> = details.episodes.iter().map(|e| e.season).collect();
        seasons.sort_unstable();
        seasons.dedup();
        seasons
    }

    /// The season whose episodes are shown.
    pub fn selected_season(&self) -> Option<u32> {
        self.season
    }

    /// The movie's video and title, once its details are in: the root shows its streams
    /// right away. `None` for a series, whose streams wait for an episode.
    pub fn movie_streams(&self) -> Option<(VideoRef, String)> {
        match &self.state {
            State::Ready(details) => details
                .movie
                .clone()
                .map(|video| (video, details.title.clone())),
            _ => None,
        }
    }

    /// True for a series while no episode is picked: there are no streams to show, so
    /// the streams panel stays away.
    pub fn waits_for_episode(&self) -> bool {
        matches!(&self.state, State::Ready(details) if details.movie.is_none())
            && self.selected.is_none()
    }

    /// The episode after `video` in season and number order (the next season's first
    /// after a season's last), for the player's "Next episode": its video, the title the
    /// streams panel shows, and a short label (`S1 E3 · Name`).
    pub fn next_after(&self, video: &VideoRef) -> Option<NextEpisode> {
        let State::Ready(details) = &self.state else {
            return None;
        };
        let at = details.episodes.iter().position(|e| &e.video == video)?;
        let next = details.episodes.get(at.checked_add(1)?)?;
        let label = match next.episode {
            Some(number) => format!("S{} E{number} · {}", next.season, next.title),
            None => next.title.clone(),
        };
        Some(NextEpisode {
            video: next.video.clone(),
            title: episode_title(&details.title, next),
            label,
        })
    }

    /// The episode whose streams the panel shows now (the next one started from the
    /// player, say).
    pub fn select(&mut self, video: VideoRef) {
        if let State::Ready(details) = &self.state {
            if let Some(episode) = details.episodes.iter().find(|e| e.video == video) {
                self.season = Some(episode.season);
                self.season_chosen = true;
            }
        }
        self.selected = Some(video);
    }

    /// True for the episode whose streams the panel shows.
    pub fn is_selected(&self, episode: &Episode) -> bool {
        self.selected.as_ref() == Some(&episode.video)
    }

    /// Episodes of the selected season.
    pub fn visible_episodes(&self) -> Vec<&Episode> {
        let shown = EPISODES_STEP.saturating_add(self.extra_episodes);
        self.season_episodes().into_iter().take(shown).collect()
    }

    /// Episodes of the selected season not drawn yet.
    pub fn hidden_episodes(&self) -> usize {
        self.season_episodes()
            .len()
            .saturating_sub(self.visible_episodes().len())
    }

    fn season_episodes(&self) -> Vec<&Episode> {
        match (&self.state, self.season) {
            (State::Ready(details), Some(season)) => details
                .episodes
                .iter()
                .filter(|e| e.season == season)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Answers a user input.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::SelectSeason(season) => {
                if self.seasons().contains(&season) {
                    self.season = Some(season);
                    self.extra_episodes = 0;
                    self.season_chosen = true;
                }
                Action::None
            }
            Msg::ToggleWatched(index) => {
                let Some(video) = self.visible_episodes().get(index).map(|e| e.video.clone())
                else {
                    return Action::None;
                };
                let watched = !self.watch(&video).is_watched();
                Action::Dispatch(Command::MarkWatched { video, watched })
            }
            Msg::MarkSeason(watched) => {
                let videos: Vec<VideoRef> = self
                    .season_episodes()
                    .into_iter()
                    .filter(|e| self.watch(&e.video).is_watched() != watched)
                    .map(|e| e.video.clone())
                    .collect();
                if videos.is_empty() {
                    return Action::None;
                }
                Action::Dispatch(Command::MarkWatchedMany { videos, watched })
            }
            Msg::ToggleMovieWatched => {
                let State::Ready(details) = &self.state else {
                    return Action::None;
                };
                let Some(video) = details.movie.clone() else {
                    return Action::None;
                };
                let watched = !self.watch(&video).is_watched();
                Action::Dispatch(Command::MarkWatched { video, watched })
            }
            Msg::Retry => {
                if !matches!(self.state, State::Failed(_)) {
                    return Action::None;
                }
                self.state = State::Loading;
                Action::Reload
            }
            Msg::MoreEpisodes => {
                if self.hidden_episodes() > 0 {
                    self.extra_episodes = self.extra_episodes.saturating_add(EPISODES_STEP);
                }
                Action::None
            }
            Msg::OpenEpisode(index) => {
                let State::Ready(details) = &self.state else {
                    return Action::None;
                };
                let Some((video, title)) = self.visible_episodes().get(index).map(|episode| {
                    (
                        episode.video.clone(),
                        episode_title(&details.title, episode),
                    )
                }) else {
                    return Action::None;
                };
                self.selected = Some(video.clone());
                Action::ShowStreams { video, title }
            }
        }
    }
}

/// Calendar year (UTC) of a Unix time in milliseconds. Civil-from-days (H. Hinnant),
/// exact for every date, no clock and no time zone database needed.
fn year_of(unix_millis: i64) -> i64 {
    let days = unix_millis.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let year = yoe + era * 400;
    // Months are counted from March, so January and February belong to the next year.
    if mp >= 10 { year + 1 } else { year }
}

/// `Show · S1E2 Pilot`, or without the numbers when the addon gave none.
/// An episode's name as the list shows it. When the addon sent none, the engine passes
/// the video id (`tt1:1:2`) as its title; "Episode 2" reads better.
fn episode_name(title: &str, id: &str, number: Option<u32>) -> String {
    let title = title.trim();
    if !title.is_empty() && title != id {
        return title.to_owned();
    }
    number.map_or_else(
        || "Episode".to_owned(),
        |number| format!("Episode {number}"),
    )
}

fn episode_title(show: &str, episode: &Episode) -> String {
    match episode.episode {
        Some(number) => format!("{show} · S{}E{number} {}", episode.season, episode.title),
        None => format!("{show} · {}", episode.title),
    }
}

#[cfg(test)]
mod tests {
    use duckly::model::{ContentType, MediaDetails, MediaRef, ProviderId, VideoEntry};
    use duckly::protocol::{ApiError, ErrorCode};

    use super::*;

    fn episode(season: Option<u32>, number: u32) -> VideoEntry {
        let mut video = VideoEntry::new(format!("s:{season:?}:{number}"), format!("Ep {number}"));
        video.season = season;
        video.episode = Some(number);
        video
    }

    fn series_view(videos: Vec<VideoEntry>) -> MetaView {
        let media = MediaRef::new(ContentType::series(), "s");
        let mut details = MediaDetails::new(media, "Show", ProviderId::new("p"));
        details.videos = videos;
        details.runtime_text = Some("45 min".to_owned());
        MetaView {
            state: Loadable::Ready(Box::new(details)),
            outcomes: Vec::new(),
        }
    }

    fn model(videos: Vec<VideoEntry>) -> DetailModel {
        let mut model = DetailModel::default();
        model.apply(&series_view(videos));
        model
    }

    fn progress(entries: &[(&str, bool, u64, Option<u64>)]) -> ProgressView {
        ProgressView {
            media: MediaRef::new(ContentType::series(), "s"),
            videos: entries
                .iter()
                .map(
                    |(id, watched, position_ms, duration_ms)| duckly::protocol::VideoProgress {
                        video: VideoRef::new(ContentType::series(), *id),
                        watched: *watched,
                        position_ms: *position_ms,
                        duration_ms: *duration_ms,
                    },
                )
                .collect(),
        }
    }

    #[test]
    fn progress_reads_watched_and_started() {
        let mut model = model(vec![episode(Some(1), 1), episode(Some(1), 2)]);
        let view = progress(&[
            ("s:Some(1):1", true, 0, None),
            ("s:Some(1):2", false, 30_000, Some(60_000)),
        ]);
        assert!(model.apply_progress(&view));
        assert!(!model.apply_progress(&view));
        let episodes = model.visible_episodes();
        assert_eq!(model.watch(&episodes[0].video), Watch::Watched);
        assert_eq!(model.watch(&episodes[1].video), Watch::Started(Some(50)));
    }

    #[test]
    fn up_next_follows_the_last_watched() {
        let mut model = model(vec![
            episode(Some(1), 1),
            episode(Some(1), 2),
            episode(Some(2), 1),
        ]);
        assert!(model.up_next().is_none());
        model.apply_progress(&progress(&[("s:Some(1):2", true, 0, None)]));
        let next = model.up_next().map(|e| e.video.id.clone());
        assert_eq!(next.as_deref(), Some("s:Some(2):1"));
        // The screen opens that season, until the user picks one.
        assert_eq!(model.selected_season(), Some(2));
        model.update(Msg::SelectSeason(1));
        model.apply_progress(&progress(&[("s:Some(1):1", true, 0, None)]));
        assert_eq!(model.selected_season(), Some(1));
    }

    #[test]
    fn marking_a_season_skips_episodes_already_so() {
        let mut model = model(vec![episode(Some(1), 1), episode(Some(1), 2)]);
        model.apply_progress(&progress(&[("s:Some(1):1", true, 0, None)]));
        assert!(!model.season_watched());
        let Action::Dispatch(Command::MarkWatchedMany { videos, watched }) =
            model.update(Msg::MarkSeason(true))
        else {
            panic!("expected MarkWatchedMany");
        };
        assert!(watched);
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].id, "s:Some(1):2");
    }

    #[test]
    fn the_check_toggles_an_episode() {
        let mut model = model(vec![episode(Some(1), 1)]);
        model.apply_progress(&progress(&[("s:Some(1):1", true, 0, None)]));
        assert!(matches!(
            model.update(Msg::ToggleWatched(0)),
            Action::Dispatch(Command::MarkWatched { watched: false, .. })
        ));
    }

    #[test]
    fn starts_loading() {
        let model = DetailModel::default();
        assert_eq!(model.state(), &State::Loading);
        assert!(model.seasons().is_empty());
    }

    #[test]
    fn a_movie_has_no_seasons() {
        let model = model(Vec::new());
        assert!(model.seasons().is_empty());
        assert_eq!(model.selected_season(), None);
        assert!(model.visible_episodes().is_empty());
    }

    #[test]
    fn the_first_real_season_is_selected_not_the_specials() {
        let model = model(vec![
            episode(Some(0), 1),
            episode(Some(2), 1),
            episode(Some(1), 2),
            episode(Some(1), 1),
        ]);
        assert_eq!(model.seasons(), vec![0, 1, 2]);
        assert_eq!(model.selected_season(), Some(1));
        let numbers: Vec<_> = model.visible_episodes().iter().map(|e| e.episode).collect();
        assert_eq!(numbers, vec![Some(1), Some(2)]);
    }

    #[test]
    fn selecting_a_season_shows_only_its_episodes() {
        let mut model = model(vec![
            episode(Some(1), 1),
            episode(Some(2), 1),
            episode(Some(2), 2),
        ]);
        assert_eq!(model.update(Msg::SelectSeason(2)), Action::None);
        assert_eq!(model.visible_episodes().len(), 2);
    }

    #[test]
    fn selecting_a_missing_season_is_ignored() {
        let mut model = model(vec![episode(Some(1), 1)]);
        model.update(Msg::SelectSeason(9));
        assert_eq!(model.selected_season(), Some(1));
    }

    #[test]
    fn a_refresh_keeps_the_selected_season() {
        let videos = vec![episode(Some(1), 1), episode(Some(2), 1)];
        let mut model = model(videos.clone());
        model.update(Msg::SelectSeason(2));
        model.apply(&series_view(videos));
        assert_eq!(model.selected_season(), Some(2));
    }

    #[test]
    fn a_series_waits_for_an_episode_and_a_movie_does_not() {
        let mut series = model(vec![episode(Some(1), 1)]);
        assert!(series.waits_for_episode());
        series.update(Msg::OpenEpisode(0));
        assert!(!series.waits_for_episode());
        assert!(!model(Vec::new()).waits_for_episode());
        assert!(!DetailModel::default().waits_for_episode());
    }

    #[test]
    fn episodes_without_a_season_land_in_specials() {
        let model = model(vec![episode(None, 1)]);
        assert_eq!(model.seasons(), vec![0]);
        assert_eq!(model.selected_season(), Some(0));
    }

    #[test]
    fn facts_come_from_runtime_and_the_rating_stands_apart() {
        let model = model(Vec::new());
        assert!(matches!(model.state(), State::Ready(d) if d.facts == ["45 min"]));
        let media = MediaRef::new(ContentType::movie(), "m");
        let mut details = MediaDetails::new(media, "Film", ProviderId::new("p"));
        details.rating_text = Some(" 7.8 ".to_owned());
        let mut rated = DetailModel::default();
        rated.apply(&MetaView {
            state: Loadable::Ready(Box::new(details)),
            outcomes: Vec::new(),
        });
        assert!(
            matches!(rated.state(), State::Ready(d) if d.rating.as_deref() == Some("7.8") && d.facts.is_empty())
        );
    }

    #[test]
    fn a_hint_when_every_addon_was_skipped() {
        use duckly::protocol::{AddonOutcome, SkipReason, TargetOutcome};
        let mut model = DetailModel::default();
        model.apply(&MetaView {
            state: Loadable::Failed(ApiError::new(ErrorCode::NotFound, "none")),
            outcomes: vec![TargetOutcome {
                provider: ProviderId::new("p"),
                target: "meta".to_owned(),
                outcome: AddonOutcome::Skipped(SkipReason::Disabled),
            }],
        });
        assert!(model.hint().is_some());
        assert_eq!(model.statuses().len(), 1);
    }

    #[test]
    fn no_hint_when_an_addon_failed() {
        use duckly::model::FailureKind;
        use duckly::protocol::{AddonOutcome, TargetOutcome};
        let mut model = DetailModel::default();
        model.apply(&MetaView {
            state: Loadable::Failed(ApiError::new(ErrorCode::ProviderFailed, "down")),
            outcomes: vec![TargetOutcome {
                provider: ProviderId::new("p"),
                target: "meta".to_owned(),
                outcome: AddonOutcome::Failed {
                    kind: FailureKind::Cancelled,
                    elapsed: None,
                },
            }],
        });
        assert_eq!(model.hint(), None);
    }

    #[test]
    fn the_source_is_named() {
        let mut model = DetailModel::default();
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("p"), "Sample".to_owned());
        model.set_names(names);
        model.apply(&series_view(Vec::new()));
        assert!(matches!(model.state(), State::Ready(d) if d.source == "Sample"));
    }

    #[test]
    fn the_first_trailer_is_offered() {
        let media = MediaRef::new(ContentType::movie(), "m");
        let mut details = MediaDetails::new(media, "Film", ProviderId::new("p"));
        let mut with_trailer = DetailModel::default();
        with_trailer.apply(&MetaView {
            state: Loadable::Ready(Box::new(details.clone())),
            outcomes: Vec::new(),
        });
        assert!(matches!(with_trailer.state(), State::Ready(d) if d.trailer.is_none()));
        details.trailers = duckly::model::Trailer::youtube("dQw4w9WgXcQ", None)
            .into_iter()
            .collect();
        with_trailer.apply(&MetaView {
            state: Loadable::Ready(Box::new(details)),
            outcomes: Vec::new(),
        });
        assert!(matches!(
            with_trailer.state(),
            State::Ready(d) if d.trailer.as_ref().is_some_and(|url| url.as_str().contains("dQw4w9WgXcQ"))
        ));
    }

    #[test]
    fn a_movie_opens_the_streams_of_its_video() {
        let media = MediaRef::new(ContentType::movie(), "m");
        let details = MediaDetails::new(media, "Film", ProviderId::new("p"));
        let mut model = DetailModel::default();
        model.apply(&MetaView {
            state: Loadable::Ready(Box::new(details)),
            outcomes: Vec::new(),
        });
        assert_eq!(
            model.movie_streams(),
            Some((VideoRef::new(ContentType::movie(), "m"), "Film".to_owned()))
        );
    }

    #[test]
    fn an_episode_opens_its_streams_with_a_full_title() {
        let mut model = model(vec![episode(Some(1), 1), episode(Some(1), 2)]);
        assert_eq!(
            model.update(Msg::OpenEpisode(1)),
            Action::ShowStreams {
                video: VideoRef::new(ContentType::series(), "s:Some(1):2"),
                title: "Show · S1E2 Ep 2".to_owned(),
            }
        );
        let chosen = model.visible_episodes()[1].clone();
        assert!(model.is_selected(&chosen));
        assert_eq!(model.update(Msg::OpenEpisode(9)), Action::None);
        assert_eq!(model.movie_streams(), None);
    }

    #[test]
    fn years_come_out_right_around_the_edges() {
        assert_eq!(year_of(0), 1970);
        assert_eq!(year_of(-1), 1969);
        assert_eq!(year_of(946_684_800_000), 2000); // 2000-01-01T00:00:00Z
        assert_eq!(year_of(951_782_400_000), 2000); // 2000-02-29
        assert_eq!(year_of(1_704_067_199_000), 2023); // 2023-12-31T23:59:59Z
        assert_eq!(year_of(1_704_067_200_000), 2024); // 2024-01-01T00:00:00Z
    }

    #[test]
    fn the_release_year_leads_the_facts() {
        use duckly::model::Timestamp;
        let media = MediaRef::new(ContentType::movie(), "m");
        let mut details = MediaDetails::new(media, "Film", ProviderId::new("p"));
        details.released = Some(Timestamp::from_unix_millis(946_684_800_000));
        details.runtime_text = Some("112 min".to_owned());
        let mut model = DetailModel::default();
        model.apply(&MetaView {
            state: Loadable::Ready(Box::new(details)),
            outcomes: Vec::new(),
        });
        assert!(matches!(model.state(), State::Ready(d) if d.facts == ["2000", "112 min"]));
    }

    #[test]
    fn a_long_season_is_drawn_a_step_at_a_time() {
        let videos = (1..=100).map(|n| episode(Some(1), n)).collect();
        let mut model = model(videos);
        assert_eq!(model.visible_episodes().len(), EPISODES_STEP);
        assert_eq!(model.hidden_episodes(), 100 - EPISODES_STEP);
        model.update(Msg::MoreEpisodes);
        assert_eq!(model.visible_episodes().len(), 2 * EPISODES_STEP);
        model.update(Msg::MoreEpisodes);
        model.update(Msg::MoreEpisodes);
        assert_eq!(model.visible_episodes().len(), 100);
        assert_eq!(model.hidden_episodes(), 0);
    }

    #[test]
    fn another_season_starts_short_again() {
        let mut videos: Vec<VideoEntry> = (1..=60).map(|n| episode(Some(1), n)).collect();
        videos.extend((1..=60).map(|n| episode(Some(2), n)));
        let mut model = model(videos);
        model.update(Msg::MoreEpisodes);
        model.update(Msg::SelectSeason(2));
        assert_eq!(model.visible_episodes().len(), EPISODES_STEP);
    }

    #[test]
    fn retry_only_after_a_failure() {
        let mut model = DetailModel::default();
        assert_eq!(model.update(Msg::Retry), Action::None);
        model.apply(&MetaView {
            state: Loadable::Failed(ApiError::new(ErrorCode::ProviderFailed, "down")),
            outcomes: Vec::new(),
        });
        assert_eq!(model.update(Msg::Retry), Action::Reload);
        assert_eq!(model.state(), &State::Loading);
    }

    #[test]
    fn a_failed_load_shows_the_message() {
        let mut model = DetailModel::default();
        model.apply(&MetaView {
            state: Loadable::Failed(ApiError::new(ErrorCode::NotFound, "gone")),
            outcomes: Vec::new(),
        });
        assert_eq!(model.state(), &State::Failed("gone".to_owned()));
    }

    #[test]
    fn an_episode_without_a_name_is_called_by_its_number() {
        let mut nameless = episode(Some(1), 2);
        nameless.title = nameless.id.clone();
        let model = model(vec![nameless, episode(Some(1), 3)]);
        let titles: Vec<_> = model
            .visible_episodes()
            .iter()
            .map(|e| e.title.clone())
            .collect();
        assert_eq!(titles, vec!["Episode 2", "Ep 3"]);
    }

    #[test]
    fn the_next_episode_follows_into_the_next_season() {
        let model = model(vec![
            episode(Some(2), 1),
            episode(Some(1), 2),
            episode(Some(1), 1),
        ]);
        let video = |id: &str| VideoRef::new(ContentType::series(), id);
        let next = model.next_after(&video("s:Some(1):2")).expect("a next one");
        assert_eq!(next.video, video("s:Some(2):1"));
        assert_eq!(next.label, "S2 E1 · Ep 1");
        assert_eq!(
            model.next_after(&video("s:Some(2):1")),
            None,
            "the last one"
        );
        assert_eq!(model.next_after(&video("other")), None);
    }
}
