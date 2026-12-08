//! The Library screen of the design. "Continue watching" is real (engine decision 043);
//! Movies and Series stay empty and say so, because the engine keeps no library of saved
//! titles yet. The sort control is shown switched off.

use duckly::model::Url;
use gpui::{
    Context, Div, Entity, EventEmitter, FontWeight, IntoElement, Render, Subscription, Window, div,
    prelude::*, px,
};

use super::model::ContinueCard;
use crate::action::Action;
use crate::navigator::Route;
use crate::posters::Posters;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::layout::{heading, tab};
use crate::widgets::poster;

/// The tabs of the design.
const TABS: [&str; 3] = ["Continue watching", "Movies", "Series"];

/// Columns of the continue-watching grid.
const COLUMNS: u16 = 4;

/// The library screen entity.
pub struct LibraryScreen {
    tab: usize,
    /// Started, unfinished titles, most recent first.
    cards: Vec<ContinueCard>,
    /// Poster images, shared by the screens.
    posters: Entity<Posters>,
    _posters_changed: Subscription,
}

impl LibraryScreen {
    /// An empty library drawing its posters from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        Self {
            tab: 0,
            cards: Vec::new(),
            posters,
            _posters_changed: posters_changed,
        }
    }

    /// New continue-watching cards from the engine.
    pub fn set_continue(&mut self, cards: Vec<ContinueCard>, cx: &mut Context<Self>) {
        if cards != self.cards {
            self.cards = cards;
            cx.notify();
        }
    }

    fn count(&self, tab: usize) -> usize {
        if tab == 0 { self.cards.len() } else { 0 }
    }

    fn continue_grid(&self, cx: &mut Context<Self>) -> Div {
        let wanted: Vec<Url> = self
            .cards
            .iter()
            .filter_map(|card| card.poster.clone())
            .collect();
        if !wanted.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(wanted, cx));
        }
        let mut grid = div().grid().grid_cols(COLUMNS).gap_x_5().gap_y_8();
        for (index, card) in self.cards.iter().enumerate() {
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let media = card.media.clone();
            grid = grid.child(
                poster::frame(
                    ("library-continue", index),
                    &card.title,
                    card.caption.as_deref(),
                    image,
                    card.fraction(),
                )
                .on_click(cx.listener(move |_this, _event, _window, cx| {
                    cx.emit(Action::Navigate(Route::Detail(media.clone())))
                })),
            );
        }
        grid
    }

    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let (headline, text) = if self.tab == 0 {
            (
                "Nothing started yet",
                "Titles you start in mpv show up here with how far you got, so you can pick \
                 them up again.",
            )
        } else {
            (
                "Nothing saved yet",
                "Duckly does not keep a library of saved titles yet. They will show up here \
                 once it does.",
            )
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .py_24()
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(headline),
            )
            .child(
                div()
                    .max_w(px(560.))
                    .text_center()
                    .text_color(theme::muted())
                    .child(text),
            )
            .child(button("library-home", "Browse Home", Kind::Ghost).on_click(
                cx.listener(|_this, _event, _window, cx| cx.emit(Action::Navigate(Route::Home))),
            ))
    }
}

impl EventEmitter<Action> for LibraryScreen {}

impl Render for LibraryScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = div()
            .flex()
            .gap_7()
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM);
        for (index, label) in TABS.iter().enumerate() {
            let text = format!("{label} · {}", self.count(index));
            tabs = tabs.child(
                tab(("library-tab", index), text, index == self.tab).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        this.tab = index;
                        cx.notify();
                    },
                )),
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
        let body = if self.tab == 0 && !self.cards.is_empty() {
            self.continue_grid(cx)
        } else {
            self.empty(cx)
        };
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
            .child(body)
    }
}
