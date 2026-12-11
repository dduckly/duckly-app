//! GPUI view of the glass panel on the right of a detail (design screen 05).
//!
//! - Streams: "Streams" with its count, Refresh, and a CC chip with the chosen subtitle
//!   that opens the subtitles; quality pills with counts; the streams grouped by addon,
//!   each with a quality badge, title, file facts, size and a round Play button; the
//!   unsupported ones behind a toggle.
//! - Subtitles: a back arrow, "Subtitles" with its count and Done; "Automatic" (the
//!   preferred language), then each language with its count, opened to its files, one
//!   of which can be picked to show when the video starts; the addons that found them.
//!
//! Both keep per-addon status and the engine's "Why?" explanation.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, VideoRef};
use duckly::protocol::{StreamsView, SubtitlesView};
use gpui::{
    AnyElement, ClickEvent, Context, Div, EventEmitter, FontWeight, IntoElement, ListAlignment,
    ListState, Render, SharedString, Stateful, Window, div, list, prelude::*, px,
};

use super::model::{
    Entry, Msg, Phase, Play, StreamRow, StreamSort, StreamsModel, SubMsg, SubtitleRow, Tab, Why,
};
use crate::action::Action;
use crate::splice;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::icon::{Icon, icon, spinner};
use crate::widgets::layout::{on_baseline, title_line};
use crate::widgets::skeleton;
use crate::widgets::sort;
use crate::widgets::status_list::status_list;

/// Width of the panel, as in the design.
pub const PANEL_WIDTH: f32 = 520.0;

/// The streams panel entity for one video.
pub struct StreamsScreen {
    model: StreamsModel,
    /// The lazy list of streams and the lines it was built from.
    list: ListState,
    entries: Vec<Entry>,
    /// The stream clicked once: highlighted; a double click or its Play button plays it.
    chosen: Option<duckly::model::StreamId>,
    /// The sort control's menu.
    sort_menu: sort::MenuState,
}

impl EventEmitter<Action> for StreamsScreen {}

impl StreamsScreen {
    /// A panel for `video`, called `title` under its header; `show_unsupported` comes
    /// from Settings.
    pub fn new(video: VideoRef, title: String, show_unsupported: bool) -> Self {
        Self {
            model: StreamsModel::new(video, title, show_unsupported),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            entries: Vec::new(),
            chosen: None,
            sort_menu: sort::MenuState::default(),
        }
    }

    /// The prepared stream is a web page: ask before opening it (a setting).
    pub fn ask_external(&mut self, url: duckly::model::Url, cx: &mut Context<Self>) {
        self.send(Msg::External(url), cx);
    }

