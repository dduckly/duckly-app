//! Posters, backdrops and logo blocks. Images arrive as bytes from the engine (spec
//! section 6), never from a URL; until one arrives, or when it cannot be loaded, a poster
//! is a quiet placeholder with the title's initials, as in the design.

use std::sync::Arc;

use gpui::{
    Div, ElementId, FontWeight, Image, ObjectFit, Stateful, StyledImage, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, transparent_black,
};

use crate::theme;

/// Width over height of a poster.
pub const POSTER_RATIO: f32 = 2.0 / 3.0;

/// Up to two capital letters: the first letters of the first two words.
pub fn initials(title: &str) -> String {
    title
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// The empty look of an image: a soft diagonal fade between two dark greys.
fn placeholder() -> Div {
    div().bg(linear_gradient(
        135.,
        linear_color_stop(theme::placeholder(), 0.0),
        linear_color_stop(theme::placeholder_low(), 1.0),
    ))
}

/// A poster as wide as its parent (a grid cell), 2:3. With no image, the initials sit in
/// the lower left corner like the design's "poster" label.
pub fn cover(title: &str, image: Option<Arc<Image>>) -> Div {
    let base = placeholder()
        .relative()
        .w_full()
        .aspect_ratio(POSTER_RATIO)
        .rounded(px(8.))
        .border_1()
        .border_color(transparent_black())
        .overflow_hidden();
    match image {
        // Bytes from the engine, never a URL: `img()` gets an `Arc<Image>` only here.
        Some(image) => base.child(
            img(image)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover),
        ),
        None => base.flex().items_end().p(px(10.)).child(
            div()
                .font_family(theme::MONO)
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(initials(title)),
        ),
    }
}

/// A poster with its title and a caption (year, kind) underneath, for a grid cell. The
/// caller adds `.on_click(..)`.
pub fn card(
    id: impl Into<ElementId>,
    title: &str,
    caption: Option<&str>,
    image: Option<Arc<Image>>,
) -> Stateful<Div> {
    div()
        .id(id)
        .group("poster-card")
        .flex()
        .flex_col()
        .gap(px(10.))
        .min_w_0()
        .cursor_pointer()
        .child(
            cover(title, image)
                .group_hover("poster-card", |style| style.border_color(theme::accent())),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                )
                .children(caption.map(|caption| {
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(caption.to_owned())
                })),
        )
}

/// A background image filling its (relative) parent, cropped to cover it.
pub fn backdrop(image: Arc<Image>) -> Div {
    div().absolute().top_0().left_0().size_full().child(
        // Bytes from the engine, never a URL.
        img(image).size_full().object_fit(ObjectFit::Cover),
    )
}

/// An addon logo of `size` pixels: the image from the engine when there is one, its
/// initials on a placeholder otherwise.
pub fn logo_block(name: &str, size: f32, image: Option<Arc<Image>>) -> Div {
    let base = placeholder()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size / 4.0))
        .overflow_hidden();
    match image {
        // Bytes from the engine, never a URL.
        Some(image) => base.child(img(image).size_full().object_fit(ObjectFit::Contain)),
        None => base
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(size * 0.36))
            .text_color(theme::secondary())
            .child(initials(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_two_words() {
        assert_eq!(initials("midnight harbor"), "MH");
        assert_eq!(initials("The Glass Orchard"), "TG");
        assert_eq!(initials("Solo"), "S");
        assert_eq!(initials("   "), "");
    }
}
