//! The Library screen of the design, as a layout only: the engine keeps no library or
//! watch progress yet, and the app writes nothing to disk (spec 10). The tabs switch,
//! every list is empty and says so, and the sort control is shown switched off.

use gpui::{Context, EventEmitter, FontWeight, IntoElement, Render, Window, div, prelude::*, px};

use crate::action::Action;
use crate::navigator::Route;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::layout::{heading, tab};

/// The tabs of the design.
const TABS: [&str; 3] = ["Continue watching", "Movies", "Series"];

/// The library screen entity.
#[derive(Default)]
pub struct LibraryScreen {
    tab: usize,
}

impl EventEmitter<Action> for LibraryScreen {}

impl Render for LibraryScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = div().flex().gap_7().text_size(px(15.)).font_weight(FontWeight::MEDIUM);
        for (index, label) in TABS.iter().enumerate() {
            tabs = tabs.child(
                tab(("library-tab", index), format!("{label} · 0"), index == self.tab).on_click(
                    cx.listener(move |this, _event, _window, cx| {
                        this.tab = index;
                        cx.notify();
                    }),
                ),
            );
        }
        let sort = div()
            .flex()
            .items_center()
            .gap_2()
            .h(px(36.))
            .px_3p5()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border_pill())
            .text_size(px(13.))
            .opacity(0.5)
            .child(div().text_color(theme::muted()).child("Sort"))
            .child("Recently watched ▾");
        let header = div()
            .flex()
            .items_end()
            .justify_between()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(heading("Library"))
                    .child(tabs),
            )
            .child(sort);
        let what = TABS.get(self.tab).copied().unwrap_or("Continue watching");
        let empty = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .py_24()
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{what}: nothing here yet")),
            )
            .child(
                div()
                    .max_w(px(560.))
                    .text_color(theme::muted())
                    .child(
                        "Duckly does not keep a library or watch progress yet. Titles you \
                         save and what you watch will show up here once it does.",
                    ),
            )
            .child(
                button("library-home", "Browse Home", Kind::Ghost).on_click(cx.listener(
                    |_this, _event, _window, cx| cx.emit(Action::Navigate(Route::Home)),
                )),
            );
        div()
            .id("library")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_8()
            .px_12()
            .pt_10()
            .pb_12()
            .child(header)
            .child(empty)
    }
}