    /// Which addon is called what.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>, cx: &mut Context<Self>) {
        self.model.set_names(names);
        cx.notify();
    }

    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &StreamsView, cx: &mut Context<Self>) {
        if self.model.apply(view) {
            cx.notify();
        }
    }

    /// The engine explained the query.
    pub fn why_arrived(&mut self, text: String, cx: &mut Context<Self>) {
        self.send(Msg::WhyArrived(text), cx);
    }

    /// Shows a new snapshot of the subtitles query.
    pub fn apply_subtitles(&mut self, view: &SubtitlesView, cx: &mut Context<Self>) {
        if self.model.apply_subtitles(view) {
            cx.notify();
        }
    }

    /// The engine explained the subtitles query.
    pub fn subtitles_why_arrived(&mut self, text: String, cx: &mut Context<Self>) {
        self.send(Msg::Subtitles(SubMsg::WhyArrived(text)), cx);
    }

    /// The play request ended: where it went, or why it failed.
    pub fn played(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        self.send(Msg::Played(result), cx);
    }

    /// For the player's autoplay: whether a playable stream was found, and whether
    /// every addon has answered.
    pub fn autoplay_state(&self) -> (bool, bool) {
        (!self.model.items().is_empty(), self.model.complete())
    }

    /// Up and down pick the stream above or below (the list follows), Enter plays the
    /// picked one. False for any other key.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        // The streams in the order they are listed: (line, index into the streams).
        let lines: Vec<(usize, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(line, entry)| match entry {
                Entry::Stream(index) => Some((line, *index)),
                _ => None,
            })
            .collect();
        let items = self.model.items();
        let current = self.chosen.as_ref().and_then(|id| {
            lines
                .iter()
                .position(|(_, index)| items.get(*index).is_some_and(|row| &row.id == id))
        });
        match key {
            "down" | "up" => {
                let last = lines.len().saturating_sub(1);
                let at = match (current, key) {
                    (None, _) => 0,
                    (Some(at), "down") => at.saturating_add(1).min(last),
                    (Some(at), _) => at.saturating_sub(1),
                };
                let Some(&(line, index)) = lines.get(at) else {
                    return false;
                };
                self.chosen = items.get(index).map(|row| row.id.clone());
                self.list.scroll_to_reveal_item(line);
                cx.notify();
                true
            }
            "enter" => {
                let Some(&(_, index)) = lines.get(current.unwrap_or(0)) else {
                    return false;
                };
                self.send(Msg::Play(index), cx);
                true
            }
            _ => false,
        }
    }

    /// Plays the engine's best stream, as a click on it would.
    pub fn play_best(&mut self, cx: &mut Context<Self>) {
        self.send(Msg::Play(0), cx);
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }
}

/// The empty panel, before a video is chosen (a series before its episode).
pub fn placeholder_panel(text: &'static str) -> Div {
    shell().child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p(px(22.))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Streams"),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(theme::muted())
                    .child(text),
            ),
    )
}

/// The glass card of the design: rounded, a little away from the window's edges.
fn shell() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(PANEL_WIDTH))
        .min_h_0()
        .mt_4()
        .mr_4()
        .mb_4()
        .rounded(px(20.))
        .overflow_hidden()
        // See-through over the title's backdrop, as in the design (GPUI has no blur, so
        // a little more opaque than its 58 %).
        .bg(theme::bg_alpha(0.72))
        .border_1()
        .border_color(theme::white(0.09))
        .shadow_lg()
}

/// A 32 px round icon button of the panel header. The caller adds `.on_click(..)`.
fn round_button(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(|style| style.bg(theme::white(0.08)))
}

/// The panel title: 22 px semibold, its count in mono after it.
fn panel_title(title: &'static str, count: Option<usize>) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2p5()
        .child(
            div()
                .text_size(px(22.))
                .line_height(px(title_line(22.)))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .children(count.map(|count| {
            on_baseline(
                div().font_family(theme::MONO).text_color(theme::muted()),
                22.,
                title_line(22.),
                12.,
            )
            .child(count.to_string())
        }))
}

impl Render for StreamsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (header, body) = match self.model.tab() {
            Tab::Streams => (self.streams_header(cx), self.streams_body(cx)),
            Tab::Subtitles => (
                self.subtitles_header(cx),
                self.subtitles_body(cx).into_any_element(),
            ),
        };
        let footer = (self.model.tab() == Tab::Subtitles).then(|| self.subtitles_footer(cx));
        shell().child(header).child(body).children(footer)
    }
}

