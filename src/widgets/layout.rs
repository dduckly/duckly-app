//! Page furniture shared by the screens: titles, counts and section labels.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use crate::theme;

/// A screen title, 40 px semibold, as the design sets Search, Library, Addons and Settings.
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(40.))
        .line_height(px(44.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A small uppercase label above a group of settings or a list: `SUBTITLES`.
pub fn section_label(text: impl Into<SharedString>) -> Div {
    div()
        .pb_2()
        .font_family(theme::MONO)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::muted())
        .child(text.into())
}

/// A screen title with a count in mono after it: `Library 28`.
pub fn heading_count(text: impl Into<SharedString>, count: Option<usize>) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap_3()
        .min_w_0()
        .child(heading(text).truncate())
        .children(count.map(|count| {
            div()
                .flex_none()
                .font_family(theme::MONO)
                .text_size(px(14.))
                .text_color(theme::muted())
                .child(count.to_string())
        }))
}

/// A section title with a count in mono after it: `Continue watching 4`.
pub fn section_title(text: impl Into<SharedString>, size: f32, count: Option<usize>) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap_3()
        .min_w_0()
        .child(
            div()
                .text_size(px(size))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(text.into()),
        )
        .children(count.map(|count| {
            div()
                .flex_none()
                .font_family(theme::MONO)
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(count.to_string())
        }))
}
