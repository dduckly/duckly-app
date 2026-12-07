//! GPUI view of the detail screen: a hero, then seasons and episodes or the credits.

use std::collections::BTreeMap;

use duckly::model::ProviderId;
use duckly::protocol::MetaView;
use gpui::{
    Context, Div, EventEmitter, FontWeight, IntoElement, Render, Stateful, Window, div, hsla,
    linear_color_stop, linear_gradient, prelude::*, px,
};

use super::model::{DetailModel, Details, Episode, Msg, State};
use crate::action::Action;
use crate::outcomes::Tone;
use crate::theme;
use crate::widgets::button::{Kind, button, chip, icon_button};
use crate::widgets::icon::Icon;
use crate::widgets::notice::notice;
use crate::widgets::poster;

/// The detail screen entity for one title.
#[derive(Default)]
pub struct DetailScreen {
    model: DetailModel,
}

impl DetailScreen {
    /// Which addon is called what, for status lines.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>, cx: &mut Context<Self>) {
        self.model.set_names(names);
        cx.notify();
    }

    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &MetaView, cx: &mut Context<Self>) {
        self.model.apply(view);
        cx.notify();
    }
}

impl EventEmitter<Action> for DetailScreen {}

impl Render for DetailScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .id("detail")
            .flex_1()
            .overflow_y_scroll()
            // One axis per trackpad gesture: a sideways swipe over a row never moves the page.
            .restrict_scroll_to_axis()
            .flex()
            .flex_col();
        match self.model.state() {
            State::Loading => page
                .child(padded(notice("Loading…", theme::muted())))
                .child(padded(status_list(&self.model))),
            State::Failed(text) => page
                .child(padded(notice(
                    format!("Could not load the details: {text}"),
                    theme::danger(),
                )))
                .children(
                    self.model
                        .hint()
                        .map(|hint| padded(notice(hint, theme::text()))),
                )
                .child(padded(status_list(&self.model))),
            State::Ready(details) => {
                page.child(hero(details))
                    .child(body(&self.model, details, cx))
            }
        }
    }
}

fn padded(inner: Div) -> Div {
    div().px_8().pt_4().child(inner)
}

/// One line per addon: what it did with this request (spec 3.4).
fn status_list(model: &DetailModel) -> Div {
    let mut list = div().flex().flex_col().gap_2().max_w(px(760.)).child(
        div()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::muted())
            .child("ADDONS"),
    );
    if model.statuses().is_empty() {
        return list.child(
            div()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child("No addon is installed."),
        );
    }
    for status in model.statuses() {
        let color = match status.tone {
            Tone::Good => theme::ok(),
            Tone::Neutral => theme::muted(),
            Tone::Bad => theme::danger(),
        };
        list = list.child(
            div()
                .flex()
                .gap_4()
                .text_size(px(13.))
                .child(
                    div()
                        .w(px(220.))
                        .flex_none()
                        .truncate()
                        .child(status.addon.clone()),
                )
                .child(div().text_color(color).child(status.text.clone())),
        );
    }
    list
}

fn hero(details: &Details) -> impl IntoElement {
    let hue = poster::hue_for(&details.title);
    let backdrop = linear_gradient(
        180.,
        linear_color_stop(hsla(hue, 0.5, 0.2, 1.0), 0.0),
        linear_color_stop(theme::bg(), 1.0),
    );
    let facts = div().text_color(theme::muted()).child(
        details
            .facts
            .iter()
            .cloned()
            .chain(std::iter::once(format!("from {}", details.source)))
            .collect::<Vec<_>>()
            .join(" · "),
    );
    let description = details.description.as_ref().map(|text| {
        div()
            .max_w(px(680.))
            .text_color(theme::text())
            .child(text.clone())
    });
    let info = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .justify_end()
        .gap_4()
        .child(
            div()
                .text_size(px(38.))
                .font_weight(FontWeight::BOLD)
                .child(details.title.clone()),
        )
        .child(facts)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(details.genres.iter().map(|genre| chip(genre.clone()))),
        )
        .children(description)
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(icon_button(
                    "streams",
                    Icon::Play,
                    "Streams",
                    Kind::Disabled,
                ))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child("The stream list arrives in step A5.1."),
                ),
        );
    div()
        .flex()
        .gap_8()
        .px_8()
        .pt_8()
        .pb_10()
        .bg(backdrop)
        .child(poster::tile(&details.title, 200.0, 300.0))
        .child(info)
}

fn body(
    model: &DetailModel,
    details: &Details,
    cx: &mut Context<DetailScreen>,
) -> impl IntoElement {
    let mut body = div().flex().flex_col().gap_6().px_8().pb_10();
    let seasons = model.seasons();
    if !seasons.is_empty() {
        let selected = model.selected_season();
        let mut chips = div().flex().flex_wrap().gap_2();
        for (index, season) in seasons.iter().copied().enumerate() {
            let kind = if Some(season) == selected {
                Kind::Primary
            } else {
                Kind::Ghost
            };
            chips = chips.child(
                button(("season", index), season_label(season), kind).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        let action = this.model.update(Msg::SelectSeason(season));
                        cx.emit(action);
                        cx.notify();
                    },
                )),
            );
        }
        let mut list = div().flex().flex_col().gap_2();
        for (index, episode) in model.visible_episodes().into_iter().enumerate() {
            list = list.child(episode_row(index, episode));
        }
        body = body.child(chips).child(list);
    }
    body.children(credit("Cast", &details.cast))
        .children(credit("Directors", &details.directors))
}

fn season_label(season: u32) -> String {
    if season == 0 {
        "Specials".to_owned()
    } else {
        format!("Season {season}")
    }
}

fn episode_row(index: usize, episode: &Episode) -> Stateful<Div> {
    let number = episode
        .episode
        .map_or_else(|| "–".to_owned(), |number| number.to_string());
    div()
        .id(("episode", index))
        .flex()
        .items_center()
        .gap_4()
        .p_3()
        .rounded(px(12.))
        .bg(theme::surface())
        .hover(|style| style.bg(theme::surface_hi()))
        .child(
            div()
                .w(px(44.))
                .flex_none()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::muted())
                .child(number),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(episode.title.clone()),
                )
                .children(episode.overview.as_ref().map(|text| {
                    div()
                        .text_size(px(13.))
                        .text_color(theme::muted())
                        .child(text.clone())
                })),
        )
}

fn credit(label: &str, names: &[String]) -> Option<Div> {
    if names.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .gap_3()
            .text_size(px(13.))
            .child(
                div()
                    .w(px(84.))
                    .flex_none()
                    .text_color(theme::muted())
                    .child(label.to_owned()),
            )
            .child(div().child(names.join(", "))),
    )
}
