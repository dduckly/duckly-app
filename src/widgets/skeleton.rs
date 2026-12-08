//! Loading placeholders: soft grey shapes where content will appear. One animation per
//! group (not per shape) keeps them cheap.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Div, ElementId, IntoElement, div, prelude::*, pulsating_between, px,
};

use crate::theme;
use crate::widgets::poster::POSTER_RATIO;

/// One pulse, dim to bright and back.
const PULSE: Duration = Duration::from_millis(1400);

/// Makes `shape` pulse. `id` must be unique among its siblings.
pub fn pulse(id: impl Into<ElementId>, shape: Div) -> impl IntoElement {
    shape.with_animation(
        id,
        Animation::new(PULSE)
            .repeat()
            .with_easing(pulsating_between(0.35, 0.85)),
        |shape, delta| shape.opacity(delta),
    )
}

/// A grey rounded block.
pub fn block(width: f32, height: f32) -> Div {
    div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .rounded(px(8.))
        .bg(theme::surface_hi())
}

fn poster() -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2p5()
        .min_w_0()
        .child(
            div()
                .w_full()
                .aspect_ratio(POSTER_RATIO)
                .rounded(px(8.))
                .bg(theme::surface_hi()),
        )
        .child(block(110., 14.))
        .child(block(40., 12.))
}

/// One line of a poster grid.
fn grid(count: usize, columns: usize) -> Div {
    div()
        .grid()
        .grid_cols(u16::try_from(columns).unwrap_or(8))
        .gap_4()
        .children((0..count).map(|_| poster()))
}

/// A whole home row: a title and one line of posters.
pub fn shelf(id: impl Into<ElementId>, columns: usize) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(block(260., 26.))
            .child(grid(columns, columns)),
    )
}

/// One line of posters, where a row's titles will be.
pub fn poster_line(id: impl Into<ElementId>, columns: usize) -> impl IntoElement {
    pulse(id, grid(columns, columns))
}

/// A grid of posters (search results).
pub fn poster_grid(id: impl Into<ElementId>, count: usize, columns: usize) -> impl IntoElement {
    pulse(id, grid(count, columns))
}

/// Full-width rows (addons, streams).
pub fn rows(id: impl Into<ElementId>, count: usize, height: f32) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .flex_col()
            .gap_2()
            .children((0..count).map(move |_| {
                div()
                    .h(px(height))
                    .rounded(px(10.))
                    .bg(theme::surface())
            })),
    )
}

/// Addon cards in a grid of three.
pub fn cards(id: impl Into<ElementId>, count: usize) -> impl IntoElement {
    pulse(
        id,
        div().grid().grid_cols(3).gap_5().children((0..count).map(|_| {
            div()
                .h(px(196.))
                .rounded(px(12.))
                .bg(theme::surface())
                .border_1()
                .border_color(theme::border_card())
        })),
    )
}

/// The text of a detail while it loads: title, facts and a few lines, bottom left.
pub fn hero(id: impl Into<ElementId>) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .flex_col()
            .justify_end()
            .gap_5()
            .min_h(px(520.))
            .px_12()
            .pb_12()
            .child(block(64., 14.))
            .child(block(420., 60.))
            .child(block(280., 16.))
            .child(block(520., 14.))
            .child(block(480., 14.))
            .child(block(300., 14.)),
    )
}
