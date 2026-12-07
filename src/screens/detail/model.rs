//! Presentation model of the detail screen. Pure.

use std::collections::BTreeMap;

use duckly::model::ProviderId;
use duckly::protocol::{Loadable, MetaView};

use crate::action::Action;
use crate::outcomes::{self, Status};

/// One episode of a series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    /// Season; 0 when the addon did not say (shown as "Specials").
    pub season: u32,
    /// Episode number, if known.
    pub episode: Option<u32>,
    /// Display title.
    pub title: String,
    /// Short description.
    pub overview: Option<String>,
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
    /// Runtime and rating text, as sent by the addon.
    pub facts: Vec<String>,
    /// Cast members.
    pub cast: Vec<String>,
    /// Directors.
    pub directors: Vec<String>,
    /// Episodes, ordered by season and number. Empty for a movie.
    pub episodes: Vec<Episode>,
    /// Name of the addon the details came from.
    pub source: String,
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
}

/// State of the detail screen.
#[derive(Debug, Default)]
pub struct DetailModel {
    state: State,
    season: Option<u32>,
    statuses: Vec<Status>,
    names: BTreeMap<ProviderId, String>,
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
                        season: video.season.unwrap_or(0),
                        episode: video.episode,
                        title: video.title.clone(),
                        overview: video.overview.clone(),
                    })
                    .collect();
                episodes.sort_by_key(|e| (e.season, e.episode.unwrap_or(u32::MAX)));
                State::Ready(Box::new(Details {
                    title: details.title.clone(),
                    description: details.description.clone(),
                    genres: details.genres.clone(),
                    facts: [&details.runtime_text, &details.rating_text]
                        .into_iter()
                        .flatten()
                        .cloned()
                        .collect(),
                    cast: details.cast.clone(),
                    directors: details.directors.clone(),
                    episodes,
                    source: self
                        .names
                        .get(&details.provider)
                        .cloned()
                        .unwrap_or_else(|| details.provider.to_string()),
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

    /// Episodes of the selected season.
    pub fn visible_episodes(&self) -> Vec<&Episode> {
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
                }
                Action::None
            }
        }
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
    fn episodes_without_a_season_land_in_specials() {
        let model = model(vec![episode(None, 1)]);
        assert_eq!(model.seasons(), vec![0]);
        assert_eq!(model.selected_season(), Some(0));
    }

    #[test]
    fn facts_come_from_runtime_and_rating() {
        let model = model(Vec::new());
        assert!(matches!(model.state(), State::Ready(d) if d.facts == ["45 min"]));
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
    fn a_failed_load_shows_the_message() {
        let mut model = DetailModel::default();
        model.apply(&MetaView {
            state: Loadable::Failed(ApiError::new(ErrorCode::NotFound, "gone")),
            outcomes: Vec::new(),
        });
        assert_eq!(model.state(), &State::Failed("gone".to_owned()));
    }
}
