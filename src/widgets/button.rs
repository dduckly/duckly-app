//! Pill buttons, filter pills, chips and tags in the design's style.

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
            .text_color(theme::ink())
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|style| style.bg(theme::accent_hi()))
            // A press dims it for as long as the button is held.
            .active(|style| style.opacity(0.8)),
        Kind::Ghost => base
            .border_1()
            .border_color(theme::border_button())
            .text_color(theme::text())
            .cursor_pointer()
            .hover(|style| style.bg(theme::surface_hi()).border_color(theme::muted()))
            .active(|style| style.opacity(0.8)),
        Kind::Disabled => base
            .border_1()
            .border_color(theme::border_pill())
            .text_color(theme::muted())
            .opacity(0.6),
    }
}

/// A pill button with an icon before its label. The caller adds `.on_click(..)`.
pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: impl Into<SharedString>,
    kind: Kind,
) -> Stateful<Div> {
    let color = match kind {
        Kind::Primary => theme::ink(),
        Kind::Ghost => theme::text(),
        Kind::Disabled => theme::muted(),
    };
    shell(id, kind)
        .child(icon(glyph, 16., color))
        .child(label.into())
}

/// An outlined button for something that deletes, icon and label in red. The caller
/// adds `.on_click(..)`.
pub fn danger_button(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    shell(id, Kind::Ghost)
        .text_color(theme::danger())
        .child(icon(glyph, 16., theme::danger()))
        .child(label.into())
}

/// A pill button with a label. The caller adds `.on_click(..)`.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: Kind,
) -> Stateful<Div> {
    shell(id, kind).child(label.into())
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
        .flex_none()
        .items_center()
        .h(px(26.))
        .px_3()
        .rounded_full()
        .border_1()
        .border_color(theme::border_pill())
        .text_size(px(12.))
        .text_color(theme::secondary())
        .child(label.into())
}

/// A filter pill: filled with the text color when selected, outlined otherwise.
/// `small` is the 28 px pill of the streams panel; others are 34 px. The caller adds
/// `.on_click(..)`.
pub fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    small: bool,
) -> Stateful<Div> {
    let (height, size) = if small { (28., 12.) } else { (34., 14.) };
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(height))
        .px(px(if small { 12. } else { 16. }))
        .rounded_full()
        .text_size(px(size))
        .cursor_pointer()
        .child(label.into());
    if selected {
        base.bg(theme::text())
            .text_color(theme::bg())
            .font_weight(FontWeight::MEDIUM)
    } else {
        base.border_1()
            .border_color(theme::border_pill())
            .text_color(theme::secondary())
            .hover(|style| style.border_color(theme::muted()).text_color(theme::text()))
    }
}

/// A small monospace tag such as an age rating or a shortcut: `16+`, `⌘K`.
pub fn tag(label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border_pill())
        .font_family(theme::MONO)
        .text_size(px(11.))
        .text_color(theme::muted())
        .child(label.into())
}

/// A 30 px filter pill with its count in mono after the label (the design's Search,
/// Library and Addons filters): light and filled when selected, outlined otherwise.
/// The caller adds `.on_click(..)`.
pub fn count_pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    count: usize,
    selected: bool,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(30.))
        .px_3()
        .rounded(px(15.))
        .border_1()
        .text_size(px(13.))
        .cursor_pointer()
        .child(label.into())
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(10.))
                .opacity(0.7)
                .child(count.to_string()),
        );
    if selected {
        base.bg(theme::text())
            .border_color(theme::text())
            .text_color(theme::bg())
            .font_weight(FontWeight::MEDIUM)
    } else {
        base.border_color(theme::white(0.12))
            .text_color(theme::text_soft())
            .hover(|style| style.bg(theme::white(0.06)))
    }
}

/// The design's 44 × 26 switch, lit when on. The caller adds an id and `.on_click(..)`.
pub fn switch(on: bool) -> Div {
    let knob = div().absolute().top(px(3.)).size(px(20.)).rounded_full();
    let knob = if on {
        knob.right(px(3.)).bg(theme::text())
    } else {
        knob.left(px(3.)).bg(theme::secondary())
    };
    div()
        .relative()
        .flex_none()
        .w(px(44.))
        .h(px(26.))
        .rounded(px(13.))
        .bg(if on {
            theme::accent()
        } else {
            theme::white(0.14)
        })
        .child(knob)
}
