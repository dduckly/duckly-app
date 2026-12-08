//! An inline message: loading text, an addon error, an empty list.

use gpui::{Div, Rgba, SharedString, div, prelude::*, px};

use crate::theme;

/// A quiet box with one line of text in the given color.
pub fn notice(text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .px_4()
        .py_3()
        .rounded(px(10.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_card())
        .text_size(px(13.))
        .text_color(color)
        .child(text.into())
}
