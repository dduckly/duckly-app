//! Presentation model of the home screen. Pure: it reads engine views and answers inputs.

use std::collections::{BTreeMap, HashMap};

use duckly::model::{MediaRef, ProviderId, Url};
use duckly::protocol::{HomeView, Loadable, ShelfView};

use crate::action::Action;
use crate::navigator::Route;

/// Columns of the poster grid when the window width is not known yet (the design's 8).
pub const COLUMNS: usize = 8;

/// Posters added to an opened row per "See all" / "Show more". A row starts with one
/// line of the grid. Catalog pages often hold 100 items; drawing them all on every engine
/// update made the window sluggish.
pub const ROW_STEP: usize = 24;

/// Narrowest and widest grid, in columns.
const MIN_COLUMNS: usize = 4;
const MAX_COLUMNS: usize = 10;

/// Room one poster column needs, gap included, in pixels.
const COLUMN_WIDTH: f32 = 166.0;

/// Horizontal padding of a page (48 px each side) minus one gap (16 px).
const PAGE_PADDING: f32 = 80.0;

/// How many poster columns fit a page `width` pixels wide: 8 at the design's 1440 px,
/// fewer on a small window, never fewer than 4 or more than 10.
pub fn columns_for(width: f32) -> usize {
    let room = (width - PAGE_PADDING).max(0.0);
    // `room` is at most a few thousand; the cast cannot truncate anything that matters.
    let fit = (room / COLUMN_WIDTH).floor() as usize;
    fit.clamp(MIN_COLUMNS, MAX_COLUMNS)
}

/// One title in a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// What it opens.
    pub media: MediaRef,
    /// Display title.
    pub title: String,
    /// Year text exactly as the addon sent it.
    pub year: Option<String>,
    /// Poster address; the image itself comes from the engine.
    pub poster: Option<Url>,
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
    /// Every loaded title; only the first `Row::limit` are drawn.
    Items(Vec<Card>),
}

/// What the tile at the end of a row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum More {
    /// Nothing more: the list has ended.
    None,
    /// This many loaded titles are not drawn yet.
    Reveal(usize),
    /// Everything loaded is drawn; the addon has another page.
    Fetch,
    /// The next page is on its way.
    Loading,
}

/// One line of the home page, as its lazy list draws it: only the lines in sight are
/// laid out and drawn, however far rows were opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// A row's title, its addon and "See all".
    Header(usize),
    /// One line of a row's poster grid: the posters from `start`, a line's worth.
    Cards {
        /// Row index.
        row: usize,
        /// Index of the line's first card.
        start: usize,
    },
    /// A row still loading: a line of skeleton posters.
    Loading(usize),
    /// A row whose addon failed.
    Failed(usize),
    /// A row the addon left empty.
    Empty(usize),
    /// "Show more", or its spinner, under an opened row.
    Footer(usize),
}

/// One horizontal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// `"<name> · <content type>"`.
    pub title: String,
    /// Name of the addon the row comes from (its id while the name is unknown).
    pub source: String,
    /// The addon's id; rows are remembered by it, so a rename keeps them open.
    pub provider: ProviderId,
    /// What to draw.
    pub state: RowState,
    /// How many titles are drawn: one grid line, plus what "See all" opened.
    pub limit: usize,
    /// "See all" was used: the row shows more than its first line.
    pub opened: bool,
    /// The addon has another page.
    pub next_page: bool,
    /// A next page is being loaded.
    pub loading_more: bool,
}

impl Row {
    /// The titles to draw.
    pub fn visible(&self) -> &[Card] {
        match &self.state {
            RowState::Items(cards) => cards.get(..self.limit.min(cards.len())).unwrap_or_default(),
            _ => &[],
        }
    }

    /// What the end tile offers.
    pub fn more(&self) -> More {
        let RowState::Items(cards) = &self.state else {
            return More::None;
        };
        let hidden = cards.len().saturating_sub(self.limit);
        if hidden > 0 {
            More::Reveal(hidden)
        } else if self.loading_more {
            More::Loading
        } else if self.next_page {
            More::Fetch
        } else {
            More::None
        }
    }

    /// Identity of the row across snapshots: (addon id, title).
    pub fn key(&self) -> (String, String) {
        (self.provider.to_string(), self.title.clone())
    }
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
    /// The tile at the end of a row was clicked, or the row was scrolled to its end.
    More {
        /// Row index.
        row: usize,
    },
}

