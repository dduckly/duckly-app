//! GPUI view of the home screen: one row per shelf, each a line of the poster grid with
//! `from <addon>` and "See all". An opened row grows downwards; nothing scrolls sideways.
//!
//! The page is a lazy list of lines (a row's header, each line of its grid, "Show more"),
//! so however far rows are opened, only the lines in sight are laid out and drawn, and
//! only their posters are asked for.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, Url};
use duckly::protocol::{Command, HomeView};
use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, FontWeight, IntoElement, ListAlignment,
    ListState, Render, SharedString, Subscription, Window, div, list, prelude::*, px,
};

use super::model::{HomeModel, Line, More, Msg, RowState, columns_for};
use crate::action::Action;
use crate::navigator::Route;
use crate::posters::Posters;
use crate::screens::library::ContinueCard;
use crate::splice;
use crate::theme;
use crate::widgets::button::{Kind, button, loading_button};
use crate::widgets::layout::{on_baseline, section_title, title_line};
use crate::widgets::notice::notice;
use crate::widgets::poster;
use crate::widgets::skeleton;

/// Continue-watching frames on Home, one line of the design's four.
const CONTINUE_COLUMNS: usize = 4;

/// Space above the first line and below the last, and between rows, in pixels.
const PAGE_TOP: f32 = 40.0;
const PAGE_BOTTOM: f32 = 48.0;
const ROW_GAP: f32 = 52.0;

/// One item of the page's lazy list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    /// "Continue watching", at the top while there is something to continue.
    Continue,
    /// A line of the rows.
    Line(Line),
}

/// The home screen entity. It owns the model and reports user input as an `Action`.
pub struct HomeScreen {
    model: HomeModel,
    /// The page's lazy list, and the items it was last told about.
    list: ListState,
    items: Vec<Item>,
    /// Poster images, shared by the screens.
    posters: Entity<Posters>,
    /// Started, unfinished titles, most recent first (engine decision 043).
    continue_cards: Vec<ContinueCard>,
    _posters_changed: Subscription,
}

impl HomeScreen {
    /// New continue-watching cards from the engine.
    pub fn set_continue(&mut self, cards: Vec<ContinueCard>, cx: &mut Context<Self>) {
        if cards != self.continue_cards {
            self.continue_cards = cards;
            cx.notify();
        }
    }