impl StreamsScreen {
    /// "Streams", the count, Refresh and the CC chip; the video's title; the quality
    /// pills.
    fn streams_header(&self, cx: &mut Context<Self>) -> Div {
        let complete = self.model.complete();
        let count = match self.model.phase() {
            Phase::Found { count, .. } => Some(count),
            _ => None,
        };
        let refresh = if complete {
            round_button("streams-refresh")
                .child(icon(Icon::Refresh, 15., theme::text_soft()))
                .on_click(cx.listener(|this, _event, _window, cx| this.send(Msg::Retry, cx)))
                .into_any_element()
        } else {
            div()
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .child(spinner("streams-spin", 15., theme::accent()))
                .into_any_element()
        };
        let subtitle = self
            .model
            .subtitles()
            .picked_label()
            .unwrap_or_else(|| "Automatic".to_owned());
        let chip = div()
            .id("subtitles-chip")
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(32.))
            .max_w(px(220.))
            .pl_2()
            .pr_3()
            .rounded(px(16.))
            .border_1()
            .border_color(theme::white(0.14))
            .text_size(px(13.))
            .text_color(theme::text_soft())
            .cursor_pointer()
            .hover(|style| style.bg(theme::white(0.08)))
            .child(
                div()
                    .px(px(5.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .bg(theme::white(0.12))
                    .font_family(theme::MONO)
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .child("CC"),
            )
            .child(div().truncate().child(subtitle))
            .on_click(
                cx.listener(|this, _event, _window, cx| this.send(Msg::Tab(Tab::Subtitles), cx)),
            );
        let mut pills = div().flex().flex_wrap().gap_1p5();
        if !self.model.items().is_empty() {
            let selected = self.model.filter();
            pills = pills.child(
                count_pill(
                    "quality-all",
                    "All",
                    self.model.quality_count(None),
                    selected.is_none(),
                )
                .on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::Filter(None), cx)),
                ),
            );
            for (index, quality) in self.model.qualities().into_iter().enumerate() {
                pills = pills.child(
                    count_pill(
                        ("quality", index),
                        quality,
                        self.model.quality_count(Some(quality)),
                        selected == Some(quality),
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::Filter(Some(quality.to_owned())), cx)
                    })),
                );
            }
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(22.))
            .pt(px(22.))
            .pb_3()
            .border_b_1()
            .border_color(theme::white(0.07))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(panel_title("Streams", count))
                    .child(div().flex_1())
                    .child(refresh)
                    .child(chip),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child(div().flex_1().truncate().child(self.streams_line()))
                    .child(small_link("streams-why", "Why?").on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::Why, cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_3()
                    .child(pills.flex_1().min_w_0())
                    .children((!self.model.items().is_empty()).then(|| self.sort_control(cx))),
            )
    }

    /// "Sort  Best match ▾" and its menu: the order inside each addon's group.
    fn sort_control(&self, cx: &mut Context<Self>) -> Div {
        let current = self.model.sort();
        let menu = self.sort_menu.is_open().then(|| {
            let options = StreamSort::ALL
                .iter()
                .enumerate()
                .map(|(index, order)| {
                    let order = *order;
                    sort::option(
                        ("streams-sort-option", index),
                        order.label(),
                        order == current,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.sort_menu.close();
                        this.send(Msg::Sort(order), cx);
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
        div()
            .relative()
            .flex_none()
            .child(
                sort::control("streams-sort", current.label(), self.sort_menu.is_open()).on_click(
                    cx.listener(|this, _event, _window, cx| {
                        this.sort_menu.toggle();
                        cx.notify();
                    }),
                ),
            )
            .children(menu)
    }

    /// The video's title and where the streams come from.
    fn streams_line(&self) -> String {
        let title = self.model.title();
        match self.model.phase() {
            Phase::Looking => format!("{title} · asking your addons…"),
            Phase::NoneFound => format!("{title} · none playable"),
            Phase::Found { .. } => {
                let addons = self.model.addon_count();
                format!(
                    "{title} · from {addons} {}",
                    if addons == 1 { "addon" } else { "addons" }
                )
            }
        }
    }

    /// The back arrow, "Subtitles" with its count, and Done.
    fn subtitles_header(&self, cx: &mut Context<Self>) -> Div {
        let subtitles = self.model.subtitles();
        let count = (!subtitles.rows().is_empty()).then(|| subtitles.rows().len());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(22.))
            .pt(px(22.))
            .pb(px(14.))
            .border_b_1()
            .border_color(theme::white(0.07))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        round_button("subtitles-back")
                            .child(icon(Icon::Back, 16., theme::text_soft()))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.send(Msg::Tab(Tab::Streams), cx)
                            })),
                    )
                    .child(panel_title("Subtitles", count))
                    .children(
                        (!subtitles.complete())
                            .then(|| spinner("subtitles-spin", 14., theme::accent())),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("subtitles-done")
                            .flex()
                            .items_center()
                            .h(px(32.))
                            .px_4()
                            .rounded(px(16.))
                            .bg(theme::accent())
                            .text_color(theme::ink())
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::accent_hi()))
                            .child("Done")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.send(Msg::Tab(Tab::Streams), cx)
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(theme::secondary())
                    .child(
                        "Shown when playback starts in Duckly. You can switch anytime in the \
                         player.",
                    ),
            )
    }

    /// The streams as a lazy list: only the lines in sight are laid out and drawn, so
    /// hundreds of streams scroll smoothly.
    fn streams_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let entries = self.model.entries();
        // Only the lines that changed are measured again, so folding a group or new
        // streams arriving keep the scroll position.
        if let Some((range, count)) = splice::changed(&self.entries, &entries) {
            self.list.splice(range, count);
            self.entries = entries;
        }
        list(
            self.list.clone(),
            cx.processor(|this, index: usize, _window, cx| this.entry(index, cx)),
        )
        .flex_1()
        .min_h_0()
        .into_any_element()
    }

    /// One line of the streams list.
    fn entry(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.entries.get(index).cloned() else {
            return div().into_any_element();
        };
        let line = div().px_3();
        match entry {
            Entry::Top => {
                let mut top = line.flex().flex_col().gap_2p5().pt(px(6.));
                top = top.children(why_panel(
                    self.model.why(),
                    "WHY THESE STREAMS",
                    Msg::CloseWhy,
                    cx,
                ));
                if self.model.items().is_empty() && !self.model.complete() {
                    top = top.child(div().pt_2().child(skeleton::rows("streams-sk", 4, 62.)));
                }
                top.into_any_element()
            }
            Entry::Group {
                addon,
                count,
                collapsed,
            } => {
                let toggled = addon.clone();
                line.pt_2()
                    .child(group_header(addon, count, collapsed).on_click(cx.listener(
                        move |this, _event, _window, cx| {
                            this.send(Msg::ToggleGroup(toggled.clone()), cx)
                        },
                    )))
                    .into_any_element()
            }
            Entry::Stream(index) => {
                let Some(row) = self.model.items().get(index) else {
                    return div().into_any_element();
                };
                let preparing = match self.model.play() {
                    Play::Preparing(id) => Some(id),
                    _ => None,
                };
                line.pb(px(2.))
                    .child(stream_line(index, row, preparing, self.chosen.as_ref(), cx))
                    .into_any_element()
            }
            Entry::UnsupportedToggle(hidden) => {
                let label = if self.model.showing_unsupported() {
                    format!("Hide {hidden} unsupported")
                } else {
                    format!("Show {hidden} unsupported")
                };
                line.pt_3()
                    .pb_2()
                    .child(
                        button("toggle-unsupported", label, Kind::Ghost).on_click(cx.listener(
                            |this, _event, _window, cx| this.send(Msg::ToggleUnsupported, cx),
                        )),
                    )
                    .into_any_element()
            }
            Entry::Unsupported(index) => match self.model.unsupported().get(index) {
                Some(row) => line
                    .pb(px(2.))
                    .opacity(0.75)
                    .child(stream_row(("unsupported", index), row, false))
                    .into_any_element(),
                None => div().into_any_element(),
            },
            Entry::Statuses => line
                .pt_4()
                .pb_4()
                .child(status_list(self.model.statuses()))
                .into_any_element(),
        }
    }

    fn subtitles_body(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let subtitles = self.model.subtitles();
        let mut body = div()
            .id("subtitles")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px_3()
            .py(px(10.))
            .children(why_panel(
                subtitles.why(),
                "WHY THESE SUBTITLES",
                Msg::Subtitles(SubMsg::CloseWhy),
                cx,
            ));
        // "Automatic": no pick, the preferred language is shown.
        let automatic = subtitles.picked().is_none();
        body = body.child(
            div()
                .id("subtitle-auto")
                .flex()
                .items_center()
                .gap_3()
                .px_2p5()
                .py(px(11.))
                .rounded(px(12.))
                .cursor_pointer()
                .when(automatic, |row| row.bg(theme::white(0.06)))
                .hover(|style| style.bg(theme::white(0.06)))
                .child(radio(automatic))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child("Automatic"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::muted())
                                .child("Your preferred language, as set in Settings"),
                        ),
                )
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.send(Msg::Subtitles(SubMsg::Automatic), cx)
                })),
        );
        if !subtitles.loaded() || (subtitles.rows().is_empty() && !subtitles.complete()) {
            body = body.child(div().pt_2().child(skeleton::rows("subtitles-sk", 4, 44.)));
        } else if subtitles.rows().is_empty() {
            body = body.child(
                div()
                    .px_2p5()
                    .pt_3()
                    .text_size(px(14.))
                    .text_color(theme::secondary())
                    .child(
                        "No subtitles found for this video. Install a subtitles addon on the \
                         Addons screen, or try Refresh.",
                    ),
            );
        }
        for (number, (language, count)) in subtitles.languages().into_iter().enumerate() {
            let open = subtitles.is_open(&language);
            let code = subtitles
                .in_language(&language)
                .first()
                .map(|(_, row)| short_code(&row.lang))
                .unwrap_or_default();
            let toggle = language.clone();
            body = body.child(
                div()
                    .id(("subtitle-language", number))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2p5()
                    .py(px(11.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::white(0.06)))
                    .child(
                        div()
                            .w(px(28.))
                            .flex_none()
                            .font_family(theme::MONO)
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::secondary())
                            .child(code),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(language.clone()),
                    )
                    .children(
                        subtitles
                            .has_pick(&language)
                            .then(|| div().size(px(6.)).rounded_full().bg(theme::accent())),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(count.to_string()),
                    )
                    .child(
                        div()
                            .w(px(12.))
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(if open { "▾" } else { "▸" }),
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        let msg = SubMsg::ToggleLanguage(toggle.clone());
                        this.send(Msg::Subtitles(msg), cx)
                    })),
            );
            if open {
                let mut files = div().flex().flex_col().gap(px(2.)).ml(px(40.)).mb(px(6.));
                for (index, row) in subtitles.in_language(&language) {
                    let picked = subtitles.is_picked(row);
                    files = files.child(subtitle_row(index, row, picked).on_click(cx.listener(
                        move |this, _event, _window, cx| {
                            this.send(Msg::Subtitles(SubMsg::Pick(index)), cx)
                        },
                    )));
                }
                body = body.child(files);
            }
        }
        body.child(
            div()
                .pt_4()
                .px_2p5()
                .child(status_list(subtitles.statuses())),
        )
    }

    /// Which addons found the files; Why? and Refresh.
    fn subtitles_footer(&self, cx: &mut Context<Self>) -> Div {
        let subtitles = self.model.subtitles();
        let sources = subtitles.sources();
        let from = if sources.is_empty() {
            "From your subtitle addons".to_owned()
        } else {
            format!("From {}", sources.join(" · "))
        };
        let refresh =
            subtitles.complete().then(|| {
                outline_small("subtitles-refresh", "Refresh").on_click(cx.listener(
                    |this, _event, _window, cx| this.send(Msg::Subtitles(SubMsg::Retry), cx),
                ))
            });
        div()
            .flex()
            .items_center()
            .gap_3()
            .px(px(22.))
            .py(px(14.))
            .border_t_1()
            .border_color(theme::white(0.07))
            .bg(theme::black(0.18))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child(from),
            )
            .child(small_link("subtitles-why", "Why?").on_click(
                cx.listener(|this, _event, _window, cx| this.send(Msg::Subtitles(SubMsg::Why), cx)),
            ))
            .children(refresh)
    }
}

