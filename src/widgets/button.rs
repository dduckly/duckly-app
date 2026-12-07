//! Pill buttons and chips.

use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px};

use crate::theme;
use crate::widgets::icon::{Icon, icon, spinner};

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

fn shell(id: impl Into<ElementId>, kind: Kind) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(36.))
        .px_4()
        .rounded_full()
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM);
    match kind {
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
    }
}

/// A pill button with a label. The caller adds `.on_click(..)`.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: Kind,
) -> Stateful<Div> {
    shell(id, kind).child(label.into())
}

/// A pill button with an icon before the label.
pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: impl Into<SharedString>,
    kind: Kind,
) -> Stateful<Div> {
    let color = if kind == Kind::Disabled {
        theme::muted()
    } else {
        theme::text()
    };
    shell(id, kind)
        .pl_3()
        .child(icon(glyph, 16., color))
        .child(label.into())
}

/// A disabled pill with a spinner: the action is on its way.
pub fn loading_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    shell(id, Kind::Disabled)
        .pl_3()
        .child(spinner("spin", 16., theme::muted()))
        .child(label.into())
}

/// A small read-only label such as a genre.
pub fn chip(label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(26.))
        .px_3()
        .rounded_full()
        .bg(theme::surface_hi())
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(label.into())
}
