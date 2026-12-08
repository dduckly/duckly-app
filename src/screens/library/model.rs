//! The Library, ready to draw: continue watching (engine decision 043) and the saved
//! titles (engine decision 047). Pure: it reads the engine's views.

use duckly::model::{MediaRef, Url};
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
    /// Display title.
    pub title: String,
    /// The line under it: the episode and the time left, e.g. `Pilot · 42 min left`.
    pub caption: Option<String>,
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
            let episode = item
                .video_title
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty());
            let caption = match (episode, left) {
                (Some(episode), Some(left)) => Some(format!("{episode} · {left}")),
                (Some(episode), None) => Some(episode.to_owned()),
                (None, Some(left)) => Some(left),
                (None, None) => None,
            };
            ContinueCard {
                media: item.media.clone(),
                title: item.title.clone(),
                caption,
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
        assert_eq!(card.caption.as_deref(), Some("Pilot · 42 min left"));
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
        assert!(cards.iter().all(|card| card.caption.is_none()));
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
}
