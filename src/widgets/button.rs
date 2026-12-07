//! Pill buttons and chips.

use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px};

use crate::theme;

/// Look of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The main action on a screen.
    Primary,
    /// A quieter action or a selectable chip.
    Ghost,
    /// Not available yet: drawn dim, no pointer.
    Disabled,
}

/// A pill button. The caller adds `.on_click(..)`.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: Kind) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_5()
        .py_2()
        .rounded_full()
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM);
    let styled = match kind {
        Kind::Primary => base
            .bg(theme::accent())
            .text_color(theme::text())
            .cursor_pointer()
            .hover(|style| style.bg(theme::accent_hi())),
        Kind::Ghost => base
            .bg(theme::surface_hi())
            .border_1()
            .border_color(theme::border())
            .text_color(theme::text())
            .cursor_pointer()
            .hover(|style| style.border_color(theme::accent())),
        Kind::Disabled => base
            .bg(theme::surface_hi())
            .text_color(theme::muted())
            .opacity(0.6),
    };
    styled.child(label.into())
}

/// A small read-only label such as a genre.
pub fn chip(label: impl Into<SharedString>) -> Div {
    div()
        .px_3()
        .py_1()
        .rounded_full()
        .bg(theme::surface_hi())
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(label.into())
}
