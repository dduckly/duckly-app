//! GPUI view of the panel on the right of a detail, with two tabs.
//!
//! - Streams: quality pills, the streams grouped by addon with a round Play button each,
//!   the unsupported ones behind a toggle.
//! - Subtitles: the files the subtitle addons found, by language; one can be picked to
//!   show when the video starts.
//!
//! Both have per-addon status, Refresh and the engine's "Why?" explanation.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, VideoRef};
use duckly::protocol::{StreamsView, SubtitlesView};
use gpui::{
    Context, Div, EventEmitter, FontWeight, IntoElement, Render, Stateful, Window, div, prelude::*,
    px,
};

use super::model::{
    Msg, Phase, Play, StreamGroup, StreamRow, StreamsModel, SubMsg, SubtitleRow, Tab, Why,
};
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button, pill, tag};
use crate::widgets::icon::{Icon, icon, spinner};
use crate::widgets::notice::notice;
use crate::widgets::skeleton;
use crate::widgets::status_list::status_list;

/// Width of the panel, as in the design.
pub const PANEL_WIDTH: f32 = 540.0;

/// At most this many language pills; "All" shows the rest.
const LANGUAGE_PILLS: usize = 6;

/// The streams panel entity for one video.
pub struct StreamsScreen {
    model: StreamsModel,
}

impl EventEmitter<Action> for StreamsScreen {}

impl StreamsScreen {
    /// A panel for `video`, called `title` under its header; `show_unsupported` comes
    /// from Settings.
    pub fn new(video: VideoRef, title: String, show_unsupported: bool) -> Self {
        Self {
            model: StreamsModel::new(video, title, show_unsupported),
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
    shell()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .px_7()
                .pt_7()
                .pb(px(18.))
                .border_b_1()
                .border_color(theme::border_card())
                .child(title_line(None)),
        )
        .child(
            div()
                .px_7()
                .pt_6()
                .text_size(px(14.))
                .text_color(theme::muted())
                .child(text),
        )
}

fn shell() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(PANEL_WIDTH))
        .h_full()
        .min_h_0()
        .bg(theme::panel())
        .border_l_1()
        .border_color(theme::border_card())
}

/// "Streams" and the count on the right.
fn title_line(summary: Option<String>) -> Div {
    div()
        .flex()
        .items_baseline()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Streams"),
        )
        .children(summary.map(|summary| {
            div()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(summary)
        }))
}

impl Render for StreamsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.model.tab();
        let (summary, complete) = match tab {
            Tab::Streams => (self.streams_summary(), self.model.complete()),
            Tab::Subtitles => (self.subtitles_summary(), self.model.subtitles().complete()),
        };
        let controls = match tab {
            Tab::Streams => self.controls(cx),
            Tab::Subtitles => self.subtitle_controls(cx),
        };
        let header = div()
            .flex()
            .flex_col()
            .gap_3p5()
            .px_7()
            .pt_7()
            .pb(px(18.))
            .border_b_1()
            .border_color(theme::border_card())
            .child(self.tabs(summary, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(theme::secondary())
                    .children((!complete).then(|| spinner("streams-spin", 14., theme::accent())))
                    .child(div().truncate().child(self.model.title().to_owned())),
            )
            .child(controls);
        let body = match tab {
            Tab::Streams => self.streams_body(cx),
            Tab::Subtitles => self.subtitles_body(cx),
        };
        shell().child(header).child(body)
    }
}

