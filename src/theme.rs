//! Colors and fonts of the app. One warm dark theme with a single amber accent, from the
//! Duckly design (`Duckly Screens`). The design writes its colors in OKLCH; these are the
//! same colors converted to sRGB once, by hand.

use gpui::{Rgba, rgb, rgba};

/// The interface font, bundled in `assets/fonts` (SIL Open Font License).
pub const SANS: &str = "Instrument Sans";

/// Numbers, versions, file names and shortcuts, bundled in `assets/fonts` (SIL OFL).
pub const MONO: &str = "JetBrains Mono";

/// Window background. `oklch(0.15 0.004 60)`.
pub fn bg() -> Rgba {
    rgb(0x0c0b09)
}

/// Window background, fully transparent (start of edge fades).
pub fn bg_clear() -> Rgba {
    rgba(0x0c0b0900)
}

/// Window background at a given opacity, for fades over images.
/// The warm glow in the top left of the window's background: the accent, faint.
pub fn glow_warm() -> Rgba {
    rgba(0xeeb15414)
}

/// The cool glow in the bottom right of the window's background, fainter.
pub fn glow_cool() -> Rgba {
    rgba(0x5a6bd80f)
}

pub fn bg_alpha(alpha: f32) -> Rgba {
    let mut color = bg();
    color.a = alpha.clamp(0.0, 1.0);
    color
}

/// Cards and dropdowns. `oklch(0.19 0.005 60)`.
pub fn surface() -> Rgba {
    rgb(0x161312)
}

/// Hovered or selected surface, a selected settings entry. `oklch(0.21 0.005 60)`.
pub fn surface_hi() -> Rgba {
    rgb(0x1a1816)
}

/// The search field and stream rows. `oklch(0.20 0.005 60)`.
pub fn field() -> Rgba {
    rgb(0x181614)
}

/// Placeholder fill where an image will be (the design's stripes, flattened).
pub fn placeholder() -> Rgba {
    rgb(0x1c1a18)
}

/// Darker end of a placeholder.
pub fn placeholder_low() -> Rgba {
    rgb(0x171413)
}

/// Hairlines between sections. `oklch(0.24 0.005 60)`.
pub fn border() -> Rgba {
    rgb(0x211f1d)
}

/// Outline of cards. `oklch(0.25 0.006 60)`.
pub fn border_card() -> Rgba {
    rgb(0x24211f)
}

/// Outline of fields. `oklch(0.28 0.006 60)`.
pub fn border_field() -> Rgba {
    rgb(0x2b2826)
}

/// Outline of pills and chips. `oklch(0.30 0.006 60)`.
pub fn border_pill() -> Rgba {
    rgb(0x302d2b)
}

/// Outline of outlined buttons. `oklch(0.32 0.006 60)`.
pub fn border_button() -> Rgba {
    rgb(0x353230)
}

/// A neutral raised fill: the play button of a stream, a selected segment.
/// `oklch(0.28..0.30 0.006 60)`.
pub fn raised() -> Rgba {
    rgb(0x2b2826)
}

/// Primary text. `oklch(0.95 0.006 80)`.
pub fn text() -> Rgba {
    rgb(0xf1eeea)
}

/// Names inside quieter lines, e.g. cast. `oklch(0.90 0.006 80)`.
pub fn text_soft() -> Rgba {
    rgb(0xe0deda)
}

/// Body text on dark surfaces: descriptions, unselected pills. `oklch(0.78..0.85)`.
pub fn secondary() -> Rgba {
    rgb(0xc0bdba)
}

/// Secondary text. `oklch(0.70 0.008 70)`.
pub fn muted() -> Rgba {
    rgb(0xa29e99)
}

/// The quietest text: footnotes. `oklch(0.62 0.008 70)`.
pub fn faint() -> Rgba {
    rgb(0x898581)
}

/// Brand accent, amber. `oklch(0.80 0.13 75)`.
pub fn accent() -> Rgba {
    rgb(0xeeb154)
}

/// Accent when hovered. `oklch(0.88 0.10 75)`.
pub fn accent_hi() -> Rgba {
    rgb(0xfece8c)
}

/// Accent as a tint behind a selected row. `oklch(0.80 0.13 75 / 0.10)`.
pub fn accent_soft() -> Rgba {
    rgba(0xeeb1541a)
}

/// Accent as the outline of a selected row. `oklch(0.80 0.13 75 / 0.55)`.
pub fn accent_line() -> Rgba {
    rgba(0xeeb1548c)
}

/// Selected text in a field: the accent, translucent.
pub fn selection() -> Rgba {
    rgba(0xeeb15459)
}

/// Text and icons drawn on the accent. `oklch(0.20 0.03 70)`.
pub fn ink() -> Rgba {
    rgb(0x1f1306)
}

/// Errors.
pub fn danger() -> Rgba {
    rgb(0xef6661)
}

/// Healthy.
pub fn ok() -> Rgba {
    rgb(0x63d18f)
}

/// Degraded.
pub fn warn() -> Rgba {
    rgb(0xebbd57)
}

/// The dim layer behind a dialog.
pub fn scrim() -> Rgba {
    rgba(0x020201cc)
}

/// White at `alpha`: the design's `oklch(1 0 0 / a)` washes on cards, pills and rows.
pub fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha.clamp(0.0, 1.0),
    }
}

/// Black at `alpha`: the design's `oklch(0 0 0 / a)` wells (segmented controls, fields).
pub fn black(alpha: f32) -> Rgba {
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: alpha.clamp(0.0, 1.0),
    }
}