    /// An empty home that draws its posters from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        Self {
            model: HomeModel::default(),
            list: ListState::new(0, ListAlignment::Top, px(800.)),
            items: Vec::new(),
            posters,
            continue_cards: Vec::new(),
            _posters_changed: posters_changed,
        }
    }

    /// Which addon is called what, for row headers and failure messages.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>, cx: &mut Context<Self>) {
        if self.model.set_names(names) {
            cx.notify();
        }
    }

    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &HomeView, cx: &mut Context<Self>) {
        if self.model.apply(view) {
            cx.notify();
        }
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }

    /// Tells the list which items changed, and only those, so it keeps its place.
    fn sync_items(&mut self) {
        let mut items = Vec::new();
        if !self.continue_cards.is_empty() {
            items.push(Item::Continue);
        }
        items.extend(self.model.lines().into_iter().map(Item::Line));
        if let Some((range, count)) = splice::changed(&self.items, &items) {
            self.list.splice(range, count);
            self.items = items;
        }
    }

    /// One item of the list, with the page's padding and the space around it.
    fn item(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.items.get(index).copied() else {
            return div().into_any_element();
        };
        let (body, below) = match item {
            Item::Continue => (
                self.continue_row(cx)
                    .map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
                0.0,
            ),
            Item::Line(Line::Header(row)) => (self.header(row, cx).into_any_element(), 18.0),
            Item::Line(Line::Cards { row, start }) => {
                (self.cards(row, start, cx).into_any_element(), 16.0)
            }
            Item::Line(Line::Loading(row)) => (
                skeleton::poster_line(("row-sk", row), self.model.columns()).into_any_element(),
                0.0,
            ),
            Item::Line(Line::Failed(row)) => (failed(&self.model, row, cx).into_any_element(), 0.0),
            Item::Line(Line::Empty(_)) => (
                notice("This list is empty.", theme::muted()).into_any_element(),
                0.0,
            ),
            Item::Line(Line::Footer(row)) => (self.footer(row, cx).into_any_element(), 0.0),
        };
        let above = if index == 0 {
            PAGE_TOP
        } else if matches!(item, Item::Line(Line::Header(_))) {
            ROW_GAP
        } else {
            0.0
        };
        let below = if index.saturating_add(1) == self.items.len() {
            below + PAGE_BOTTOM
        } else {
            below
        };
        div()
            .px_12()
            .pt(px(above))
            .pb(px(below))
            .child(body)
            .into_any_element()
    }

    /// A row's title, its addon and, until it is opened, "See all".
    fn header(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let Some(row) = self.model.row(index) else {
            return div();
        };
        let see_all = (!row.opened && row.more() != More::None).then(|| {
            div()
                .id(("see-all", index))
                .ml_auto()
                .text_color(theme::accent())
                .cursor_pointer()
                .hover(|style| style.text_color(theme::accent_hi()))
                .map(|link| on_baseline(link, 24., title_line(24.), 13.))
                .child("See all")
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.send(Msg::More { row: index }, cx)
                }))
        });
        div()
            .flex()
            .items_start()
            .gap_3()
            .child(section_title(row.title.clone(), 24., None))
            .child(source_line(&row.source))
            .children(see_all)
    }

    /// One line of a row's poster grid; its posters are asked for as it comes into sight.
    fn cards(&mut self, row: usize, start: usize, cx: &mut Context<Self>) -> Div {
        let columns = self.model.columns();
        let cards = self.model.line_cards(row, start).to_vec();
        let wanted: Vec<Url> = cards
            .iter()
            .filter_map(|card| card.poster.clone())
            .collect();
        if !wanted.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(wanted, cx));
        }
        let mut grid = div()
            .grid()
            .grid_cols(u16::try_from(columns).unwrap_or(8))
            .gap_4();
        for (offset, card) in cards.iter().enumerate() {
            let index = start.saturating_add(offset);
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            grid = grid.child(
                poster::card(
                    ("card", row.saturating_mul(10_000).saturating_add(index)),
                    &card.title,
                    card.year.as_deref(),
                    image,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.send(Msg::OpenCard { row, index }, cx)
                })),
            );
        }
        grid
    }

    /// "Show more" under an opened row, or its spinner while a page loads.
    fn footer(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let more = self.model.row(index).map_or(More::None, |row| row.more());
        let control = match more {
            More::Loading => loading_button(("more", index), "Loading…"),
            _ => button(("more", index), "Show more", Kind::Ghost).on_click(cx.listener(
                move |this, _event, _window, cx| this.send(Msg::More { row: index }, cx),
            )),
        };
        div().flex().justify_center().pt(px(2.)).child(control)
    }
}