impl StreamsScreen {
    /// "Streams" and "Subtitles" as tabs, the open one bright; the count on the right.
    fn tabs(&self, summary: String, cx: &mut Context<Self>) -> Div {
        let open = self.model.tab();
        let tab = |id: &'static str, label: &'static str, selected: bool| {
            div()
                .id(id)
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .text_color(if selected {
                    theme::text()
                } else {
                    theme::muted()
                })
                .hover(|style| style.text_color(theme::text()))
                .child(label)
        };
        div()
            .flex()
            .items_baseline()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_5()
                    .child(
                        tab("tab-streams", "Streams", open == Tab::Streams).on_click(cx.listener(
                            |this, _event, _window, cx| this.send(Msg::Tab(Tab::Streams), cx),
                        )),
                    )
                    .child(
                        tab("tab-subtitles", "Subtitles", open == Tab::Subtitles).on_click(
                            cx.listener(|this, _event, _window, cx| {
                                this.send(Msg::Tab(Tab::Subtitles), cx)
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child(summary),
            )
    }

    fn streams_summary(&self) -> String {
        match self.model.phase() {
            Phase::Looking => "Asking your addons…".to_owned(),
            Phase::NoneFound => "None playable".to_owned(),
            Phase::Found { count, .. } => {
                let addons = self.model.addon_count();
                format!(
                    "{count} from {addons} {}",
                    if addons == 1 { "addon" } else { "addons" }
                )
            }
        }
    }

    fn subtitles_summary(&self) -> String {
        let subtitles = self.model.subtitles();
        let count = subtitles.rows().len();
        let languages = subtitles.languages().len();
        match (count, subtitles.complete()) {
            (0, false) => "Asking your addons…".to_owned(),
            (0, true) => "None found".to_owned(),
            (count, _) => format!(
                "{count} in {languages} {}",
                if languages == 1 {
                    "language"
                } else {
                    "languages"
                }
            ),
        }
    }

    fn streams_body(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut body = div()
            .id("streams")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(22.))
            .px_7()
            .pt_2()
            .pb_7()
            .children(play_status(self.model.play(), cx))
            .children(why_panel(
                self.model.why(),
                "WHY THESE STREAMS",
                Msg::CloseWhy,
                cx,
            ));
        if self.model.items().is_empty() && !self.model.complete() {
            body = body.child(div().pt_3p5().child(skeleton::rows("streams-sk", 4, 62.)));
        }
        let preparing = match self.model.play() {
            Play::Preparing(id) => Some(id.clone()),
            _ => None,
        };
        for (number, group) in self.model.groups().iter().enumerate() {
            body = body.child(render_group(number, group, preparing.as_ref(), cx));
        }

        let hidden = self.model.unsupported().len();
        if hidden > 0 {
            let showing = self.model.showing_unsupported();
            let label = if showing {
                format!("Hide {hidden} unsupported")
            } else {
                format!("Show {hidden} unsupported")
            };
            body = body.child(div().child(
                button("toggle-unsupported", label, Kind::Ghost).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ToggleUnsupported, cx)),
                ),
            ));
            if showing {
                let mut rows = div().flex().flex_col().gap_2().opacity(0.75);
                for (index, row) in self.model.unsupported().iter().enumerate() {
                    rows = rows.child(stream_row(("unsupported", index), row, false));
                }
                body = body.child(rows);
            }
        }
        body.child(status_list(self.model.statuses()))
    }

    /// Language pills on the left; Why? and Refresh on the right.
    fn subtitle_controls(&self, cx: &mut Context<Self>) -> Div {
        let subtitles = self.model.subtitles();
        let selected = subtitles.filter();
        let mut pills = div().flex().flex_wrap().gap_1p5().child(
            pill("language-all", "All", selected.is_none(), true).on_click(cx.listener(
                |this, _event, _window, cx| this.send(Msg::Subtitles(SubMsg::Filter(None)), cx),
            )),
        );
        for (index, (language, count)) in subtitles
            .languages()
            .into_iter()
            .take(LANGUAGE_PILLS)
            .enumerate()
        {
            let label = format!("{language} {count}");
            let chosen = selected == Some(language.as_str());
            pills = pills.child(pill(("language", index), label, chosen, true).on_click(
                cx.listener(move |this, _event, _window, cx| {
                    let msg = SubMsg::Filter(Some(language.clone()));
                    this.send(Msg::Subtitles(msg), cx)
                }),
            ));
        }
        let refresh =
            subtitles.complete().then(|| {
                small_link("subtitles-refresh", "Refresh").on_click(cx.listener(
                    |this, _event, _window, cx| this.send(Msg::Subtitles(SubMsg::Retry), cx),
                ))
            });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(pills)
            .child(div().flex().flex_none().gap_3().children(refresh).child(
                small_link("subtitles-why", "Why?").on_click(cx.listener(
                    |this, _event, _window, cx| this.send(Msg::Subtitles(SubMsg::Why), cx),
                )),
            ))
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
            .gap(px(22.))
            .px_7()
            .pt_2()
            .pb_7()
            .children(why_panel(
                subtitles.why(),
                "WHY THESE SUBTITLES",
                Msg::Subtitles(SubMsg::CloseWhy),
                cx,
            ))
            .child(
                div()
                    .pt_3p5()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child(
                        "Pick one to show it when the video starts in Duckly. Without a pick, \
                         your preferred language is shown. All of them can be chosen in the \
                         player too.",
                    ),
            );
        if !subtitles.loaded() || (subtitles.rows().is_empty() && !subtitles.complete()) {
            body = body.child(skeleton::rows("subtitles-sk", 4, 56.));
        } else if subtitles.rows().is_empty() {
            body = body.child(
                div()
                    .text_size(px(14.))
                    .text_color(theme::secondary())
                    .child(
                        "No subtitles found for this video. Install a subtitles addon on \
                            the Addons screen, or try Refresh.",
                    ),
            );
        }
        let mut list = div().flex().flex_col().gap_2();
        for (index, row) in subtitles.shown() {
            let picked = subtitles.is_picked(row);
            list = list.child(subtitle_row(index, row, picked).on_click(cx.listener(
                move |this, _event, _window, cx| this.send(Msg::Subtitles(SubMsg::Pick(index)), cx),
            )));
        }
        body.child(list).child(status_list(subtitles.statuses()))
    }
}

