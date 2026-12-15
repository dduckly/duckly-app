//! The Library, ready to draw: continue watching (engine decision 043) and the saved
//! titles (engine decision 047). Pure: it reads the engine's views.

use duckly::model::{MediaRef, Url, VideoRef};
use duckly::protocol::{ContinueView, LibraryView};

/// A saved title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCard {
    /// What it opens.
    pub media: MediaRef,
    /// Display title.
    pub title: String,
    /// Poster address; the image itself comes from the engine.
    pub poster: Option<Url>,
}

/// The tabs of saved titles. The engine keeps one list; the app splits it by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    /// Movies.
    Movies,
    /// Series, and every other kind (anime, channels, TV).
    Series,
}

impl Shelf {
    /// True when `media` belongs on this tab.
    pub fn holds(self, media: &MediaRef) -> bool {
        let movie = media.content_type.as_str() == "movie";
        match self {
            Self::Movies => movie,
            Self::Series => !movie,
        }
    }
}

/// How the Library orders its titles. The engine gives them most recent first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LibrarySort {
    /// As the engine gives them: most recently watched or added first.
    #[default]
    Recent,
    /// The other way round.
    Oldest,
    /// By title, A to Z.
    TitleAz,
    /// By title, Z to A.
    TitleZa,
}

impl LibrarySort {
    /// Every order, as the menu lists them.
    pub const ALL: [Self; 4] = [Self::Recent, Self::Oldest, Self::TitleAz, Self::TitleZa];

    /// The name in the sort control; `watching` is the Continue watching tab, whose
    /// titles are ordered by when they were watched rather than added.
    pub fn label(self, watching: bool) -> &'static str {
        match (self, watching) {
            (Self::Recent, true) => "Recently watched",
            (Self::Recent, false) => "Recently added",
            (Self::Oldest, true) => "Watched longest ago",
            (Self::Oldest, false) => "Added longest ago",
            (Self::TitleAz, _) => "Title A–Z",
            (Self::TitleZa, _) => "Title Z–A",
        }
    }

    /// The order to draw `titles` in, given most recent first: indexes into them.
    /// Titles compare without regard to case; equal ones keep their order.
    pub fn order(self, titles: &[&str]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..titles.len()).collect();
        let key = |index: &usize| {
            titles
                .get(*index)
                .map(|title| title.trim().to_lowercase())
                .unwrap_or_default()
        };
        match self {
            Self::Recent => {}
            Self::Oldest => order.reverse(),
            Self::TitleAz => order.sort_by_cached_key(key),
            Self::TitleZa => {
                order.sort_by_cached_key(key);
                order.reverse();
            }
        }
        order
    }
}

/// The saved titles, most recently added first, as the engine orders them.
pub fn saved(view: &LibraryView) -> Vec<SavedCard> {
    view.items
        .iter()
        .map(|item| SavedCard {
            media: item.media.clone(),
            title: item.title.clone(),
            poster: item.poster.clone(),
        })
        .collect()
}

/// One started, unfinished title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinueCard {
    /// What it opens.
    pub media: MediaRef,
    /// The video started, for "Mark as watched".
    pub video: VideoRef,
    /// Display title.
    pub title: String,
    /// The episode, under the title: `Pilot`.
    pub episode: Option<String>,
    /// The time left, on the right: `42 min left`.
    pub left: Option<String>,
    /// Poster address; the image itself comes from the engine.
    pub poster: Option<Url>,
    /// How much was watched, in thousandths, when the length is known.
    pub progress: Option<u16>,
}

impl ContinueCard {
    /// Watched share as a fraction from 0.0 to 1.0, for the progress bar.
    pub fn fraction(&self) -> Option<f32> {
        self.progress.map(|permille| f32::from(permille) / 1000.0)
    }
}

/// The cards of a continue-watching view, in its order (most recent first).
pub fn cards(view: &ContinueView) -> Vec<ContinueCard> {
    view.items
        .iter()
        .map(|item| {
            let left = item
                .duration_ms
                .and_then(|duration| time_left(item.position_ms, duration));
            let episode = episode_label(item.video_title.as_deref(), &item.video.id);
            ContinueCard {
                media: item.media.clone(),
                video: item.video.clone(),
                title: item.title.clone(),
                episode,
                left,
                poster: item.poster.clone(),
                progress: item
                    .duration_ms
                    .and_then(|duration| permille(item.position_ms, duration)),
            }
        })
        .collect()
}

/// Thousandths of `duration` that `position` covers, at most 1000.
fn permille(position_ms: u64, duration_ms: u64) -> Option<u16> {
    if duration_ms == 0 {
        return None;
    }
    let share = position_ms.min(duration_ms).saturating_mul(1000) / duration_ms;
    u16::try_from(share).ok()
}

/// `42 min left`, `1 h 5 min left`; nothing when the end is reached.
fn time_left(position_ms: u64, duration_ms: u64) -> Option<String> {
    let minutes = duration_ms.saturating_sub(position_ms).div_ceil(60_000);
    match minutes {
        0 => None,
        1..=59 => Some(format!("{minutes} min left")),
        _ => Some(format!("{} h {} min left", minutes / 60, minutes % 60)),
    }
}

