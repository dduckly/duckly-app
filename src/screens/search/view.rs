//! GPUI view of the search screen: the field, a summary line, a status line per addon
//! and a grid of results that grows as addons answer.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, Url};
use duckly::protocol::SearchView;
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, Render, ScrollHandle,
    Subscription, Task, Window, div, prelude::*, px,
};

use super::model::{DEBOUNCE, Msg, Phase, SearchModel};
use crate::action::Action;
use crate::posters::Posters;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::icon::{Icon, icon, spinner};
use crate::widgets::poster;
use crate::widgets::skeleton;
use crate::widgets::status_list::status_list;
use crate::widgets::text_input::{InputEvent, TextInput};

/// How close to the bottom (in pixels) scrolling must come before the next page is drawn.
const LOOKAHEAD: f32 = 600.0;

/// The search screen entity.
pub struct SearchScreen {
    model: SearchModel,
    input: Entity<TextInput>,
    /// The running debounce timer. Replacing it drops (cancels) the previous one.
    debounce: Option<Task<()>>,
    /// Scroll position of the results, to draw the next page near the bottom.
    page_scroll: ScrollHandle,
    /// Poster images, shared by the screens.
    posters: Entity<Posters>,
    _input_events: Subscription,
    _posters_changed: Subscription,
}

impl EventEmitter<Action> for SearchScreen {}

impl SearchScreen {
    /// An empty search that draws its posters from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        let input = cx.new(|cx| TextInput::new("Search movies and series", cx));
        let input_events = cx.subscribe(&input, |this: &mut Self, _input, event, cx| {
            let msg = match event {
                InputEvent::Changed(text) => Msg::TextChanged(text.clone()),
                InputEvent::Submit => Msg::Submit,
            };
            this.send(msg, cx);
        });
        Self {
            model: SearchModel::default(),
            input,
            debounce: None,
            page_scroll: ScrollHandle::new(),
            posters,
            _input_events: input_events,
            _posters_changed: posters_changed,
        }
    }

    /// The field, to focus it when the screen opens.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle()
    }

    /// The query of the current search, for reloading it.
    pub fn searched(&self) -> Option<String> {
        self.model.searched().map(str::to_owned)
    }

    /// Which addon is called what, for status lines.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>) {
        self.model.set_names(names);
    }

    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &SearchView, cx: &mut Context<Self>) {
        if self.model.apply(view) {
            cx.notify();
        }
    }

    /// Results scrolled: near the bottom, draw the next page (the button stays as well).
    fn page_scrolled(&mut self, cx: &mut Context<Self>) {
        if self.model.hidden() == 0 {
            return;
        }
        let offset = self.page_scroll.offset();
        let max = self.page_scroll.max_offset();
        if max.y + offset.y <= px(LOOKAHEAD) {
            self.send(Msg::ShowMore, cx);
        }
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        // A recent search sets the text from the model side.
        let text = self.model.text().to_owned();
        if self.input.read(cx).text() != text {
            self.input.update(cx, |input, cx| input.set_text(&text, cx));
        }
        if let Some(generation) = self.model.take_timer() {
            let timer = cx.background_executor().timer(DEBOUNCE);
            self.debounce = Some(cx.spawn(async move |this, cx| {
                timer.await;
                let _ = this.update(cx, |screen, cx| screen.send(Msg::Debounced(generation), cx));
            }));
        }
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }
}

impl Render for SearchScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = div()
            .flex()
            .items_center()
            .gap_3()
            .max_w(px(760.))
            .child(icon(Icon::Search, 20., theme::muted()))
            .child(self.input.clone());
        let summary = match self.model.phase() {
            Phase::Idle => "Type to search every addon that can search.".to_owned(),
            Phase::Searching => "Searching…".to_owned(),
            Phase::Results { count, complete } => {
                let noun = if count == 1 { "result" } else { "results" };
                if complete {
                    format!("{count} {noun}")
                } else {
                    format!("{count} {noun} · more addons still answering")
                }
            }
            Phase::NothingFound(query) => format!("Nothing found for “{query}”."),
        };
        let busy = self.model.busy();
        let summary_line = div()
            .flex()
            .items_center()
            .gap_2()
            .h(px(20.))
            .text_size(px(13.))
            .text_color(theme::muted())
            .children(busy.then(|| spinner("search-spin", 14., theme::accent())))
            .child(summary);
        let mut page = div()
            .id("search")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .on_scroll(cx.listener(|this, _event, _window, cx| this.page_scrolled(cx)))
            .flex()
            .flex_col()
            .gap_6()
            .px_8()
            .pt_2()
            .pb_10()
            .child(field)
            .child(summary_line);
        let phase = self.model.phase();
        // Before any result the addon list explains the wait; once results are in, it
        // moves below them.
        if phase == Phase::Idle && !self.model.recent().is_empty() {
            let mut chips = div().flex().flex_wrap().gap_2();
            for (index, query) in self.model.recent().iter().enumerate() {
                chips = chips.child(
                    button(("recent", index), query.clone(), Kind::Ghost).on_click(cx.listener(
                        move |this, _event, _window, cx| this.send(Msg::UseRecent(index), cx),
                    )),
                );
            }
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::muted())
                            .child("RECENT"),
                    )
                    .child(chips),
            );
        }
        let statuses_first = matches!(phase, Phase::Searching | Phase::NothingFound(_));
        if statuses_first {
            page = page.child(status_list(self.model.statuses()));
        }
        if phase == Phase::Searching {
            page = page.child(skeleton::poster_grid("search-sk", 12));
        }
        let wanted: Vec<Url> = self
            .model
            .visible()
            .iter()
            .filter_map(|hit| hit.poster.clone())
            .collect();
        if !wanted.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(wanted, cx));
        }
        let mut grid = div().flex().flex_wrap().gap_4();
        for (index, hit) in self.model.visible().iter().enumerate() {
            let image = hit
                .poster
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let caption = Some(hit.caption.as_str());
            grid = grid.child(
                poster::card(("hit", index), &hit.title, caption, image).on_click(
                    cx.listener(move |this, _event, _window, cx| this.send(Msg::Open(index), cx)),
                ),
            );
        }
        page = page.child(grid);
        let hidden = self.model.hidden();
        if hidden > 0 {
            page = page.child(div().child(
                button("show-more", format!("Show {hidden} more"), Kind::Ghost).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ShowMore, cx)),
                ),
            ));
        }
        if matches!(phase, Phase::Results { .. }) {
            page = page.child(status_list(self.model.statuses()));
        }
        page
    }
}