impl StreamsScreen {
    /// Quality pills on the left; Why? and Refresh on the right.
    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let selected = self.model.filter();
        let mut pills = div().flex().flex_wrap().gap_1p5().child(
            pill("quality-all", "All", selected.is_none(), true).on_click(
                cx.listener(|this, _event, _window, cx| this.send(Msg::Filter(None), cx)),
            ),
        );
        for (index, quality) in self.model.qualities().into_iter().enumerate() {
            pills = pills.child(
                pill(("quality", index), quality, selected == Some(quality), true).on_click(
                    cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::Filter(Some(quality.to_owned())), cx)
                    }),
                ),
            );
        }
        let refresh = self.model.complete().then(|| {
            small_link("streams-refresh", "Refresh")
                .on_click(cx.listener(|this, _event, _window, cx| this.send(Msg::Retry, cx)))
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(pills)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_3()
                    .children(refresh)
                    .child(small_link("streams-why", "Why?").on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::Why, cx)),
                    )),
            )
    }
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

fn render_group(
    number: usize,
    group: &StreamGroup<'_>,
    preparing: Option<&duckly::model::StreamId>,
    cx: &mut Context<StreamsScreen>,
) -> Div {
    let count = group.rows.len();
    let mut list = div().flex().flex_col().gap_2().pt_3p5().child(
        div()
            .flex()
            .items_center()
            .gap_2p5()
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(group.addon.to_owned()),
            )
            .child(
                div()
                    .ml_auto()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(format!(
                        "{count} {}",
                        if count == 1 { "stream" } else { "streams" }
                    )),
            ),
    );
    for (index, row) in &group.rows {
        let index = *index;
        // The engine's best match is highlighted, as is the one being prepared.
        let this_one = preparing == Some(&row.id);
        let selected = this_one || (preparing.is_none() && index == 0);
        let play = if this_one {
            play_button(("play", index), true).child(spinner(
                ("play-spin", index),
                14.,
                theme::ink(),
            ))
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
                .cursor_pointer()
                .hover(|style| style.bg(theme::accent_hi()))
                .child(icon(Icon::Play, 12., ink))
                .on_click(
                    cx.listener(move |this, _event, _window, cx| this.send(Msg::Play(index), cx)),
                )
        };
        list =
            list.child(stream_row(("stream", number * 10_000 + index), row, selected).child(play));
    }
    list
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
            theme::raised()
        })
}

