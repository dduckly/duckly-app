//! GPUI view of the home screen: one horizontal row of posters per shelf.

use std::collections::{BTreeMap, HashMap};

use duckly::model::{ProviderId, Url};
use duckly::protocol::HomeView;
use gpui::{
    Context, Entity, EventEmitter, FontWeight, IntoElement, Render, ScrollDelta, ScrollHandle,
    Subscription, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};

use super::model::{HomeModel, More, Msg, Row, RowState};
use crate::action::Action;
use crate::navigator::Route;
use crate::posters::Posters;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::icon::spinner;
use crate::widgets::notice::notice;
use crate::widgets::poster;
use crate::widgets::skeleton;

/// How close to an end (in pixels) scrolling must come before more is drawn or loaded.
/// About two posters sideways, a bit more than a row downwards.
const LOOKAHEAD_X: f32 = 2.0 * poster::CARD_WIDTH;
const LOOKAHEAD_Y: f32 = 480.0;

/// The home screen entity. It owns the model and reports user input as an `Action`.
pub struct HomeScreen {
    model: HomeModel,
    /// Scroll position of the page, to draw more rows near its bottom.
    page_scroll: ScrollHandle,
    /// Scroll position of each row, by row key, to load more near its right end.
    row_scrolls: HashMap<(String, String), ScrollHandle>,
    /// Poster images, shared by the screens.
    posters: Entity<Posters>,
    _posters_changed: Subscription,
}

impl HomeScreen {
    /// An empty home that draws its posters from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        Self {
            model: HomeModel::default(),
            page_scroll: ScrollHandle::new(),
            row_scrolls: HashMap::new(),
            posters,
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

    /// A row scrolled sideways: near its right end, reveal or load the next titles.
    fn row_scrolled(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.model.visible_rows().get(index) else {
            return;
        };
        if !matches!(row.more(), More::Reveal(_) | More::Fetch) {
            return;
        }
        let Some(handle) = self.row_scrolls.get(&row.key()) else {
            return;
        };
        let offset = handle.offset();
        let max = handle.max_offset();
        if max.x + offset.x <= px(LOOKAHEAD_X) {
            let action = self.model.update(Msg::More { row: index });
            if action != Action::None {
                cx.emit(action);
            }
            cx.notify();
        }
    }
}

impl EventEmitter<Action> for HomeScreen {}

impl Render for HomeScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .id("home")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .on_scroll(cx.listener(|this, _event, _window, cx| this.page_scrolled(cx)))
            .flex()
            .flex_col()
            .gap_8()
            .px_8()
            .pt_2()
            .pb_10();
        if !self.model.is_loaded() {
            return page.children((0..3_usize).map(|n| skeleton::poster_row(("home-sk", n), 8)));
        }
        if self.model.is_empty() {
            return page.child(empty_state(cx));
        }
        // Forget scroll handles of rows that are gone.
        let keys: Vec<(String, String)> = self.model.rows().iter().map(Row::key).collect();
        self.row_scrolls.retain(|key, _| keys.contains(key));
        // Ask for the posters about to be drawn; the rest load when they come into view.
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
            let handle = self.row_scrolls.entry(row.key()).or_default().clone();
            page = page.child(render_row(index, row, handle, &self.posters, cx));
        }
        if self.model.hidden_rows() > 0 {
            page = page.child(skeleton::poster_row("home-more-sk", 8));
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
                .text_size(px(24.))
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

fn render_row(
    index: usize,
    row: &Row,
    scroll: ScrollHandle,
    posters: &Entity<Posters>,
    cx: &mut Context<HomeScreen>,
) -> impl IntoElement {
    let header = div()
        .flex()
        .items_baseline()
        .gap_3()
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(row.title.clone()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(row.source.clone()),
        );
    let body = match &row.state {
        RowState::Loading => skeleton::poster_strip(("row-sk", index), 8).into_any_element(),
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
        RowState::Items(_) => div()
            .relative()
            // Runs after the row has scrolled and before the page: a mostly sideways
            // swipe (and its momentum) stops here, so it never moves the page.
            .on_scroll(|event, _window, cx| {
                if mostly_sideways(&event.delta) {
                    cx.stop_propagation();
                }
            })
            .child(strip(index, row, scroll, posters, cx))
            .child(edge_fade())
            .into_any_element(),
    };
    div().flex().flex_col().gap_3().child(header).child(body)
}

/// True when a scroll moves more sideways than up or down.
fn mostly_sideways(delta: &ScrollDelta) -> bool {
    match delta {
        ScrollDelta::Pixels(point) => point.x.abs() > point.y.abs(),
        ScrollDelta::Lines(point) => point.x.abs() > point.y.abs(),
    }
}

/// Fades the right edge, so a cut poster reads as "scroll for more".
fn edge_fade() -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(56.))
        .bg(linear_gradient(
            90.,
            linear_color_stop(theme::bg_clear(), 0.0),
            linear_color_stop(theme::bg(), 1.0),
        ))
}

fn strip(
    index: usize,
    row: &Row,
    scroll: ScrollHandle,
    posters: &Entity<Posters>,
    cx: &mut Context<HomeScreen>,
) -> impl IntoElement {
    let mut strip = div()
        .id(("row", index))
        .flex()
        .flex_row()
        .gap_4()
        .w_full()
        .pb_3()
        .overflow_x_scroll()
        .track_scroll(&scroll)
        .on_scroll(cx.listener(move |this, _event, _window, cx| this.row_scrolled(index, cx)))
        // A vertical wheel scrolls the page, not this row (GPUI would turn it sideways).
        .restrict_scroll_to_axis();
    for (card_index, card) in row.visible().iter().enumerate() {
        let image = card
            .poster
            .as_ref()
            .and_then(|url| posters.read(cx).get(url));
        let poster = poster::card(
            ("card", card_index),
            &card.title,
            card.year.as_deref(),
            image,
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            let action = this.model.update(Msg::OpenCard {
                row: index,
                index: card_index,
            });
            cx.emit(action);
        }));
        strip = strip.child(poster);
    }
    let (big, small) = match row.more() {
        More::None => return strip,
        More::Reveal(hidden) => (format!("+{hidden}"), "show more"),
        More::Fetch => ("More".to_owned(), "load the next page"),
        More::Loading => (String::new(), "loading the next page"),
    };
    let clickable = !matches!(row.more(), More::Loading);
    let headline = if clickable {
        div()
            .text_size(px(22.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(big)
            .into_any_element()
    } else {
        spinner("more-spin", 26., theme::accent()).into_any_element()
    };
    strip.child(
        div()
            .id(("more", index))
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .w(px(poster::CARD_WIDTH))
            .h(px(poster::CARD_HEIGHT))
            .rounded(px(14.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border())
            .when(clickable, |tile| {
                tile.cursor_pointer()
                    .hover(|style| style.border_color(theme::accent()))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        let action = this.model.update(Msg::More { row: index });
                        if action != Action::None {
                            cx.emit(action);
                        }
                        cx.notify();
                    }))
            })
            .child(headline)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(small),
            ),
    )
}
