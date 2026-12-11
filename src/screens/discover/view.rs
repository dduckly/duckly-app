//! GPUI view of the Discover screen: kind, catalog and genre pickers over one long poster
//! grid, a lazy list that asks for the next page as its end comes into sight.

use duckly::model::Url;
use duckly::protocol::{AddonsView, ShelfView};
use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, IntoElement, ListAlignment, ListState, Render,
    Subscription, Window, div, list, prelude::*, px,
};

use super::model::{DiscoverModel, Line, Msg, Titles};
use crate::action::Action;
use crate::posters::Posters;
use crate::screens::home::{columns_for, type_label};
use crate::splice;
use crate::theme;
use crate::widgets::button::{Kind, button, pill};
use crate::widgets::icon::spinner;
use crate::widgets::layout::heading;
use crate::widgets::notice::notice;
use crate::widgets::poster;
use crate::widgets::skeleton;
use crate::widgets::sort;

/// The Discover screen entity.
pub struct DiscoverScreen {
    model: DiscoverModel,
    /// The page as a lazy list, and the lines it was last told about.
    list: ListState,
    lines: Vec<Line>,
    columns: usize,
    /// Poster images, shared by the screens.
    posters: Entity<Posters>,
    /// The genre picker's menu.
    genre_menu: sort::MenuState,
    _posters_changed: Subscription,
}

impl EventEmitter<Action> for DiscoverScreen {}

