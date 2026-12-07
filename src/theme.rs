//! Colors of the app. One dark theme: near-black violet surfaces, one accent.

use gpui::{Rgba, rgb, rgba};

/// Window background.
pub fn bg() -> Rgba {
    rgb(0x0d0c14)
}

/// Window background, fully transparent (start of edge fades).
pub fn bg_clear() -> Rgba {
    rgba(0x0d0c1400)
}

/// Sidebar, cards, panels.
pub fn surface() -> Rgba {
    rgb(0x15141f)
}

/// Hovered or raised surface.
pub fn surface_hi() -> Rgba {
    rgb(0x1f1d2e)
}

/// Hairlines.
pub fn border() -> Rgba {
    rgb(0x2a2840)
}

/// Primary text.
pub fn text() -> Rgba {
    rgb(0xf3f2fb)
}

/// Secondary text.
pub fn muted() -> Rgba {
    rgb(0x9390ad)
}

/// Brand accent.
pub fn accent() -> Rgba {
    rgb(0x7c5cff)
}

/// Accent when hovered.
pub fn accent_hi() -> Rgba {
    rgb(0x937aff)
}

/// Accent as a tint behind the active sidebar entry.
pub fn accent_soft() -> Rgba {
    rgba(0x7c5cff33)
}

/// Errors.
pub fn danger() -> Rgba {
    rgb(0xff6b81)
}

/// Healthy.
pub fn ok() -> Rgba {
    rgb(0x3ddc97)
}

/// Degraded.
pub fn warn() -> Rgba {
    rgb(0xf5b84a)
}