/// A 28 px filter pill with a count (the design's quality pills).
fn count_pill(
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    count: usize,
    selected: bool,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(28.))
        .px(px(11.))
        .rounded(px(14.))
        .border_1()
        .text_size(px(12.))
        .cursor_pointer()
        .child(label)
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
        base.border_color(theme::white(0.14))
            .text_color(theme::text_soft())
            .hover(|style| style.bg(theme::white(0.08)))
    }
}

/// A 30 px outlined pill in the footer.
fn outline_small(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(30.))
        .px_3()
        .rounded(px(15.))
        .border_1()
        .border_color(theme::white(0.14))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme::white(0.08)))
        .child(label)
}

/// A radio mark: a ring, with an accent dot when chosen.
fn radio(chosen: bool) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_2()
        .border_color(if chosen {
            theme::accent()
        } else {
            theme::white(0.3)
        })
        .child(
            div()
                .size(px(8.))
                .rounded_full()
                .when(chosen, |dot| dot.bg(theme::accent())),
        )
}

/// The language code as the list shows it: `EN`, `SR`.
fn short_code(lang: &str) -> String {
    lang.chars().take(3).collect::<String>().to_uppercase()
}

/// A quiet text button in the panel header.
fn small_link(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .text_size(px(13.))
        .text_color(theme::muted())
        .cursor_pointer()
        .hover(|style| style.text_color(theme::text()))
        .child(label)
}

