//! Page furniture shared by the screens: titles, counts and section labels.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use crate::theme;

/// Line height of a title of `size` px in a row with smaller texts beside it.
pub fn title_line(size: f32) -> f32 {
    (size * 1.3).round()
}

/// Puts a `size` px text on the baseline of a `title_size` px title whose line height is
/// `line`, in a flex row whose items start at the top.
///
/// GPUI tells the layout no text baselines, so `items_baseline` lines up the bottoms of
/// the boxes and a small text ends up below the title's baseline. Here the text gets the
/// title's line height instead; GPUI centres glyphs in their line, which puts a baseline
/// about 0.36 × the font size below the middle, so the smaller text moves down by the
/// difference.
pub fn on_baseline<E: Styled>(text: E, title_size: f32, line: f32, size: f32) -> E {
    text.text_size(px(size))
        .line_height(px(line))
        .pt(px(((title_size - size) * 0.36).max(0.0)))
}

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
        .items_start()
        .gap_3()
        .min_w_0()
        .child(heading(text).truncate())
        .children(count.map(|count| heading_counter(count.to_string())))
}

/// The count after a screen title, on its baseline.
pub fn heading_counter(count: impl Into<SharedString>) -> Div {
    on_baseline(
        div()
            .flex_none()
            .font_family(theme::MONO)
            .text_color(theme::muted()),
        40.,
        44.,
        14.,
    )
    .child(count.into())
}

/// A section title with a count in mono after it: `Continue watching 4`.
pub fn section_title(text: impl Into<SharedString>, size: f32, count: Option<usize>) -> Div {
    let line = title_line(size);
    div()
        .flex()
        .items_start()
        .gap_3()
        .min_w_0()
        .child(
            div()
                .text_size(px(size))
                .line_height(px(line))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(text.into()),
        )
        .children(count.map(|count| {
            on_baseline(
                div()
                    .flex_none()
                    .font_family(theme::MONO)
                    .text_color(theme::muted()),
                size,
                line,
                13.,
            )
            .child(count.to_string())
        }))
}
