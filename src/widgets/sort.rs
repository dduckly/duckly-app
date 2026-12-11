//! The sort control of the design: `Sort  Recently added ▾`. A click opens a menu of
//! orders under it, with the current one marked. The screen keeps which order is picked
//! and whether the menu is open, and closes it on a click anywhere else.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, MouseDownEvent, SharedString,
    Stateful, Window, deferred, div, prelude::*, px,
};

use crate::theme;
use crate::widgets::icon::{Icon, icon};

/// Whether a sort menu is open. A press outside the menu closes it; when that press was
/// on the control itself, the click that follows must not open it again.
#[derive(Debug, Default)]
pub struct MenuState {
    open: bool,
    closed_at: Option<Instant>,
}

impl MenuState {
    /// The menu shows.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The control was clicked: open the menu, or close it.
    pub fn toggle(&mut self) {
        // The press of this click already closed it (outside the menu).
        if self
            .closed_at
            .take()
            .is_some_and(|at| at.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.open = !self.open;
    }

    /// A press outside the menu. True when that closed it.
    pub fn press_outside(&mut self) -> bool {
        if !self.open {
            return false;
        }
        self.open = false;
        self.closed_at = Some(Instant::now());
        true
    }

    /// An order was picked.
    pub fn close(&mut self) {
        self.open = false;
        self.closed_at = None;
    }
}

/// The control: what it sorts by, and the arrow. `open` lights it while its menu shows.
pub fn control(
    id: impl Into<ElementId>,
    current: impl Into<SharedString>,
    open: bool,
) -> Stateful<Div> {
    labeled(id, "Sort", current, open)
}

/// The same control for another choice: `Genre  Action ▾`.
pub fn labeled(
    id: impl Into<ElementId>,
    label: &'static str,
    current: impl Into<SharedString>,
    open: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(36.))
        .px_4()
        .rounded(px(18.))
        .border_1()
        .border_color(if open {
            theme::white(0.3)
        } else {
            theme::white(0.14)
        })
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme::white(0.06)))
        .child(
            div()
                .text_color(theme::muted())
                .font_weight(FontWeight::NORMAL)
                .child(label),
        )
        .child(current.into())
        .child(div().text_color(theme::muted()).child("▾"))
}

/// The menu under the control, right-aligned with it and drawn over what follows.
/// `options` are made with [`option`]; `outside` hears a press anywhere else (give it to
/// [`MenuState::press_outside`]).
pub fn menu(
    options: Vec<Stateful<Div>>,
    outside: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    deferred(
        div()
            .on_mouse_down_out(outside)
            .absolute()
            .top(px(42.))
            .right_0()
            .min_w(px(200.))
            .flex()
            .flex_col()
            .p_1p5()
            .rounded(px(14.))
            .bg(theme::bg_alpha(0.97))
            .border_1()
            .border_color(theme::white(0.1))
            .shadow_lg()
            .children(options),
    )
    .with_priority(1)
    .into_any_element()
}

/// One order in the menu; the caller adds `.on_click(..)`.
pub fn option(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .h(px(34.))
        .px_3()
        .rounded(px(9.))
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::white(0.08)))
        .when(selected, |row| {
            row.text_color(theme::accent())
                .font_weight(FontWeight::MEDIUM)
        })
        .child(label.into())
        // An icon, not "✓": some fonts draw that character as an emoji.
        .children(selected.then(|| icon(Icon::Check, 12., theme::accent())))
}
