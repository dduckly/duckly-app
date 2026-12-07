//! Loading placeholders: soft grey shapes where content will appear. One animation per
//! group (not per shape) keeps them cheap.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Div, ElementId, IntoElement, div, prelude::*, pulsating_between, px,
};

use crate::theme;
use crate::widgets::poster::{CARD_HEIGHT, CARD_WIDTH};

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
        .flex_none()
        .gap_2()
        .child(block(CARD_WIDTH, CARD_HEIGHT).rounded(px(14.)))
        .child(block(CARD_WIDTH * 0.7, 14.))
        .child(block(40., 12.))
}

/// Posters in a row, cut at the right edge like a real row.
pub fn poster_strip(id: impl Into<ElementId>, count: usize) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .gap_4()
            .overflow_hidden()
            .children((0..count).map(|_| poster())),
    )
}

/// A whole home row: a title bar and posters.
pub fn poster_row(id: impl Into<ElementId>, count: usize) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(block(240., 22.))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .overflow_hidden()
                    .children((0..count).map(|_| poster())),
            ),
    )
}

/// A grid of posters (search results).
pub fn poster_grid(id: impl Into<ElementId>, count: usize) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .flex_wrap()
            .gap_4()
            .children((0..count).map(|_| poster())),
    )
}

/// Full-width rows (addons, streams).
pub fn rows(id: impl Into<ElementId>, count: usize, height: f32) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .flex_col()
            .gap_2()
            .max_w(px(900.))
            .children((0..count).map(move |_| {
                div()
                    .h(px(height))
                    .rounded(px(14.))
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::border())
            })),
    )
}

/// The top of a detail screen: poster, title, facts and a few lines of text.
pub fn hero(id: impl Into<ElementId>) -> impl IntoElement {
    pulse(
        id,
        div()
            .flex()
            .gap_8()
            .px_8()
            .pt_8()
            .child(block(200., 300.).rounded(px(14.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .justify_end()
                    .gap_4()
                    .child(block(360., 38.))
                    .child(block(160., 16.))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(block(70., 26.).rounded_full())
                            .child(block(80., 26.).rounded_full())
                            .child(block(64., 26.).rounded_full()),
                    )
                    .child(block(560., 14.))
                    .child(block(520., 14.))
                    .child(block(300., 14.)),
            ),
    )
}
