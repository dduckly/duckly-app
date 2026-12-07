//! GPUI view of the streams screen: ranked streams with Play, the unsupported ones behind
//! a toggle, per-addon status and the engine's "Why?" explanation.

use std::collections::BTreeMap;

use duckly::model::{ProviderId, VideoRef};
use duckly::protocol::StreamsView;
use gpui::{
    Context, Div, EventEmitter, FontWeight, IntoElement, Render, Window, div, prelude::*, px,
};

use super::model::{Msg, Phase, Play, StreamRow, StreamsModel, Why};
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button, chip, icon_button, loading_button};
use crate::widgets::icon::{Icon, spinner};
use crate::widgets::skeleton;
use crate::widgets::notice::notice;
use crate::widgets::status_list::status_list;

/// The streams screen entity for one video.
pub struct StreamsScreen {
    model: StreamsModel,
}

impl EventEmitter<Action> for StreamsScreen {}

impl StreamsScreen {
    /// A screen for `video`, called `title` in the header.
    pub fn new(video: VideoRef, title: String) -> Self {
        Self {
            model: StreamsModel::new(video, title),
        }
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

impl Render for StreamsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = match self.model.phase() {
            Phase::Looking => "Asking your addons for streams…".to_owned(),
            Phase::NoneFound => "No playable streams.".to_owned(),
            Phase::Found { count, complete } => {
                let noun = if count == 1 { "stream" } else { "streams" };
                if complete {
                    format!("{count} {noun}, best first")
                } else {
                    format!("{count} {noun}, best first · more addons still answering")
                }
            }
        };
        let header = div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .truncate()
                            .child(self.model.title().to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(13.))
                            .text_color(theme::muted())
                            .children(
                                (!self.model.complete())
                                    .then(|| spinner("streams-spin", 14., theme::accent())),
                            )
                            .child(summary),
                    ),
            )
            .children(
                (!self.model.items().is_empty() && !matches!(self.model.play(), Play::Preparing(_)))
                    .then(|| {
                        icon_button("play-best", Icon::Play, "Play best", Kind::Primary).on_click(
                            cx.listener(|this, _event, _window, cx| this.send(Msg::Play(0), cx)),
                        )
                    }),
            )
            .children(self.model.complete().then(|| {
                button("retry", "Refresh", Kind::Ghost)
                    .on_click(cx.listener(|this, _event, _window, cx| this.send(Msg::Retry, cx)))
            }))
            .child(
                button("why", "Why?", Kind::Ghost)
                    .on_click(cx.listener(|this, _event, _window, cx| this.send(Msg::Why, cx))),
            );

        let mut page = div()
            .id("streams")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .flex()
            .flex_col()
            .gap_5()
            .px_8()
            .pt_2()
            .pb_10()
            .child(header);

        page = page.children(play_status(self.model.play()));
        page = page.children(why_panel(self.model.why(), cx));

        let preparing = match self.model.play() {
            Play::Preparing(id) => Some(id.clone()),
            _ => None,
        };
        let mut list = div().flex().flex_col().gap_2().max_w(px(900.));
        for (index, row) in self.model.items().iter().enumerate() {
            let busy = preparing.is_some();
            let this_one = preparing.as_ref() == Some(&row.id);
            let play = if this_one {
                loading_button(("play", index), "Preparing…")
            } else if busy {
                icon_button(("play", index), Icon::Play, "Play", Kind::Disabled)
            } else {
                icon_button(("play", index), Icon::Play, "Play", Kind::Primary).on_click(
                    cx.listener(move |this, _event, _window, cx| this.send(Msg::Play(index), cx)),
                )
            };
            list = list.child(stream_row(row, index == 0).child(play));
        }
        if self.model.phase() == Phase::Looking {
            page = page.child(skeleton::rows("streams-sk", 4, 92.));
        }
        page = page.child(list);

        let hidden = self.model.unsupported().len();
        if hidden > 0 {
            let showing = self.model.showing_unsupported();
            let label = if showing {
                format!("Hide {hidden} unsupported")
            } else {
                format!("Show {hidden} unsupported")
            };
            page = page.child(div().child(
                button("toggle-unsupported", label, Kind::Ghost).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ToggleUnsupported, cx)),
                ),
            ));
            if showing {
                let mut rows = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .max_w(px(900.))
                    .opacity(0.75);
                for row in self.model.unsupported() {
                    rows = rows.child(stream_row(row, false));
                }
                page = page.child(rows);
            }
        }
        page.child(status_list(self.model.statuses()))
    }
}

/// One stream line without its button; the caller appends Play for playable ones.
fn stream_row(row: &StreamRow, best: bool) -> Div {
    let reason = row.unsupported.as_ref().map(|text| {
        div()
            .text_size(px(12.))
            .text_color(theme::warn())
            .child(text.clone())
    });
    let reasons = (!row.reasons.is_empty()).then(|| {
        div()
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(row.reasons.join(" · "))
    });
    div()
        .flex()
        .items_center()
        .gap_4()
        .p_4()
        .rounded(px(14.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .children(best.then(best_badge))
                        .children(row.tags.iter().map(|tag| chip(tag.clone()))),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(row.title.clone()),
                )
                .children(row.detail.as_ref().map(|detail| {
                    div()
                        .text_size(px(13.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(detail.clone())
                }))
                .children(reason)
                .children(reasons),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(row.addon.clone()),
        )
}

/// Marks the stream the engine ranked first.
fn best_badge() -> Div {
    div()
        .flex()
        .items_center()
        .h(px(26.))
        .px_3()
        .rounded_full()
        .bg(theme::accent_soft())
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::accent_hi())
        .child("Best match")
}

fn play_status(play: &Play) -> Option<Div> {
    match play {
        Play::Idle | Play::Preparing(_) => None,
        Play::Started(text) => Some(notice(text.clone(), theme::ok())),
        Play::Failed(text) => Some(notice(format!("Could not play: {text}"), theme::danger())),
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
            .flex()
            .flex_col()
            .gap_3()
            .max_w(px(900.))
            .p_4()
            .rounded(px(14.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::muted())
                            .child("WHY THESE STREAMS"),
                    )
                    .child(button("close-why", "Close", Kind::Ghost).on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::CloseWhy, cx)),
                    )),
            )
            .child(div().text_size(px(13.)).child(text)),
    )
}
