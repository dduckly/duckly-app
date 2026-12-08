//! GPUI view of the home screen: one row per shelf, each a line of the poster grid with
//! `from <addon>` and "See all". An opened row grows downwards; nothing scrolls sideways.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, Url};
use duckly::protocol::HomeView;
use gpui::{
    Context, Div, Entity, EventEmitter, FontWeight, IntoElement, Render, ScrollHandle,
    Subscription, Window, div, prelude::*, px,
};

use super::model::{HomeModel, More, Msg, Row, RowState, columns_for};
use crate::action::Action;
use crate::navigator::Route;
use crate::posters::Posters;
use crate::screens::library::ContinueCard;
use crate::theme;
use crate::widgets::button::{Kind, button, loading_button};
use crate::widgets::notice::notice;
use crate::widgets::poster;
use crate::widgets::skeleton;

/// How close to the bottom (in pixels) scrolling must come before more rows are drawn.
const LOOKAHEAD_Y: f32 = 480.0;

/// Continue-watching frames on Home, one line of the design's four.
const CONTINUE_COLUMNS: usize = 4;

/// The home screen entity. It owns the model and reports user input as an `Action`.
pub struct HomeScreen {
    model: HomeModel,
    /// Scroll position of the page, to draw more rows near its bottom.
    page_scroll: ScrollHandle,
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
            page_scroll: ScrollHandle::new(),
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

    /// Page scrolled: near the bottom, draw the next rows.
    fn page_scrolled(&mut self, cx: &mut Context<Self>) {
        if self.model.hidden_rows() == 0 {
            return;
        }
        let offset = self.page_scroll.offset();
        let max = self.page_scroll.max_offset();
        // Offsets are negative while scrolled; `max + offset` is what is left below.
        if max.y + offset.y <= px(LOOKAHEAD_Y) {
            self.model.update(Msg::NearBottom);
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
        let mut grid = div()
            .grid()
            .grid_cols(u16::try_from(CONTINUE_COLUMNS).unwrap_or(4))
            .gap_5();
        for (index, card) in shown.enumerate() {
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let media = card.media.clone();
            grid = grid.child(
                poster::frame(
                    ("continue", index),
                    &card.title,
                    card.caption.as_deref(),
                    image,
                    card.fraction(),
                )
                .on_click(cx.listener(move |_this, _event, _window, cx| {
                    cx.emit(Action::Navigate(Route::Detail(media.clone())))
                })),
            );
        }
        let header = div()
            .flex()
            .items_center()
            .gap_3p5()
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Continue watching"),
            )
            .child(
                div()
                    .id("continue-all")
                    .ml_auto()
                    .text_size(px(14.))
                    .text_color(theme::muted())
                    .cursor_pointer()
                    .hover(|style| style.text_color(theme::text()))
                    .child("See all →")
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
        let columns = self.model.columns();
        let mut page = div()
            .id("home")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .on_scroll(cx.listener(|this, _event, _window, cx| this.page_scrolled(cx)))
            .flex()
            .flex_col()
            .gap_12()
            .px_12()
            .pt_10()
            .pb_12()
            .children(self.continue_row(cx));
        if !self.model.is_loaded() {
            return page.children((0..3_usize).map(|n| skeleton::shelf(("home-sk", n), columns)));
        }
        if self.model.is_empty() {
            return page.child(empty_state(cx));
        }
        // Ask for the posters about to be drawn; the rest load when their rows are drawn.
        let wanted: Vec<Url> = self
            .model
            .visible_rows()
            .iter()
            .flat_map(|row| row.visible().iter().filter_map(|card| card.poster.clone()))
            .collect();
        if !wanted.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(wanted, cx));
        }
        for (index, row) in self.model.visible_rows().iter().enumerate() {
            page = page.child(render_row(index, row, columns, &self.posters, cx));
        }
        if self.model.hidden_rows() > 0 {
            page = page.child(skeleton::shelf("home-more-sk", columns));
        }
        page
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

/// The `from <addon>` pill beside a row title.
fn source_pill(addon: &str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(28.))
        .px_3()
        .rounded_full()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_card())
        .text_size(px(12.))
        .child(div().text_color(theme::muted()).child("from"))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(addon.to_owned()),
        )
}

fn render_row(
    index: usize,
    row: &Row,
    columns: usize,
    posters: &Entity<Posters>,
    cx: &mut Context<HomeScreen>,
) -> impl IntoElement {
    let more = row.more();
    // "See all" opens a row the first time; after that the button under the grid goes on.
    let see_all =
        (!row.opened && more != More::None).then(|| {
            div()
                .id(("see-all", index))
                .ml_auto()
                .text_size(px(14.))
                .text_color(theme::muted())
                .cursor_pointer()
                .hover(|style| style.text_color(theme::text()))
                .child("See all →")
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.send(Msg::More { row: index }, cx)
                }))
        });
    let header = div()
        .flex()
        .items_center()
        .gap_3p5()
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(row.title.clone()),
        )
        .child(source_pill(&row.source))
        .children(see_all);
    let body = match &row.state {
        RowState::Loading => skeleton::poster_line(("row-sk", index), columns).into_any_element(),
        RowState::Failed(text) => div()
            .flex()
            .items_center()
            .gap_3()
            .child(notice(
                format!("{} could not load this row: {text}", row.source),
                theme::danger(),
            ))
            .child(
                button(("retry-row", index), "Try again", Kind::Ghost)
                    .on_click(cx.listener(|_this, _event, _window, cx| cx.emit(Action::Reload))),
            )
            .into_any_element(),
        RowState::Empty => notice("This list is empty.", theme::muted()).into_any_element(),
        RowState::Items(_) => grid(index, row, columns, posters, cx).into_any_element(),
    };
    let footer = (row.opened && more != More::None).then(|| {
        let control = match more {
            More::Loading => loading_button(("more", index), "Loading…"),
            _ => button(("more", index), "Show more", Kind::Ghost).on_click(cx.listener(
                move |this, _event, _window, cx| this.send(Msg::More { row: index }, cx),
            )),
        };
        div().flex().justify_center().child(control)
    });
    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(header)
        .child(body)
        .children(footer)
}

fn grid(
    index: usize,
    row: &Row,
    columns: usize,
    posters: &Entity<Posters>,
    cx: &mut Context<HomeScreen>,
) -> Div {
    let mut grid = div()
        .grid()
        .grid_cols(u16::try_from(columns).unwrap_or(8))
        .gap_x_4()
        .gap_y_7();
    for (card_index, card) in row.visible().iter().enumerate() {
        let image = card
            .poster
            .as_ref()
            .and_then(|url| posters.read(cx).get(url));
        let poster = poster::card(
            ("card", index * 10_000 + card_index),
            &card.title,
            card.year.as_deref(),
            image,
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            this.send(
                Msg::OpenCard {
                    row: index,
                    index: card_index,
                },
                cx,
            )
        }));
        grid = grid.child(poster);
    }
    grid
}
