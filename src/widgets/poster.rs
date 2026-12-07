//! Posters. Images arrive as bytes from the engine (spec section 6), never from a URL;
//! until one arrives, or when it cannot be loaded, a tile is a gradient derived from the
//! title, with its initials.

use std::sync::Arc;

use gpui::{
    Div, ElementId, FontWeight, Image, ObjectFit, Stateful, StyledImage, div, hsla, img,
    linear_color_stop, linear_gradient, prelude::*, px, transparent_black,
};

use crate::theme;

/// Width of a poster card in a row.
pub const CARD_WIDTH: f32 = 168.0;
/// Height of the poster inside a card (2:3).
pub const CARD_HEIGHT: f32 = 252.0;

/// A stable hue in `0.0..1.0` for a title (FNV-1a), so a title always gets the same color.
pub fn hue_for(title: &str) -> f32 {
    let hash = title.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    f32::from(u16::try_from(hash % 360).unwrap_or(0)) / 360.0
}

/// Up to two capital letters: the first letters of the first two words.
pub fn initials(title: &str) -> String {
    title
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// A gradient tile of the given size.
pub fn tile(title: &str, width: f32, height: f32, image: Option<Arc<Image>>) -> Div {
    let hue = hue_for(title);
    let top = hsla(hue, 0.55, 0.38, 1.0);
    let bottom = hsla((hue + 0.07) % 1.0, 0.5, 0.13, 1.0);
    let base = div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .rounded(px(14.))
        .border_1()
        .border_color(transparent_black())
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .bg(linear_gradient(
            160.,
            linear_color_stop(top, 0.0),
            linear_color_stop(bottom, 1.0),
        ));
    match image {
        // Bytes from the engine, never a URL: `img()` gets an `Arc<Image>` only here.
        Some(image) => base.child(
            img(image)
                .size_full()
                .rounded(px(13.))
                .object_fit(ObjectFit::Cover),
        ),
        None => base
            .text_color(theme::text())
            .text_size(px(width / 4.0))
            .font_weight(FontWeight::BOLD)
            .child(initials(title)),
    }
}

/// A poster with its title and year underneath. The caller adds `.on_click(..)`.
pub fn card(
    id: impl Into<ElementId>,
    title: &str,
    year: Option<&str>,
    image: Option<Arc<Image>>,
) -> Stateful<Div> {
    div()
        .id(id)
        .group("poster-card")
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .w(px(CARD_WIDTH))
        .cursor_pointer()
        .child(
            tile(title, CARD_WIDTH, CARD_HEIGHT, image)
                .group_hover("poster-card", |style| style.border_color(theme::accent())),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                )
                .children(year.map(|year| {
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(year.to_owned())
                })),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_always_gets_the_same_hue() {
        assert_eq!(hue_for("Harbor Lights"), hue_for("Harbor Lights"));
    }

    #[test]
    fn the_hue_is_a_fraction() {
        for title in ["", "A", "Midnight Harbor", "日本語"] {
            let hue = hue_for(title);
            assert!((0.0..1.0).contains(&hue), "{title}: {hue}");
        }
    }

    #[test]
    fn initials_take_two_words() {
        assert_eq!(initials("midnight harbor"), "MH");
        assert_eq!(initials("The Glass Orchard"), "TG");
        assert_eq!(initials("Solo"), "S");
        assert_eq!(initials("   "), "");
    }
}