/// One stream line without its button; the caller appends Play for playable ones.
fn stream_row(id: impl Into<gpui::ElementId>, row: &StreamRow, selected: bool) -> Stateful<Div> {
    let quality = row.quality.clone().unwrap_or_else(|| "—".to_owned());
    let name = row.detail.clone().unwrap_or_else(|| row.title.clone());
    let mut facts = vec![row.title.clone()];
    let tags = row.facts();
    if !tags.is_empty() {
        facts.push(tags);
    }
    // Other addons offered the same stream: "Name +2".
    if row.addon != row.source {
        facts.push(row.addon.clone());
    }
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
        .gap_3p5()
        .py_3()
        .px_3p5()
        .rounded(px(10.))
        .bg(if selected {
            theme::accent_soft()
        } else {
            theme::field()
        })
        .border_1()
        .border_color(if selected {
            theme::accent_line()
        } else {
            theme::field()
        })
        .child(
            div()
                .w(px(52.))
                .flex_none()
                .font_family(theme::MONO)
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if selected {
                    theme::accent()
                } else {
                    theme::text()
                })
                .child(quality),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(div().text_size(px(13.)).truncate().child(name))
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
}

fn play_status(play: &Play, cx: &mut Context<StreamsScreen>) -> Option<Div> {
    match play {
        Play::Idle | Play::Preparing(_) => None,
        Play::Ask(_) => Some(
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
                        .text_size(px(13.))
                        .child("This stream is a web page, not a video. Open it in your browser?"),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button("external-open", "Open in browser", Kind::Primary).on_click(
                                cx.listener(|this, _event, _window, cx| {
                                    this.send(Msg::OpenExternal, cx)
                                }),
                            ),
                        )
                        .child(button("external-cancel", "Cancel", Kind::Ghost).on_click(
                            cx.listener(|this, _event, _window, cx| {
                                this.send(Msg::CancelExternal, cx)
                            }),
                        )),
                ),
        ),
        Play::Started(text) => Some(div().pt_3p5().child(notice(text.clone(), theme::ok()))),
        Play::Failed(text) => Some(
            div()
                .pt_3p5()
                .child(notice(format!("Could not play: {text}"), theme::danger())),
        ),
    }
}

/// One subtitle file; the picked one in the accent, with "Shows first".
fn subtitle_row(index: usize, row: &SubtitleRow, picked: bool) -> Stateful<Div> {
    let mut facts = vec![row.addon.clone()];
    facts.extend(row.origin.map(str::to_owned));
    let code: String = row.lang.chars().take(5).collect::<String>().to_uppercase();
    div()
        .id(("subtitle", index))
        .flex()
        .items_center()
        .gap_3p5()
        .py_3()
        .px_3p5()
        .rounded(px(10.))
        .cursor_pointer()
        .bg(if picked {
            theme::accent_soft()
        } else {
            theme::field()
        })
        .border_1()
        .border_color(if picked {
            theme::accent_line()
        } else {
            theme::field()
        })
        .when(!picked, |row| {
            row.hover(|style| style.bg(theme::surface_hi()))
        })
        .child(
            div()
                .w(px(52.))
                .flex_none()
                .font_family(theme::MONO)
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if picked {
                    theme::accent()
                } else {
                    theme::text()
                })
                .child(code),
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
                        .text_size(px(13.))
                        .truncate()
                        .child(row.language.clone()),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(facts.join(" · ")),
                ),
        )
        .children(picked.then(|| tag("SHOWS FIRST")))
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
