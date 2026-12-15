//! The Library screen of the design: "Continue watching" (engine decision 043) and the
//! saved titles split into Movies and Series (engine decision 047). The sort control
//! orders them by time or by title; the engine gives them most recent first.

use duckly::model::Url;
use duckly::protocol::Command;
use gpui::{
    Context, Div, Entity, EventEmitter, FontWeight, IntoElement, Render, SharedString,
    Subscription, Window, div, prelude::*, px,
};

use super::model::{ContinueCard, LibrarySort, SavedCard, Shelf};
use crate::action::Action;
use crate::navigator::Route;
use crate::posters::Posters;
use crate::screens::home::columns_for;
use crate::theme;
use crate::widgets::button::{Kind, button, count_pill};
use crate::widgets::layout::heading_count;
use crate::widgets::poster;
use crate::widgets::sort;

/// The filter pills (the design's "In progress", "Movies", "Series").
const TABS: [&str; 3] = ["In progress", "Movies", "Series"];

/// Columns of the continue-watching grid.
const COLUMNS: u16 = 4;

/// The library screen entity.
pub struct LibraryScreen {
    tab: usize,
    /// Started, unfinished titles, most recent first.
    cards: Vec<ContinueCard>,
    /// Saved titles, most recently added first.
    saved: Vec<SavedCard>,
    /// How both grids are ordered, and whether its menu is open.
    sort: LibrarySort,
    sort_menu: sort::MenuState,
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
            saved: Vec::new(),
            sort: LibrarySort::default(),
            sort_menu: sort::MenuState::default(),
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

    /// New saved titles from the engine.
    pub fn set_saved(&mut self, saved: Vec<SavedCard>, cx: &mut Context<Self>) {
        if saved != self.saved {
            self.saved = saved;
            cx.notify();
        }
    }

    /// The shelf of a tab; the first tab is Continue watching.
    fn shelf(tab: usize) -> Option<Shelf> {
        match tab {
            1 => Some(Shelf::Movies),
            2 => Some(Shelf::Series),
            _ => None,
        }
    }

    fn count(&self, tab: usize) -> usize {
        match Self::shelf(tab) {
            None => self.cards.len(),
            Some(shelf) => self
                .saved
                .iter()
                .filter(|card| shelf.holds(&card.media))
                .count(),
        }
    }

    fn saved_grid(&self, shelf: Shelf, columns: usize, cx: &mut Context<Self>) -> Div {
        let held: Vec<&SavedCard> = self
            .saved
            .iter()
            .filter(|card| shelf.holds(&card.media))
            .collect();
        let titles: Vec<&str> = held.iter().map(|card| card.title.as_str()).collect();
        let shown: Vec<&SavedCard> = self
            .sort
            .order(&titles)
            .into_iter()
            .filter_map(|index| held.get(index).copied())
            .collect();
        let wanted: Vec<Url> = shown
            .iter()
            .filter_map(|card| card.poster.clone())
            .collect();
        if !wanted.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(wanted, cx));
        }
        let mut grid = div()
            .grid()
            .grid_cols(u16::try_from(columns).unwrap_or(8))
            .gap_x_4()
            .gap_y_7();
        for (index, card) in shown.into_iter().enumerate() {
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let media = card.media.clone();
            grid = grid.child(
                poster::card(("library-saved", index), &card.title, None, image).on_click(
                    cx.listener(move |_this, _event, _window, cx| {
                        cx.emit(Action::Navigate(Route::Detail(media.clone())))
                    }),
                ),
            );
        }
        grid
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
        let mut grid = div().grid().grid_cols(COLUMNS).gap_x_4().gap_y_7();
        let titles: Vec<&str> = self.cards.iter().map(|card| card.title.as_str()).collect();
        let shown = self
            .sort
            .order(&titles)
            .into_iter()
            .filter_map(|index| self.cards.get(index));
        for (index, card) in shown.enumerate() {
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let media = card.media.clone();
            let video = card.video.clone();
            // The check shows when the frame is hovered: "Mark as watched".
            let group = SharedString::from(format!("library-continue-{index}"));
            let done = div()
                .absolute()
                .top(px(10.))
                .right(px(10.))
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
                .child(
                    poster::done_button(("library-continue-done", index)).on_click(cx.listener(
                        move |_this, _event, _window, cx| {
                            cx.stop_propagation();
                            cx.emit(Action::Dispatch(Command::MarkWatched {
                                video: video.clone(),
                                watched: true,
                            }));
                        },
                    )),
                );
            grid = grid.child(
                div()
                    .relative()
                    .group(group)
                    .child(
                        poster::frame(
                            ("library-continue", index),
                            &card.title,
                            card.episode.as_deref(),
                            card.left.as_deref(),
                            image,
                            card.fraction(),
                        )
                        .on_click(cx.listener(
                            move |_this, _event, _window, cx| {
                                cx.emit(Action::Navigate(Route::Detail(media.clone())))
                            },
                        )),
                    )
                    .child(done),
            );
        }
        grid
    }

    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let (headline, text) = if self.tab == 0 {
            (
                "Nothing started yet",
                "Titles you start in Duckly or mpv show up here with how far you got, so you \
                 can pick them up again.",
            )
        } else {
            (
                "Nothing saved yet",
                "Use \"+ Add to library\" on a title to keep it here.",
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = div().flex().flex_wrap().gap_1p5();
        for (index, label) in TABS.iter().enumerate() {
            tabs = tabs.child(
                count_pill(
                    ("library-tab", index),
                    *label,
                    self.count(index),
                    index == self.tab,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.tab = index;
                    cx.notify();
                })),
            );
        }
        let watching = Self::shelf(self.tab).is_none();
        let menu = self.sort_menu.is_open().then(|| {
            let options = LibrarySort::ALL
                .iter()
                .enumerate()
                .map(|(index, order)| {
                    let order = *order;
                    sort::option(
                        ("library-sort-option", index),
                        order.label(watching),
                        order == self.sort,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.sort = order;
                        this.sort_menu.close();
                        cx.notify();
                    }))
                })
                .collect();
            sort::menu(
                options,
                cx.listener(|this, _event, _window, cx| {
                    if this.sort_menu.press_outside() {
                        cx.notify();
                    }
                }),
            )
        });
        let sort = div()
            .relative()
            .child(
                sort::control(
                    "library-sort",
                    self.sort.label(watching),
                    self.sort_menu.is_open(),
                )
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.sort_menu.toggle();
                    cx.notify();
                })),
            )
            .children(menu);
        let total = self.cards.len() + self.saved.len();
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
                    .child(heading_count("Library", Some(total)))
                    .child(tabs),
            )
            .child(sort);
        let columns = columns_for(f32::from(window.viewport_size().width));
        let body = match Self::shelf(self.tab) {
            _ if self.count(self.tab) == 0 => self.empty(cx),
            None => self.continue_grid(cx),
            Some(shelf) => self.saved_grid(shelf, columns, cx),
        };
        div()
            .id("library")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_7()
            .px_12()
            .pt_10()
            .pb_12()
            .child(header)
            .child(body)
    }
}
