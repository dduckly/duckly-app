//! Monochrome SVG icons. GPUI draws an SVG as a mask filled with the text color,
//! so one file works in every color.

use gpui::{Rgba, Svg, prelude::*, px, svg};

/// The icons the app ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// House.
    Home,
    /// Magnifier.
    Search,
    /// Blocks with a plus.
    Addons,
    /// Chevron to the left.
    Back,
    /// Triangle.
    Play,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Home => "icons/home.svg",
            Self::Search => "icons/search.svg",
            Self::Addons => "icons/addons.svg",
            Self::Back => "icons/back.svg",
            Self::Play => "icons/play.svg",
        }
    }
}

/// A square icon of `size` pixels in `color`.
pub fn icon(icon: Icon, size: f32, color: Rgba) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}
