//! GPUI view of the addons screen. On the first run it explains what addons are and
//! suggests none (spec section 5.1).

use duckly::protocol::{AddonsView, HealthState};
use gpui::{Context, Div, FontWeight, IntoElement, Render, Window, div, prelude::*, px};

use super::model::{AddonRow, AddonsModel};
use crate::theme;
use crate::widgets::button::chip;

/// The addons screen entity.
#[derive(Default)]
pub struct AddonsScreen {
    model: AddonsModel,
}

impl AddonsScreen {
    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &AddonsView, cx: &mut Context<Self>) {
        self.model.apply(view);
        cx.notify();
    }
}

impl Render for AddonsScreen {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .id("addons")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_6()
            .px_8()
            .pt_2()
            .pb_10()
            .child(
                div()
                    .text_color(theme::muted())
                    .max_w(px(640.))
                    .child("Addons are the sources Duckly pulls catalogs, details and streams from."),
            );
        if self.model.is_empty() {
            return page.child(first_run());
        }
        for row in self.model.rows() {
            page = page.child(addon_row(row));
        }
        page
    }
}

fn first_run() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .max_w(px(640.))
        .p_6()
        .rounded(px(16.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("No addons installed"),
        )
        .child(
            div()
                .text_color(theme::muted())
                .child("Duckly ships with none and suggests none. You choose what to add."),
        )
        .child(
            div()
                .text_color(theme::muted())
                .child("Installing will take the address of an addon's manifest, show you what it offers, and only then ask you to confirm."),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child("The install form arrives in step A2.3."),
        )
}

fn addon_row(row: &AddonRow) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_4()
        .p_4()
        .rounded(px(14.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .child(health_dot(row.health))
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
                        .items_baseline()
                        .gap_2()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(row.name.clone()))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .child(row.version.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(format!("{}% ok · {} ms", row.success_percent, row.latency_ms)),
                ),
        )
        .children(row.local.then(|| chip("local")))
        .child(chip(if row.enabled { "On" } else { "Off" }))
}

fn health_dot(state: HealthState) -> Div {
    let color = match state {
        HealthState::Healthy => theme::ok(),
        HealthState::Degraded => theme::warn(),
        HealthState::Down => theme::danger(),
    };
    div().w(px(10.)).h(px(10.)).flex_none().rounded_full().bg(color)
}
