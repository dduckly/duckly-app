//! Presentation model of the home screen. Pure: it reads engine views and answers inputs.

use duckly::model::MediaRef;
use duckly::protocol::{HomeView, Loadable, ShelfView};

use crate::action::Action;
use crate::navigator::Route;

/// One title in a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// What it opens.
    pub media: MediaRef,
    /// Display title.
    pub title: String,
    /// Year text exactly as the addon sent it.
    pub year: Option<String>,
}

/// What a row shows. Loading, failed and empty stay different things.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    /// Waiting for the addon.
    Loading,
    /// The addon failed; the text is shown inline.
    Failed(String),
    /// The addon answered with nothing.
    Empty,
    /// Titles to show.
    Items(Vec<Card>),
}

/// Posters drawn per row. Catalog pages often hold 100 items; drawing them all on every
/// engine update made the window sluggish. "More" and lazy loading come later (spec 6).
pub const ROW_LIMIT: usize = 24;

/// One horizontal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// `"<name> · <content type>"`.
    pub title: String,
    /// Which provider the row comes from.
    pub source: String,
    /// What to draw.
    pub state: RowState,
    /// Loaded items not drawn because of `ROW_LIMIT`.
    pub hidden: usize,
}

/// User input on the home screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    /// A poster was clicked.
    OpenCard {
        /// Row index.
        row: usize,
        /// Card index within the row.
        index: usize,
    },
}

/// State of the home screen.
#[derive(Debug, Default)]
pub struct HomeModel {
    rows: Vec<Row>,
}

impl HomeModel {
    /// Takes a new snapshot from the engine. Returns false when nothing visible changed,
    /// so the view can skip a redraw.
    pub fn apply(&mut self, view: &HomeView) -> bool {
        let rows: Vec<Row> = view.shelves.iter().map(row_from).collect();
        if rows == self.rows {
            return false;
        }
        self.rows = rows;
        true
    }

    /// Rows in provider priority order.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// True when no addon offers a feed.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Answers a user input.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::OpenCard { row, index } => self
                .rows
                .get(row)
                .and_then(|row| match &row.state {
                    RowState::Items(cards) => cards.get(index),
                    _ => None,
                })
                .map_or(Action::None, |card| {
                    Action::Navigate(Route::Detail(card.media.clone()))
                }),
        }
    }
}

fn row_from(shelf: &ShelfView) -> Row {
    let state = match &shelf.state {
        Loadable::Idle | Loadable::Loading => RowState::Loading,
        Loadable::Failed(error) => RowState::Failed(error.message.clone()),
        Loadable::Ready(items) if items.is_empty() => RowState::Empty,
        Loadable::Ready(items) => RowState::Items(
            items
                .iter()
                .take(ROW_LIMIT)
                .map(|item| Card {
                    media: item.media.clone(),
                    title: item.title.clone(),
                    year: item.year_text.clone(),
                })
                .collect(),
        ),
    };
    let hidden = match &shelf.state {
        Loadable::Ready(items) => items.len().saturating_sub(ROW_LIMIT),
        _ => 0,
    };
    Row {
        title: format!("{} · {}", shelf.title, shelf.content_type),
        source: shelf.provider.to_string(),
        state,
        hidden,
    }
}

#[cfg(test)]
mod tests {
    use duckly::model::{ContentType, MediaPreview, ProviderId};
    use duckly::protocol::{ApiError, ErrorCode};

    use super::*;

    fn preview(id: &str, title: &str) -> MediaPreview {
        MediaPreview {
            media: MediaRef::new(ContentType::movie(), id),
            title: title.to_owned(),
            poster: None,
            poster_shape: None,
            year_text: Some("2020".to_owned()),
            provider: ProviderId::new("p"),
        }
    }

    fn shelf(state: Loadable<Vec<MediaPreview>>) -> ShelfView {
        ShelfView {
            title: "Popular".to_owned(),
            content_type: ContentType::movie(),
            provider: ProviderId::new("p"),
            state,
            next_skip: None,
            loading_more: false,
        }
    }

    fn model_with(state: Loadable<Vec<MediaPreview>>) -> HomeModel {
        let mut model = HomeModel::default();
        model.apply(&HomeView {
            shelves: vec![shelf(state)],
        });
        model
    }

    #[test]
    fn a_ready_shelf_becomes_a_row_with_name_and_type() {
        let model = model_with(Loadable::Ready(vec![preview("a", "A")]));
        let row = &model.rows()[0];
        assert_eq!(row.title, "Popular · movie");
        assert!(matches!(&row.state, RowState::Items(cards) if cards.len() == 1));
    }

    #[test]
    fn failed_empty_and_loading_stay_different() {
        let failed = model_with(Loadable::Failed(ApiError::new(
            ErrorCode::ProviderFailed,
            "timeout",
        )));
        assert_eq!(
            failed.rows()[0].state,
            RowState::Failed("timeout".to_owned())
        );
        assert_eq!(
            model_with(Loadable::Ready(Vec::new())).rows()[0].state,
            RowState::Empty
        );
        assert_eq!(
            model_with(Loadable::Loading).rows()[0].state,
            RowState::Loading
        );
        assert_eq!(
            model_with(Loadable::Idle).rows()[0].state,
            RowState::Loading
        );
    }

    #[test]
    fn a_failed_row_does_not_touch_the_others() {
        let mut model = HomeModel::default();
        model.apply(&HomeView {
            shelves: vec![
                shelf(Loadable::Failed(ApiError::new(
                    ErrorCode::ProviderFailed,
                    "x",
                ))),
                shelf(Loadable::Ready(vec![preview("a", "A")])),
            ],
        });
        assert!(matches!(model.rows()[0].state, RowState::Failed(_)));
        assert!(matches!(model.rows()[1].state, RowState::Items(_)));
    }

    #[test]
    fn clicking_a_card_opens_its_detail() {
        let mut model = model_with(Loadable::Ready(vec![preview("a", "A"), preview("b", "B")]));
        let action = model.update(Msg::OpenCard { row: 0, index: 1 });
        assert_eq!(
            action,
            Action::Navigate(Route::Detail(MediaRef::new(ContentType::movie(), "b")))
        );
    }

    #[test]
    fn clicking_outside_the_rows_does_nothing() {
        let mut model = model_with(Loadable::Ready(vec![preview("a", "A")]));
        assert_eq!(
            model.update(Msg::OpenCard { row: 0, index: 9 }),
            Action::None
        );
        assert_eq!(
            model.update(Msg::OpenCard { row: 5, index: 0 }),
            Action::None
        );
    }

    #[test]
    fn a_long_shelf_draws_only_the_first_posters() {
        let items = (0..100).map(|i| preview(&i.to_string(), "T")).collect();
        let model = model_with(Loadable::Ready(items));
        let row = &model.rows()[0];
        assert!(matches!(&row.state, RowState::Items(cards) if cards.len() == ROW_LIMIT));
        assert_eq!(row.hidden, 100 - ROW_LIMIT);
    }

    #[test]
    fn the_same_view_twice_asks_for_no_redraw() {
        let view = HomeView {
            shelves: vec![shelf(Loadable::Ready(vec![preview("a", "A")]))],
        };
        let mut model = HomeModel::default();
        assert!(model.apply(&view));
        assert!(!model.apply(&view));
    }

    #[test]
    fn no_shelves_means_empty() {
        assert!(HomeModel::default().is_empty());
    }
}
