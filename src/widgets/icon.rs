//! Monochrome SVG icons. GPUI draws an SVG as a mask filled with the text color,
//! so one file works in every color.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, ElementId, Rgba, Svg, Transformation, prelude::*, px, radians, svg,
};

/// The icons the app ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Magnifier.
    Search,
    /// Chevron to the left.
    Back,
    /// Triangle.
    Play,
    /// Open circle; spun by [`spinner`].
    Spinner,
    /// A cross.
    Close,
    /// An arrow into a tray.
    Downloads,
    /// A gear.
    Settings,
    /// Two bars.
    Pause,
    /// A speaker with sound waves.
    Volume,
    /// A speaker with a cross.
    Muted,
    /// Four corners pointing out.
    Fullscreen,
    /// Four corners pointing in.
    ExitFullscreen,
    /// A check mark ("In library").
    Check,
    /// A bin (delete a download).
    Trash,
    /// A circular arrow to the left (back 10 s).
    Rewind,
    /// A circular arrow to the right (forward 10 s).
    Forward,
    /// An open circle with an arrow head (refresh from the addons).
    Refresh,
    /// A screen with lines of text (subtitles).
    Subtitles,
    /// The addons.
    Addons,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Search => "icons/search.svg",
            Self::Back => "icons/back.svg",
            Self::Play => "icons/play.svg",
            Self::Spinner => "icons/spinner.svg",
            Self::Close => "icons/close.svg",
            Self::Downloads => "icons/downloads.svg",
            Self::Settings => "icons/settings.svg",
            Self::Pause => "icons/pause.svg",
            Self::Volume => "icons/volume.svg",
            Self::Muted => "icons/muted.svg",
            Self::Fullscreen => "icons/fullscreen.svg",
            Self::ExitFullscreen => "icons/exit-fullscreen.svg",
            Self::Check => "icons/check.svg",
            Self::Trash => "icons/trash.svg",
            Self::Rewind => "icons/rewind.svg",
            Self::Forward => "icons/forward.svg",
            Self::Refresh => "icons/refresh.svg",
            Self::Subtitles => "icons/subtitles.svg",
            Self::Addons => "icons/addons.svg",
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

/// A loader that turns once every 0.8 s. `id` must be unique among its siblings.
pub fn spinner(id: impl Into<ElementId>, size: f32, color: Rgba) -> impl IntoElement {
    icon(Icon::Spinner, size, color).with_animation(
        id,
        Animation::new(Duration::from_millis(800)).repeat(),
        |svg, delta| svg.with_transformation(Transformation::rotate(radians(delta * TAU))),
    )
}
