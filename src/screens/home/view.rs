//! GPUI view of the home screen: one horizontal row of posters per shelf.

use std::collections::BTreeMap;

use duckly::model::ProviderId;
use duckly::protocol::HomeView;
use gpui::{
    Context, EventEmitter, FontWeight, IntoElement, Render, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};

use super::model::{HomeModel, More, Msg, Row, RowState};
use crate::action::Action;
use crate::navigator::Route;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::notice::notice;
use crate::widgets::icon::spinner;
use crate::widgets::poster;
use crate::widgets::skeleton;

/// The home screen entity. It owns the model and reports user input as an `Action`.
#[derive(Default)]
pub struct HomeScreen {
    model: HomeModel,
}

impl HomeScreen {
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
}

impl EventEmitter<Action> for HomeScreen {}

impl Render for HomeScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .id("home")
            .flex_1()
            .overflow_y_scroll()
            // One axis per trackpad gesture: a sideways swipe over a row never moves the page.
            .restrict_scroll_to_axis()
            .flex()
            .flex_col()
            .gap_8()
            .px_8()
            .pt_2()
            .pb_10();
        if !self.model.is_loaded() {
            return page.children((0..3).map(|n| skeleton::poster_row(("home-sk", n), 8)));
        }
        if self.model.is_empty() {
            return page.child(empty_state(cx));
        }
        for (index, row) in self.model.rows().iter().enumerate() {
            page = page.child(render_row(index, row, cx));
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

fn render_row(index: usize, row: &Row, cx: &mut Context<HomeScreen>) -> impl IntoElement {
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
        RowState::Failed(text) => notice(
            format!("{} could not load this row: {text}", row.source),
            theme::danger(),
        )
        .into_any_element(),
        RowState::Empty => notice("This list is empty.", theme::muted()).into_any_element(),
        RowState::Items(_) => div()
            .relative()
            .child(strip(index, row, cx))
            .child(edge_fade())
            .into_any_element(),
    };
    div().flex().flex_col().gap_3().child(header).child(body)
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

fn strip(index: usize, row: &Row, cx: &mut Context<HomeScreen>) -> impl IntoElement {
    let mut strip = div()
        .id(("row", index))
        .flex()
        .flex_row()
        .gap_4()
        .w_full()
        .pb_3()
        .overflow_x_scroll()
        // A vertical wheel scrolls the page, not this row (GPUI would turn it sideways).
        .restrict_scroll_to_axis();
    for (card_index, card) in row.visible().iter().enumerate() {
        let poster = poster::card(("card", card_index), &card.title, card.year.as_deref())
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
