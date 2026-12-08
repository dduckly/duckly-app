//! Page furniture shared by the screens: titles, text tabs and section labels.

use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px};

use crate::theme;

/// A screen title, 40 px semibold, as the design sets Search, Library, Addons and Settings.
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(40.))
        .line_height(px(44.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A text tab with the accent underline when selected. The caller adds `.on_click(..)`.
pub fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .pb_2()
        .cursor_pointer()
        .border_b_2()
        .border_color(if selected {
            theme::accent()
        } else {
            theme::bg_clear()
        })
        .text_color(if selected {
            theme::text()
        } else {
            theme::muted()
        })
        .hover(|style| style.text_color(theme::text()))
        .child(label.into())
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
