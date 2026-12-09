//! GPUI view of the search screen: "Results for …", kind pills, and the results grouped by
//! addon and kind as poster grids that grow as addons answer. The field itself sits in the
//! top bar (the root draws it); this screen owns it.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, Url};
use duckly::protocol::SearchView;
use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, Render,
    ScrollHandle, Subscription, Task, Window, div, prelude::*, px,
};

use super::model::{DEBOUNCE, Group, Msg, Phase, SearchModel};
use crate::action::Action;
use crate::posters::Posters;
use crate::screens::home::columns_for;
use crate::theme;
use crate::widgets::button::{Kind, button, count_pill, pill};
use crate::widgets::icon::spinner;
use crate::widgets::layout::{heading_count, section_label};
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
        let input = cx.new(|cx| TextInput::new("Search movies, series, anime", cx).bare());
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

    /// The field, for the top bar to draw.
    pub fn input(&self) -> Entity<TextInput> {
        self.input.clone()
    }

    /// The field, to focus it when search opens.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle()
    }

    /// True when something is typed in the field.
    pub fn has_text(&self) -> bool {
        !self.model.text().trim().is_empty()
    }

    /// The query of the current search, for reloading it.
    pub fn searched(&self) -> Option<String> {
        self.model.searched().map(str::to_owned)
    }

    /// Which addon is called what, for group headers and status lines.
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = columns_for(f32::from(window.viewport_size().width));
        let phase = self.model.phase();
        let mut page = div()
            .id("search")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .on_scroll(cx.listener(|this, _event, _window, cx| this.page_scrolled(cx)))
            .flex()
            .flex_col()
            .gap_10()
            .px_12()
            .pt_10()
            .pb_12()
            .child(self.header(&phase, cx));
        if phase == Phase::Idle {
            return page.children(self.recent(cx));
        }
        if matches!(phase, Phase::Searching | Phase::NothingFound(_)) {
            page = page.child(status_list(self.model.statuses()));
        }
        if phase == Phase::Searching {
            return page.child(skeleton::poster_grid("search-sk", columns * 2, columns));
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
        for (number, group) in self.model.groups().into_iter().enumerate() {
            page = page.child(render_group(number, &group, columns, &self.posters, cx));
        }
        let hidden = self.model.hidden();
        if hidden > 0 {
            page = page.child(div().flex().justify_center().child(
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

impl SearchScreen {
    /// The big title, the line under it and the kind pills.
    fn header(&self, phase: &Phase, cx: &mut Context<Self>) -> Div {
        let title = match (phase, self.model.searched()) {
            (Phase::Idle, _) | (_, None) => "Search".to_owned(),
            (_, Some(query)) => format!("Results for “{query}”"),
        };
        let line = match phase {
            Phase::Idle => {
                "Type in the search bar above. Every addon that can search is asked.".to_owned()
            }
            Phase::Searching => "Searching…".to_owned(),
            Phase::Results { complete, .. } => {
                let (titles, groups, addons) = self.model.counts();
                let mut line = format!(
                    "{titles} {} from {groups} {} across {addons} {}",
                    plural(titles, "title", "titles"),
                    plural(groups, "catalog", "catalogs"),
                    plural(addons, "addon", "addons"),
                );
                if !complete {
                    line.push_str(" · more addons still answering");
                }
                line
            }
            Phase::NothingFound(query) => format!("Nothing found for “{query}”."),
        };
        let busy = self.model.busy();
        let count = matches!(phase, Phase::Results { .. }).then(|| self.model.kind_count(None));
        let text = div()
            .flex()
            .flex_col()
            .gap_2()
            .min_w_0()
            .child(heading_count(title, count))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(15.))
                    .text_color(theme::muted())
                    .children(busy.then(|| spinner("search-spin", 14., theme::accent())))
                    .child(line),
            );
        let kinds = self.model.kinds();
        let pills = (matches!(phase, Phase::Results { .. }) && kinds.len() > 1).then(|| {
            let selected = self.model.filter();
            let mut pills = div().flex().flex_wrap().gap_1p5().child(
                count_pill(
                    "kind-all",
                    "All",
                    self.model.kind_count(None),
                    selected.is_none(),
                )
                .on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::Filter(None), cx)),
                ),
            );
            for (index, kind) in kinds.iter().enumerate() {
                let count = self.model.kind_count(Some(*kind));
                let kind = (*kind).to_owned();
                let chosen = selected == Some(kind.as_str());
                pills = pills.child(
                    count_pill(("kind", index), kind.clone(), count, chosen).on_click(cx.listener(
                        move |this, _event, _window, cx| {
                            this.send(Msg::Filter(Some(kind.clone())), cx)
                        },
                    )),
                );
            }
            pills
        });
        // The design puts the pills under the title.
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(text)
            .children(pills)
    }

    /// Recent searches, before anything is searched.
    fn recent(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.model.recent().is_empty() {
            return None;
        }
        let mut chips = div().flex().flex_wrap().gap_2();
        for (index, query) in self.model.recent().iter().enumerate() {
            chips = chips.child(
                pill(("recent", index), query.clone(), false, false).on_click(cx.listener(
                    move |this, _event, _window, cx| this.send(Msg::UseRecent(index), cx),
                )),
            );
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(section_label("RECENT"))
                .child(chips),
        )
    }
}

fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}

fn render_group(
    number: usize,
    group: &Group<'_>,
    columns: usize,
    posters: &Entity<Posters>,
    cx: &mut Context<SearchScreen>,
) -> impl IntoElement {
    let count = group.hits.len();
    // The design: a small logo, the addon, its catalog, a rule, the count.
    let header = div()
        .flex()
        .items_center()
        .gap_2p5()
        .child(poster::logo_block(group.addon, 24., None))
        .child(
            div()
                .flex_none()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(group.addon.to_owned()),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(14.))
                .text_color(theme::muted())
                .child(format!("{} · {}", group.catalog, group.kind)),
        )
        .child(div().flex_1().h(px(1.)).bg(theme::white(0.07)))
        .child(
            div()
                .flex_none()
                .font_family(theme::MONO)
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(format!("{count} {}", plural(count, "result", "results"))),
        );
    let mut grid = div()
        .grid()
        .grid_cols(u16::try_from(columns).unwrap_or(8))
        .gap_x_4()
        .gap_y_7();
    for (index, hit) in &group.hits {
        let index = *index;
        let image = hit
            .poster
            .as_ref()
            .and_then(|url| posters.read(cx).get(url));
        grid = grid.child(
            poster::card(("hit", index), &hit.title, hit.year.as_deref(), image).on_click(
                cx.listener(move |this, _event, _window, cx| this.send(Msg::Open(index), cx)),
            ),
        );
    }
    div()
        .id(("group", number))
        .flex()
        .flex_col()
        .gap_4()
        .child(header)
        .child(grid)
}