impl DiscoverScreen {
    /// An empty Discover drawing its posters from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        Self {
            model: DiscoverModel::default(),
            list: ListState::new(0, ListAlignment::Top, px(800.)),
            lines: Vec::new(),
            columns: 8,
            posters,
            genre_menu: sort::MenuState::default(),
            _posters_changed: posters_changed,
        }
    }

    /// The addons changed: their catalogs are what can be picked.
    pub fn set_addons(&mut self, view: &AddonsView, cx: &mut Context<Self>) {
        let action = self.model.set_addons(view);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }

    /// A new snapshot of the picked catalog.
    pub fn apply(&mut self, view: &ShelfView, cx: &mut Context<Self>) {
        if self.model.apply(view) {
            cx.notify();
        }
    }

    /// Asks for the picked catalog again ("Try again", ⌘R).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let action = self.model.requery();
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }

    /// Tells the list which lines changed, and only those, so it keeps its place.
    fn sync_lines(&mut self) {
        let lines = self.model.lines(self.columns);
        if let Some((range, count)) = splice::changed(&self.lines, &lines) {
            self.list.splice(range, count);
            self.lines = lines;
        }
    }

    /// One line of the list, with the page's padding.
    fn line(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(line) = self.lines.get(index).copied() else {
            return div().into_any_element();
        };
        let last = index.saturating_add(1) == self.lines.len();
        let (body, above, below): (AnyElement, f32, f32) = match line {
            Line::Header => (self.header(cx).into_any_element(), 40., 28.),
            Line::Cards(start) => {
                // The last line of the grid in sight: time for the next page.
                let next = self.lines.get(index.saturating_add(1)) == Some(&Line::Footer);
                if next && self.model.has_more() && !self.model.loading_more() {
                    cx.spawn(async move |this, cx| {
                        let _ = this.update(cx, |screen, cx| screen.send(Msg::More, cx));
                    })
                    .detach();
                }
                (self.cards(start, cx).into_any_element(), 0., 28.)
            }
            Line::Footer => (self.footer(cx).into_any_element(), 0., 0.),
        };
        div()
            .px_12()
            .pt(px(above))
            .pb(px(if last { below + 48. } else { below }))
            .child(body)
            .into_any_element()
    }

    /// The title, then the kinds, the kind's catalogs and the genre.
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let mut kinds = div().flex().flex_wrap().gap_2();
        for (index, kind) in self.model.kinds().into_iter().enumerate() {
            let chosen = self.model.kind() == Some(kind);
            let kind = kind.clone();
            kinds = kinds.child(
                pill(
                    ("discover-kind", index),
                    type_label(kind.as_str()),
                    chosen,
                    false,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.send(Msg::Kind(kind.clone()), cx)
                })),
            );
        }
        let mut catalogs = div().flex().flex_wrap().gap_1p5();
        let picked = self.model.selected_index();
        for (at, catalog) in self.model.kind_catalogs() {
            catalogs = catalogs.child(
                pill(
                    ("discover-catalog", at),
                    format!("{} · {}", catalog.name, catalog.addon),
                    picked == Some(at),
                    true,
                )
                .on_click(
                    cx.listener(move |this, _event, _window, cx| this.send(Msg::Catalog(at), cx)),
                ),
            );
        }
        let genre = self.genre_picker(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap_6()
                    .child(heading("Discover"))
                    .children(genre),
            )
            .child(kinds)
            .child(catalogs)
    }

    /// "Genre  All ▾" and its menu, when the catalog has genres.
    fn genre_picker(&self, cx: &mut Context<Self>) -> Option<Div> {
        let catalog = self.model.selected()?;
        if catalog.genres.is_empty() {
            return None;
        }
        let current = self.model.genre();
        let menu = self.genre_menu.is_open().then(|| {
            let mut options = Vec::new();
            if !catalog.genre_required {
                options.push(
                    sort::option(("discover-genre", 0_usize), "All", current.is_none()).on_click(
                        cx.listener(|this, _event, _window, cx| {
                            this.genre_menu.close();
                            this.send(Msg::Genre(None), cx);
                        }),
                    ),
                );
            }
            for (index, genre) in catalog.genres.iter().enumerate() {
                let picked = genre.clone();
                options.push(
                    sort::option(
                        ("discover-genre", index.saturating_add(1)),
                        genre.clone(),
                        current == Some(genre.as_str()),
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.genre_menu.close();
                        this.send(Msg::Genre(Some(picked.clone())), cx);
                    })),
                );
            }
            sort::menu(
                options,
                cx.listener(|this, _event, _window, cx| {
                    if this.genre_menu.press_outside() {
                        cx.notify();
                    }
                }),
            )
        });
        Some(
            div()
                .relative()
                .flex_none()
                .child(
                    sort::labeled(
                        "discover-genre",
                        "Genre",
                        current.unwrap_or("All").to_owned(),
                        self.genre_menu.is_open(),
                    )
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.genre_menu.toggle();
                        cx.notify();
                    })),
                )
                .children(menu),
        )
    }

    /// One line of the grid; its posters are asked for as it comes into sight.
    fn cards(&mut self, start: usize, cx: &mut Context<Self>) -> Div {
        let columns = self.columns.max(1);
        let cards = self.model.cards(start, columns).to_vec();
        let wanted: Vec<Url> = cards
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
            .gap_x_4();
        for (offset, card) in cards.iter().enumerate() {
            let index = start.saturating_add(offset);
            let image = card
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            grid = grid.child(
                poster::card(
                    ("discover-card", index),
                    &card.title,
                    card.year.as_deref(),
                    image,
                )
                .on_click(
                    cx.listener(move |this, _event, _window, cx| this.send(Msg::Open(index), cx)),
                ),
            );
        }
        grid
    }

    /// Under the grid: the next page loading, the end, a failure, or why there is nothing.
    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let columns = self.columns;
        match self.model.titles() {
            Titles::Idle => div().child(notice(
                "No addon offers a catalog to browse. Add one with catalogs in Addons.",
                theme::muted(),
            )),
            Titles::Loading => {
                div().child(skeleton::poster_grid("discover-sk", columns * 2, columns))
            }
            Titles::Failed(reason) => div()
                .flex()
                .items_center()
                .gap_3()
                .child(notice(
                    format!("The addon could not list this catalog: {reason}"),
                    theme::danger(),
                ))
                .child(
                    button("discover-retry", "Try again", Kind::Ghost)
                        .on_click(cx.listener(|this, _event, _window, cx| this.reload(cx))),
                ),
            Titles::Ready(cards) if cards.is_empty() => {
                div().child(notice("This catalog is empty.", theme::muted()))
            }
            Titles::Ready(_) if self.model.has_more() || self.model.loading_more() => div()
                .flex()
                .justify_center()
                .py_6()
                .child(spinner("discover-more", 18., theme::muted())),
            Titles::Ready(_) => div()
                .flex()
                .justify_center()
                .py_6()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child("That's all of this catalog."),
        }
    }
}

impl Render for DiscoverScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.columns = columns_for(f32::from(window.viewport_size().width));
        self.sync_lines();
        list(
            self.list.clone(),
            cx.processor(|this, index: usize, _window, cx| this.line(index, cx)),
        )
        .flex_1()
        .min_h_0()
    }
}