/// State of the home screen.
#[derive(Debug)]
pub struct HomeModel {
    /// A snapshot from the engine has arrived. Before that the screen is loading,
    /// not empty.
    loaded: bool,
    rows: Vec<Row>,
    /// How many posters each row was opened by beyond its first line, by (source,
    /// title), so it survives new snapshots and rows moving when addons change.
    limits: HashMap<(String, String), usize>,
    /// Columns of the poster grid; a row's first line holds this many posters.
    columns: usize,
    /// Addon names by id, for row headers and failure messages.
    names: BTreeMap<ProviderId, String>,
}

impl Default for HomeModel {
    fn default() -> Self {
        Self {
            loaded: false,
            rows: Vec::new(),
            limits: HashMap::new(),
            columns: COLUMNS,
            names: BTreeMap::new(),
        }
    }
}

impl HomeModel {
    /// The grid's column count changed (the window was resized). Every row keeps its
    /// first line full. Returns true when anything changed.
    pub fn set_columns(&mut self, columns: usize) -> bool {
        let columns = columns.clamp(MIN_COLUMNS, MAX_COLUMNS);
        if columns == self.columns {
            return false;
        }
        self.columns = columns;
        for row in &mut self.rows {
            let extra = self.limits.get(&row.key()).copied().unwrap_or(0);
            row.limit = columns.saturating_add(extra);
        }
        true
    }

    /// Columns of the poster grid.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// Takes a new snapshot from the engine. Returns false when nothing visible changed,
    /// so the view can skip a redraw.
    pub fn apply(&mut self, view: &HomeView) -> bool {
        self.rebuild(view)
    }

    /// Which addon is called what. Renames the rows in place; no snapshot is kept for
    /// this, so a large home view is never copied. Returns true when the rows changed.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>) -> bool {
        if names == self.names {
            return false;
        }
        self.names = names;
        let mut changed = false;
        for row in &mut self.rows {
            let source = name_of(&self.names, &row.provider);
            if source != row.source {
                row.source = source;
                changed = true;
            }
        }
        changed
    }

    fn rebuild(&mut self, view: &HomeView) -> bool {
        let rows: Vec<Row> = view
            .shelves
            .iter()
            .map(|shelf| {
                let mut row = row_from(shelf, &self.names);
                let extra = self.limits.get(&row.key()).copied();
                row.opened = extra.is_some();
                row.limit = self.columns.saturating_add(extra.unwrap_or(0));
                row
            })
            .collect();
        if self.loaded && rows == self.rows {
            return false;
        }
        self.loaded = true;
        self.rows = rows;
        true
    }

    /// The row at `index`.
    pub fn row(&self, index: usize) -> Option<&Row> {
        self.rows.get(index)
    }

    /// The page as lines: per row its header, its grid line by line (or what it shows
    /// instead) and "Show more" once opened.
    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            lines.push(Line::Header(index));
            match &row.state {
                RowState::Loading => lines.push(Line::Loading(index)),
                RowState::Failed(_) => lines.push(Line::Failed(index)),
                RowState::Empty => lines.push(Line::Empty(index)),
                RowState::Items(_) => lines.extend(
                    (0..row.visible().len())
                        .step_by(self.columns.max(1))
                        .map(|start| Line::Cards { row: index, start }),
                ),
            }
            if row.opened && row.more() != More::None {
                lines.push(Line::Footer(index));
            }
        }
        lines
    }

    /// The cards of the grid line starting at `start` of row `row`.
    pub fn line_cards(&self, row: usize, start: usize) -> &[Card] {
        let Some(cards) = self.rows.get(row).map(Row::visible) else {
            return &[];
        };
        let end = start.saturating_add(self.columns).min(cards.len());
        cards.get(start..end).unwrap_or_default()
    }

    /// Rows in provider priority order.
    #[cfg(test)]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// True once the engine has answered at all.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// True when the engine answered and no addon offers a feed.
    pub fn is_empty(&self) -> bool {
        self.loaded && self.rows.is_empty()
    }

    /// Answers a user input.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::OpenCard { row, index } => self
                .rows
                .get(row)
                .and_then(|row| row.visible().get(index))
                .map_or(Action::None, |card| {
                    Action::Navigate(Route::Detail(card.media.clone()))
                }),
            Msg::More { row: index } => {
                let Some(row) = self.rows.get_mut(index) else {
                    return Action::None;
                };
                let action = match row.more() {
                    More::Reveal(_) => Action::None,
                    More::Fetch => match u32::try_from(index) {
                        Ok(page) => {
                            // Show the spinner now and ask once, even if scrolling
                            // reports the end again before the engine answers.
                            row.loading_more = true;
                            Action::LoadMoreRow(page)
                        }
                        Err(_) => return Action::None,
                    },
                    More::Loading | More::None => return Action::None,
                };
                // Open the row further; titles of a fetched page show as they arrive.
                let extra = self
                    .limits
                    .get(&row.key())
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(ROW_STEP);
                self.limits.insert(row.key(), extra);
                row.limit = self.columns.saturating_add(extra);
                row.opened = true;
                action
            }
        }
    }
}