/// The episode line of a card. Titles saved before the engine read episode names from
/// `name` (engine decision 053) carry the video id instead (`tt1:1:2`); those read as
/// `S1 · E2`, or are left out when the id says nothing.
fn episode_label(title: Option<&str>, video_id: &str) -> Option<String> {
    let title = title.map(str::trim).filter(|title| !title.is_empty())?;
    if title != video_id {
        return Some(title.to_owned());
    }
    let mut parts = video_id.rsplit(':');
    let episode: u32 = parts.next()?.parse().ok()?;
    let season: u32 = parts.next()?.parse().ok()?;
    Some(format!("S{season} · E{episode}"))
}

#[cfg(test)]
mod tests {
    use duckly::model::{ContentType, LibraryItem, VideoRef};
    use duckly::protocol::ContinueItem;

    use super::*;

    fn item(position_ms: u64, duration_ms: Option<u64>, episode: Option<&str>) -> ContinueItem {
        ContinueItem {
            media: MediaRef::new(ContentType::series(), "s"),
            video: VideoRef::new(ContentType::series(), "s:1:2"),
            title: "Show".to_owned(),
            video_title: episode.map(str::to_owned),
            poster: None,
            position_ms,
            duration_ms,
        }
    }

    #[test]
    fn a_card_says_the_episode_and_the_time_left() {
        let view = ContinueView {
            items: vec![item(18 * 60_000, Some(60 * 60_000), Some("Pilot"))],
        };
        let card = &cards(&view)[0];
        assert_eq!(card.episode.as_deref(), Some("Pilot"));
        assert_eq!(card.left.as_deref(), Some("42 min left"));
        assert_eq!(card.progress, Some(300));
        assert!(
            card.fraction()
                .is_some_and(|share| (share - 0.3).abs() < 1e-6)
        );
    }

    #[test]
    fn without_a_length_there_is_no_bar_and_no_time() {
        let view = ContinueView {
            items: vec![item(5_000, None, None), item(1, Some(0), Some(" "))],
        };
        let cards = cards(&view);
        assert!(cards.iter().all(|card| card.progress.is_none()));
        assert!(cards.iter().all(|card| card.episode.is_none()));
        assert!(cards.iter().all(|card| card.left.is_none()));
    }

    #[test]
    fn saved_titles_split_into_movies_and_the_rest() {
        let item = |kind: ContentType, id: &str| LibraryItem {
            media: MediaRef::new(kind, id),
            title: id.to_owned(),
            poster: None,
            added_at: None,
        };
        let view = LibraryView {
            items: vec![
                item(ContentType::movie(), "m"),
                item(ContentType::series(), "s"),
                item(ContentType::new("anime"), "a"),
            ],
        };
        let cards = saved(&view);
        let movies: Vec<&str> = cards
            .iter()
            .filter(|card| Shelf::Movies.holds(&card.media))
            .map(|card| card.title.as_str())
            .collect();
        let rest: Vec<&str> = cards
            .iter()
            .filter(|card| Shelf::Series.holds(&card.media))
            .map(|card| card.title.as_str())
            .collect();
        assert_eq!(movies, ["m"]);
        assert_eq!(rest, ["s", "a"]);
    }

    #[test]
    fn long_and_finished_videos_read_right() {
        assert_eq!(
            time_left(0, 125 * 60_000).as_deref(),
            Some("2 h 5 min left")
        );
        assert_eq!(time_left(10, 10), None);
        assert_eq!(permille(90, 60), Some(1000));
    }

    #[test]
    fn an_episode_saved_with_its_id_reads_as_season_and_number() {
        assert_eq!(
            episode_label(Some("tt1:1:2"), "tt1:1:2").as_deref(),
            Some("S1 · E2")
        );
        assert_eq!(
            episode_label(Some("Pilot"), "tt1:1:2").as_deref(),
            Some("Pilot")
        );
        assert_eq!(episode_label(Some("kitsu"), "kitsu"), None);
        assert_eq!(episode_label(Some("  "), "tt1:1:2"), None);
        assert_eq!(episode_label(None, "tt1:1:2"), None);
    }

    #[test]
    fn titles_can_be_ordered_by_time_or_name() {
        let titles = ["loki", "Andor", "The Bear"];
        assert_eq!(LibrarySort::Recent.order(&titles), [0, 1, 2]);
        assert_eq!(LibrarySort::Oldest.order(&titles), [2, 1, 0]);
        assert_eq!(LibrarySort::TitleAz.order(&titles), [1, 0, 2]);
        assert_eq!(LibrarySort::TitleZa.order(&titles), [2, 0, 1]);
        assert_eq!(LibrarySort::Recent.label(true), "Recently watched");
        assert_eq!(LibrarySort::Recent.label(false), "Recently added");
    }
}