/// An addon's name, a rule and its count, above its streams, with an arrow: a click
/// folds the group away (so the next addon is near) or opens it again.
fn group_header(addon: String, count: usize, collapsed: bool) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("group-{addon}")))
        .flex()
        .items_center()
        .gap_2()
        .px_2p5()
        .pt_1()
        .pb_2()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::white(0.04)))
        .child(
            div()
                .w(px(12.))
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(if collapsed { "▸" } else { "▾" }),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(addon),
        )
        .child(div().flex_1().h(px(1.)).bg(theme::white(0.07)))
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(count.to_string()),
        )
}

/// One playable stream with its Play button. The one clicked once is highlighted (the
/// engine's best match, the first, until then), as is the one being prepared. A click
/// on the row picks it; a double click or the Play button plays it, so a stray click
/// never starts a stream.
fn stream_line(
    index: usize,
    row: &StreamRow,
    preparing: Option<&duckly::model::StreamId>,
    chosen: Option<&duckly::model::StreamId>,
    cx: &mut Context<StreamsScreen>,
) -> Stateful<Div> {
    let this_one = preparing == Some(&row.id);
    let picked = chosen.map_or(index == 0, |chosen| chosen == &row.id);
    let selected = this_one || (preparing.is_none() && picked);
    let play = if this_one {
        play_button(("play", index), true).child(spinner(("play-spin", index), 14., theme::ink()))
    } else if preparing.is_some() {
        play_button(("play", index), selected)
            .opacity(0.4)
            .child(icon(Icon::Play, 12., theme::text()))
    } else {
        let ink = if selected {
            theme::ink()
        } else {
            theme::text()
        };
        play_button(("play", index), selected)
            .child(icon(Icon::Play, 12., ink))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                // The row under it must not take this click as well.
                cx.stop_propagation();
                this.send(Msg::Play(index), cx);
            }))
    };
    let line = stream_row(("stream", index), row, selected).child(play);
    if preparing.is_some() {
        return line;
    }
    let id = row.id.clone();
    line.cursor_pointer()
        .on_click(cx.listener(move |this, event: &ClickEvent, _window, cx| {
            if event.click_count() >= 2 {
                this.send(Msg::Play(index), cx);
            } else if this.chosen.as_ref() != Some(&id) {
                this.chosen = Some(id.clone());
                cx.notify();
            }
        }))
}

