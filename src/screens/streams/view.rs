//! GPUI view of the streams panel on the right of a detail: quality pills, the streams
//! grouped by addon with a round Play button each, the unsupported ones behind a toggle,
//! per-addon status and the engine's "Why?" explanation.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, VideoRef};
use duckly::protocol::StreamsView;
use gpui::{
    Context, Div, EventEmitter, FontWeight, IntoElement, Render, Stateful, Window, div, prelude::*,
    px,
};

use super::model::{Msg, Phase, Play, StreamGroup, StreamRow, StreamsModel, Why};
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button, pill};
use crate::widgets::icon::{Icon, icon, spinner};
use crate::widgets::notice::notice;
use crate::widgets::skeleton;
use crate::widgets::status_list::status_list;

/// Width of the panel, as in the design.
pub const PANEL_WIDTH: f32 = 540.0;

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
        let summary = match self.model.phase() {
            Phase::Looking => "Asking your addons…".to_owned(),
            Phase::NoneFound => "None playable".to_owned(),
            Phase::Found { count, .. } => {
                let addons = self.model.addon_count();
                format!(
                    "{count} from {addons} {}",
                    if addons == 1 { "addon" } else { "addons" }
                )
            }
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
            .child(title_line(Some(summary)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(theme::secondary())
                    .children(
                        (!self.model.complete())
                            .then(|| spinner("streams-spin", 14., theme::accent())),
                    )
                    .child(div().truncate().child(self.model.title().to_owned())),
            )
            .child(self.controls(cx));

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
            .children(why_panel(self.model.why(), cx));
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
        body = body.child(status_list(self.model.statuses()));
        shell().child(header).child(body)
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

fn why_panel(why: &Why, cx: &mut Context<StreamsScreen>) -> Option<Div> {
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
                            .child("WHY THESE STREAMS"),
                    )
                    .child(small_link("close-why", "Close").on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::CloseWhy, cx)),
                    )),
            )
            .child(div().text_size(px(13.)).child(text)),
    )
}
