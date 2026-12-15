//! Posters, backdrops and logo blocks. Images arrive as bytes from the engine (spec
//! section 6), never from a URL; until one arrives, or when it cannot be loaded, a poster
//! is a quiet placeholder with the title's initials, as in the design.

use std::sync::Arc;

use gpui::{
    Div, ElementId, FontWeight, ObjectFit, RenderImage, Stateful, StyledImage, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};

use crate::theme;
use crate::widgets::icon::{Icon, icon};
use crate::widgets::motion;

/// Width over height of a poster.
pub const POSTER_RATIO: f32 = 2.0 / 3.0;

/// Corner radius of a poster (design: 12 px).
const POSTER_RADIUS: f32 = 12.0;

/// Corner radius of a poster image: the poster's radius minus its 1 px border.
const INNER_RADIUS: f32 = POSTER_RADIUS - 1.0;

/// Corner radius of a Continue watching frame (design: 14 px).
const FRAME_RADIUS: f32 = 14.0;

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
pub fn cover(title: &str, image: Option<Arc<RenderImage>>) -> Div {
    let base = placeholder()
        .relative()
        .w_full()
        .aspect_ratio(POSTER_RATIO)
        .rounded(px(POSTER_RADIUS))
        .border_1()
        .border_color(theme::white(0.06))
        .overflow_hidden();
    match image {
        // Bytes from the engine, never a URL: `img()` gets an `Arc<RenderImage>` only here.
        // It fades in when it arrives, instead of popping over the placeholder.
        Some(image) => base.child(motion::fade_in(
            "poster-image",
            img(image)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                // GPUI does not clip children to a parent's rounded corners: the image
                // gets its own radius (the poster's minus its 1 px border).
                .rounded(px(INNER_RADIUS))
                .object_fit(ObjectFit::Cover),
            motion::SMOOTH,
        )),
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
    image: Option<Arc<RenderImage>>,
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

/// A 16:9 picture for Continue watching (design 01): a round Play in the middle and the
/// progress bar inset at the bottom; the title and the episode under it, the time left on
/// the right. `fraction` is how much was watched (0.0 to 1.0). The caller adds
/// `.on_click(..)`.
pub fn frame(
    id: impl Into<ElementId>,
    title: &str,
    caption: Option<&str>,
    left: Option<&str>,
    image: Option<Arc<RenderImage>>,
    fraction: Option<f32>,
) -> Stateful<Div> {
    let picture = placeholder()
        .relative()
        .w_full()
        .aspect_ratio(16.0 / 9.0)
        .rounded(px(FRAME_RADIUS))
        .border_1()
        .border_color(theme::white(0.06))
        .overflow_hidden();
    let picture = match image {
        // Bytes from the engine, never a URL.
        Some(image) => picture.child(motion::fade_in(
            "frame-image",
            img(image)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                // GPUI does not clip children to a parent's rounded corners.
                .rounded(px(FRAME_RADIUS - 1.0))
                .object_fit(ObjectFit::Cover),
            motion::SMOOTH,
        )),
        None => picture.child(
            div()
                .absolute()
                .left(px(12.))
                .top(px(10.))
                .font_family(theme::MONO)
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(initials(title)),
        ),
    };
    let play = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(theme::bg_alpha(0.55))
                .border_1()
                .border_color(theme::white(0.14))
                .child(icon(Icon::Play, 16., theme::text())),
        );
    let picture = picture.child(play);
    let picture = match fraction {
        Some(share) => picture.child(
            div()
                .absolute()
                .left(px(12.))
                .right(px(12.))
                .bottom(px(12.))
                .h(px(4.))
                .rounded(px(2.))
                .bg(theme::white(0.18))
                .child(
                    div()
                        .h_full()
                        .w(relative(share.clamp(0.0, 1.0)))
                        .rounded(px(2.))
                        .bg(theme::accent()),
                ),
        ),
        None => picture,
    };
    div()
        .id(id)
        .group("frame-card")
        .flex()
        .flex_col()
        .gap_3()
        .min_w_0()
        .cursor_pointer()
        .child(picture.group_hover("frame-card", |style| style.border_color(theme::accent())))
        .child(
            div()
                .flex()
                .justify_between()
                .gap_3()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(title.to_owned()),
                        )
                        .children(caption.map(|caption| {
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(theme::muted())
                                .child(caption.to_owned())
                        })),
                )
                .children(left.map(|left| {
                    div()
                        .flex_none()
                        .pt_1()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(left.to_owned())
                })),
        )
}

/// A still of `width` × `height` pixels with rounded corners: the image from the engine
/// when it has arrived, `fallback` (an episode number, say) in its place until then.
pub fn still(width: f32, height: f32, fallback: &str, image: Option<Arc<RenderImage>>) -> Div {
    let frame = div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(theme::surface_hi());
    match image {
        // Bytes from the engine, never a URL.
        Some(image) => frame.child(motion::fade_in(
            "still-image",
            img(image).size_full().object_fit(ObjectFit::Cover),
            motion::SMOOTH,
        )),
        None => frame
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::muted())
            .child(fallback.to_owned()),
    }
}

/// The small round check over a Continue watching frame: "Mark as watched", which
/// takes the title off the list. The caller places it and adds `.on_click(..)`.
pub fn done_button(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme::black(0.6))
        .border_1()
        .border_color(theme::white(0.2))
        .cursor_pointer()
        .hover(|style| style.bg(theme::accent()))
        .child(icon(Icon::Check, 14., theme::text()))
}

/// A background image filling its (relative) parent, cropped to cover it.
pub fn backdrop(image: Arc<RenderImage>) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(motion::fade_in(
            "backdrop-image",
            // Bytes from the engine, never a URL.
            img(image).size_full().object_fit(ObjectFit::Cover),
            motion::SLOW,
        ))
}

/// An addon logo of `size` pixels: the image from the engine when there is one, its
/// initials on a placeholder otherwise.
pub fn logo_block(name: &str, size: f32, image: Option<Arc<RenderImage>>) -> Div {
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
        Some(image) => base.child(
            img(image)
                .size_full()
                .rounded(px(size / 4.0))
                .object_fit(ObjectFit::Contain),
        ),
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