impl HomeScreen {
    /// "Continue watching": the four most recent started titles, when there are any.
    fn continue_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.continue_cards.is_empty() {
            return None;
        }
        let shown = self.continue_cards.iter().take(CONTINUE_COLUMNS);
        let wanted: Vec<Url> = shown
            .clone()
            .filter_map(|card| card.poster.clone())
            .collect();
        if !wanted.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(wanted, cx));
        }
        let count = self.continue_cards.len();
        let mut grid = div()
            .grid()
            .grid_cols(u16::try_from(CONTINUE_COLUMNS).unwrap_or(4))
            .gap_4();
        for (index, card) in shown.enumerate() {
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let media = card.media.clone();
            let video = card.video.clone();
            // The check shows when the frame is hovered: "Mark as watched".
            let group = SharedString::from(format!("continue-{index}"));
            let done = div()
                .absolute()
                .top(px(10.))
                .right(px(10.))
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
                .child(
                    poster::done_button(("continue-done", index)).on_click(cx.listener(
                        move |_this, _event, _window, cx| {
                            cx.stop_propagation();
                            cx.emit(Action::Dispatch(Command::MarkWatched {
                                video: video.clone(),
                                watched: true,
                            }));
                        },
                    )),
                );
            grid = grid.child(
                div()
                    .relative()
                    .group(group)
                    .child(
                        poster::frame(
                            ("continue", index),
                            &card.title,
                            card.episode.as_deref(),
                            card.left.as_deref(),
                            image,
                            card.fraction(),
                        )
                        .on_click(cx.listener(
                            move |_this, _event, _window, cx| {
                                cx.emit(Action::Navigate(Route::Detail(media.clone())))
                            },
                        )),
                    )
                    .child(done),
            );
        }
        let header = div()
            .flex()
            .items_start()
            .gap_3()
            .child(section_title("Continue watching", 26., Some(count)))
            .child(
                div()
                    .id("continue-all")
                    .ml_auto()
                    .map(|link| on_baseline(link, 26., title_line(26.), 13.))
                    .text_color(theme::accent())
                    .cursor_pointer()
                    .hover(|style| style.text_color(theme::accent_hi()))
                    .child("See all")
                    .on_click(cx.listener(|_this, _event, _window, cx| {
                        cx.emit(Action::Navigate(Route::Library))
                    })),
            );
        Some(div().flex().flex_col().gap_5().child(header).child(grid))
    }
}

impl EventEmitter<Action> for HomeScreen {}

impl Render for HomeScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The grid follows the window: 8 columns at the design's 1440 px.
        let width = f32::from(window.viewport_size().width);
        self.model.set_columns(columns_for(width));
        if !self.model.is_loaded() || self.model.is_empty() {
            let columns = self.model.columns();
            let page = div()
                .id("home")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .px_12()
                .pt_10()
                .pb_12()
                .children(self.continue_row(cx));
            let page = if self.model.is_loaded() {
                page.child(empty_state(cx))
            } else {
                page.children((0..3_usize).map(|n| skeleton::shelf(("home-sk", n), columns)))
            };
            return page.into_any_element();
        }
        self.sync_items();
        list(
            self.list.clone(),
            cx.processor(|this, index: usize, _window, cx| this.item(index, cx)),
        )
        .flex_1()
        .min_h_0()
        .into_any_element()
    }
}

fn empty_state(cx: &mut Context<HomeScreen>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .py_24()
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Nothing to watch yet"),
        )
        .child(
            div().text_color(theme::muted()).child(
                "No addon offers a feed. Add one with catalogs in Addons, or switch one on.",
            ),
        )
        .child(
            button("open-addons", "Open Addons", Kind::Primary).on_click(
                cx.listener(|_this, _event, _window, cx| cx.emit(Action::Navigate(Route::Addons))),
            ),
        )
}

/// `from <addon>` beside a row title (24 px), on its baseline, the addon brighter.
fn source_line(addon: &str) -> Div {
    on_baseline(div(), 24., title_line(24.), 13.)
        .flex()
        .flex_none()
        .gap_1()
        .text_color(theme::muted())
        .child("from")
        .child(
            div()
                .text_color(theme::text_soft())
                .font_weight(FontWeight::MEDIUM)
                .child(addon.to_owned()),
        )
}

/// A row whose addon failed: the reason and "Try again".
fn failed(model: &HomeModel, index: usize, cx: &mut Context<HomeScreen>) -> Div {
    let (source, text) = match model.row(index) {
        Some(row) => match &row.state {
            RowState::Failed(text) => (row.source.clone(), text.clone()),
            _ => (row.source.clone(), String::new()),
        },
        None => (String::new(), String::new()),
    };
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(notice(
            format!("{source} could not load this row: {text}"),
            theme::danger(),
        ))
        .child(
            button(("retry-row", index), "Try again", Kind::Ghost)
                .on_click(cx.listener(|_this, _event, _window, cx| cx.emit(Action::Reload))),
        )
}