fn play_button(id: impl Into<gpui::ElementId>, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(if selected {
            theme::accent()
        } else {
            theme::white(0.1)
        })
}

/// One stream line without its button: a quality badge, the name and the file facts,
/// the size on the right. The caller appends Play for playable ones.
fn stream_row(id: impl Into<gpui::ElementId>, row: &StreamRow, selected: bool) -> Stateful<Div> {
    let quality = row.quality.clone().unwrap_or_else(|| "—".to_owned());
    let name = row.detail.clone().unwrap_or_else(|| row.title.clone());
    let mut facts = Vec::new();
    if row.detail.is_some() {
        facts.push(row.title.clone());
    }
    let tags = row.facts();
    if !tags.is_empty() {
        facts.push(tags);
    }
    // Other addons offered the same stream: "Name +2".
    let extra = (row.addon != row.source).then(|| row.addon.clone());
    // Why the highlighted stream ranks first, from the engine's scores.
    let reasons = (selected && !row.reasons.is_empty()).then(|| {
        div()
            .text_size(px(11.))
            .text_color(theme::faint())
            .truncate()
            .child(row.reasons.join(" · "))
    });
    let reason = row.unsupported.as_ref().map(|text| {
        div()
            .text_size(px(12.))
            .text_color(theme::warn())
            .child(text.clone())
    });
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .p_2p5()
        .rounded(px(12.))
        .border_1()
        .when(selected, |row| {
            row.bg(theme::accent_soft())
                .border_color(theme::accent_line())
        })
        .when(!selected, |row| {
            row.border_color(theme::white(0.0))
                .hover(|style| style.bg(theme::white(0.06)))
        })
        .child(
            div().w(px(52.)).flex_none().flex().child(
                div()
                    .px(px(7.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if selected {
                        theme::accent_line()
                    } else {
                        theme::white(0.16)
                    })
                    .font_family(theme::MONO)
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if selected {
                        theme::accent()
                    } else {
                        theme::text_soft()
                    })
                    .child(quality),
            ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(name),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(facts.join(" · ")),
                )
                .children(reasons)
                .children(reason),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_end()
                .gap(px(3.))
                .children(row.size.clone().map(|size| {
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::text_soft())
                        .child(size)
                }))
                .children(extra.map(|extra| {
                    div()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(extra)
                })),
        )
}

