//! One line per addon: what it did with a request (spec 3.4).

use gpui::{Div, FontWeight, div, prelude::*, px};

use crate::outcomes::{Status, Tone};
use crate::theme;

/// The "ADDONS" list under a search or a detail.
pub fn status_list(statuses: &[Status]) -> Div {
    let mut list = div().flex().flex_col().gap_2().max_w(px(760.)).child(
        div()
            .font_family(theme::MONO)
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::muted())
            .child("ADDONS"),
    );
    if statuses.is_empty() {
        return list.child(
            div()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child("No addon is installed."),
        );
    }
    for status in statuses {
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