/// A content type as a row heading reads it: `movie` → `Movies`, `tv` → `TV`; types an
/// addon invented itself keep their spelling with a capital first letter.
pub fn type_label(content_type: &str) -> String {
    match content_type {
        "movie" => "Movies".to_owned(),
        "series" => "Series".to_owned(),
        "channel" => "Channels".to_owned(),
        "tv" => "TV".to_owned(),
        "anime" => "Anime".to_owned(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
    }
}

/// The addon's name, or its id while the name is unknown.
fn name_of(names: &BTreeMap<ProviderId, String>, provider: &ProviderId) -> String {
    names
        .get(provider)
        .cloned()
        .unwrap_or_else(|| provider.to_string())
}

fn row_from(shelf: &ShelfView, names: &BTreeMap<ProviderId, String>) -> Row {
    let state = match &shelf.state {
        Loadable::Idle | Loadable::Loading => RowState::Loading,
        Loadable::Failed(error) => RowState::Failed(error.message.clone()),
        Loadable::Ready(items) if items.is_empty() => RowState::Empty,
        Loadable::Ready(items) => RowState::Items(
            items
                .iter()
                .map(|item| Card {
                    media: item.media.clone(),
                    title: item.title.clone(),
                    year: item.year_text.clone(),
                    poster: item.poster.clone(),
                })
                .collect(),
        ),
    };
    Row {
        title: format!(
            "{} · {}",
            shelf.title,
            type_label(shelf.content_type.as_str())
        ),
        source: name_of(names, &shelf.provider),
        provider: shelf.provider.clone(),
        state,
        limit: COLUMNS,
        opened: false,
        next_page: shelf.next_skip.is_some(),
        loading_more: shelf.loading_more,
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

    fn previews(n: usize) -> Vec<MediaPreview> {
        (0..n).map(|i| preview(&i.to_string(), "T")).collect()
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

    fn paged(items: usize, next_skip: Option<u32>, loading_more: bool) -> HomeView {
        let mut shelf = shelf(Loadable::Ready(previews(items)));
        shelf.next_skip = next_skip;
        shelf.loading_more = loading_more;
        HomeView {
            shelves: vec![shelf],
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
        assert_eq!(row.title, "Popular · Movies");
        assert_eq!(row.visible().len(), 1);
        assert_eq!(row.more(), More::None);
    }

    #[test]
    fn content_types_read_like_headings() {
        assert_eq!(type_label("movie"), "Movies");
        assert_eq!(type_label("tv"), "TV");
        assert_eq!(type_label("documentary"), "Documentary");
        assert_eq!(type_label("ćevapi"), "Ćevapi");
        assert_eq!(type_label(""), "");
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
        assert_eq!(model.update(Msg::More { row: 5 }), Action::None);
    }

    #[test]
    fn a_long_shelf_draws_only_the_first_posters() {
        let model = model_with(Loadable::Ready(previews(100)));
        let row = &model.rows()[0];
        assert_eq!(row.visible().len(), COLUMNS);
        assert_eq!(row.more(), More::Reveal(100 - COLUMNS));
        assert!(!row.opened);
    }

    #[test]
    fn more_first_reveals_what_is_already_loaded() {
        let mut model = HomeModel::default();
        model.apply(&paged(30, Some(30), false));
        assert_eq!(model.update(Msg::More { row: 0 }), Action::None);
        assert_eq!(model.rows()[0].visible().len(), 30);
        assert_eq!(model.rows()[0].more(), More::Fetch);
    }

    #[test]
    fn more_at_the_end_of_what_is_loaded_asks_for_the_next_page() {
        let mut model = HomeModel::default();
        model.apply(&paged(COLUMNS, Some(10), false));
        assert_eq!(model.update(Msg::More { row: 0 }), Action::LoadMoreRow(0));
        assert!(model.rows()[0].opened);
    }

    #[test]
    fn more_while_a_page_is_loading_does_nothing() {
        let mut model = HomeModel::default();
        model.apply(&paged(COLUMNS, Some(10), true));
        assert_eq!(model.rows()[0].more(), More::Loading);
        assert_eq!(model.update(Msg::More { row: 0 }), Action::None);
    }

    #[test]
    fn a_fetched_page_shows_without_another_click() {
        let mut model = HomeModel::default();
        model.apply(&paged(COLUMNS, Some(8), false));
        model.update(Msg::More { row: 0 });
        model.apply(&paged(48, Some(48), false));
        assert_eq!(model.rows()[0].visible().len(), COLUMNS + ROW_STEP);
    }

    #[test]
    fn an_opened_row_stays_open_on_new_snapshots() {
        let mut model = HomeModel::default();
        model.apply(&paged(60, None, false));
        model.update(Msg::More { row: 0 });
        model.apply(&paged(61, None, false));
        assert_eq!(model.rows()[0].visible().len(), COLUMNS + ROW_STEP);
        assert!(model.rows()[0].opened);
    }

    #[test]
    fn rows_name_their_addon_once_names_arrive() {
        let mut model = model_with(Loadable::Failed(ApiError::new(
            ErrorCode::ProviderFailed,
            "timeout",
        )));
        assert_eq!(model.rows()[0].source, "p");
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("p"), "Alpha".to_owned());
        assert!(model.set_names(names.clone()));
        assert_eq!(model.rows()[0].source, "Alpha");
        assert!(!model.set_names(names));
    }

    #[test]
    fn an_opened_row_stays_open_when_its_addon_gets_a_name() {
        let mut model = HomeModel::default();
        model.apply(&paged(60, None, false));
        model.update(Msg::More { row: 0 });
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("p"), "Alpha".to_owned());
        model.set_names(names);
        assert_eq!(model.rows()[0].visible().len(), COLUMNS + ROW_STEP);
    }

    #[test]
    fn the_page_is_a_list_of_lines_one_per_grid_line() {
        let mut model = HomeModel::default();
        model.apply(&paged(COLUMNS * 5, Some(10), false));
        assert_eq!(
            model.lines(),
            vec![Line::Header(0), Line::Cards { row: 0, start: 0 }]
        );
        model.update(Msg::More { row: 0 });
        let lines = model.lines();
        // One line plus ROW_STEP more posters, then "Show more".
        assert_eq!(lines.first(), Some(&Line::Header(0)));
        assert_eq!(lines.last(), Some(&Line::Footer(0)));
        let cards = lines
            .iter()
            .filter(|line| matches!(line, Line::Cards { .. }))
            .count();
        assert_eq!(cards, (COLUMNS + ROW_STEP).div_ceil(COLUMNS));
        assert_eq!(model.line_cards(0, COLUMNS).len(), COLUMNS);
        assert!(model.line_cards(0, COLUMNS * 9).is_empty());
        assert!(model.line_cards(3, 0).is_empty());
    }

    #[test]
    fn rows_that_are_not_ready_take_one_line() {
        let mut model = HomeModel::default();
        model.apply(&HomeView {
            shelves: vec![
                shelf(Loadable::Loading),
                shelf(Loadable::Ready(Vec::new())),
            ],
        });
        assert_eq!(
            model.lines(),
            vec![
                Line::Header(0),
                Line::Loading(0),
                Line::Header(1),
                Line::Empty(1)
            ]
        );
    }

    #[test]
    fn reaching_the_end_twice_asks_for_one_page() {
        let mut model = HomeModel::default();
        model.apply(&paged(COLUMNS, Some(10), false));
        assert_eq!(model.update(Msg::More { row: 0 }), Action::LoadMoreRow(0));
        assert_eq!(model.rows()[0].more(), More::Loading);
        assert_eq!(model.update(Msg::More { row: 0 }), Action::None);
    }

    #[test]
    fn the_grid_fits_the_window() {
        assert_eq!(columns_for(1440.0), 8);
        assert_eq!(columns_for(1280.0), 7);
        assert_eq!(columns_for(960.0), 5);
        assert_eq!(columns_for(300.0), MIN_COLUMNS);
        assert_eq!(columns_for(9000.0), MAX_COLUMNS);
    }

    #[test]
    fn a_resize_keeps_the_first_line_full_and_opened_rows_open() {
        let mut model = HomeModel::default();
        model.apply(&paged(100, None, false));
        assert!(model.set_columns(6));
        assert_eq!(model.rows()[0].visible().len(), 6);
        model.update(Msg::More { row: 0 });
        assert!(model.set_columns(5));
        assert_eq!(model.rows()[0].visible().len(), 5 + ROW_STEP);
        assert!(!model.set_columns(5));
        model.apply(&paged(100, None, false));
        assert_eq!(model.rows()[0].visible().len(), 5 + ROW_STEP);
    }

    #[test]
    fn the_same_view_twice_asks_for_no_redraw() {
        let view = paged(3, None, false);
        let mut model = HomeModel::default();
        assert!(model.apply(&view));
        assert!(!model.apply(&view));
    }

    #[test]
    fn no_shelves_means_empty_only_after_the_engine_answered() {
        let mut model = HomeModel::default();
        assert!(!model.is_loaded());
        assert!(!model.is_empty());
        assert!(model.apply(&HomeView {
            shelves: Vec::new()
        }));
        assert!(model.is_empty());
    }
}