/// One subtitle file under its language: a radio, the addon and where it came from.
fn subtitle_row(index: usize, row: &SubtitleRow, picked: bool) -> Stateful<Div> {
    let source = row.origin.map_or_else(
        || row.lang.clone(),
        |origin| format!("{} · {origin}", row.lang),
    );
    div()
        .id(("subtitle", index))
        .flex()
        .items_center()
        .gap_3()
        .px_2p5()
        .py(px(9.))
        .rounded(px(10.))
        .cursor_pointer()
        .when(picked, |row| row.bg(theme::white(0.06)))
        .hover(|style| style.bg(theme::white(0.06)))
        .child(radio(picked))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(div().text_size(px(13.)).truncate().child(row.addon.clone()))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(source),
                ),
        )
        .children(picked.then(|| {
            div()
                .flex_none()
                .px(px(7.))
                .py(px(2.))
                .rounded(px(8.))
                .bg(theme::accent_soft())
                .text_color(theme::accent())
                .text_size(px(11.))
                .child("Shows first")
        }))
}

fn why_panel(
    why: &Why,
    heading: &'static str,
    close: Msg,
    cx: &mut Context<StreamsScreen>,
) -> Option<Div> {
    let text = match why {
        Why::Closed => return None,
        Why::Loading => "Asking the engine…".to_owned(),
        Why::Open(text) => text.clone(),
    };
    Some(
        div()
            .mt_3p5()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(px(10.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border_card())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(heading),
                    )
                    .child(small_link("close-why", "Close").on_click(
                        cx.listener(move |this, _event, _window, cx| this.send(close.clone(), cx)),
                    )),
            )
            .child(div().text_size(px(13.)).child(text)),
    )
}
