//! Motion: short, quiet animations that show where things come from. Each runs once,
//! when its element first appears (GPUI keeps the progress under the element's id, so a
//! redraw does not restart it), eases out, and is over in a quarter of a second or so:
//! nothing ever waits for an animation.
//!
//! An element that leaves the screen and comes back animates again; that is what makes
//! a panel slide in each time it opens.

use std::time::Duration;

use gpui::{Animation, AnimationExt, ElementId, IntoElement, Styled, ease_out_quint, px};

/// Small things: a toast, the player's controls.
pub const QUICK: Duration = Duration::from_millis(160);
/// A screen or a panel.
pub const SMOOTH: Duration = Duration::from_millis(260);
/// Large pictures (a backdrop), which should not pop.
pub const SLOW: Duration = Duration::from_millis(450);

/// The gap between one item of a list and the next as they come in one after another.
const STAGGER: Duration = Duration::from_millis(35);
/// Items after this many come in together, so a long list is not slow to appear.
const STAGGER_MAX: usize = 10;

/// Fades `element` in.
pub fn fade_in<E>(id: impl Into<ElementId>, element: E, duration: Duration) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(
        id,
        Animation::new(duration).with_easing(ease_out_quint()),
        |element, delta| element.opacity(delta),
    )
}

/// Fades `element` in while it rises the last `distance` pixels into place.
pub fn rise_in<E>(
    id: impl Into<ElementId>,
    element: E,
    distance: f32,
    duration: Duration,
) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(
        id,
        Animation::new(duration).with_easing(ease_out_quint()),
        move |element, delta| {
            element
                .relative()
                .top(px(distance * (1.0 - delta)))
                .opacity(delta)
        },
    )
}

/// Like [`rise_in`], for the `index`th item of a list: each starts a moment after the
/// one before it.
pub fn rise_in_nth<E>(id: impl Into<ElementId>, element: E, index: usize) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    let delay = STAGGER.as_secs_f32() * index.min(STAGGER_MAX) as f32;
    let own = SMOOTH.as_secs_f32();
    let total = delay + own;
    let ease = ease_out_quint();
    element.with_animation(
        id,
        Animation::new(Duration::from_secs_f32(total))
            .with_easing(move |t: f32| ease(((t * total - delay) / own).clamp(0.0, 1.0))),
        |element, delta| {
            element
                .relative()
                .top(px(10.0 * (1.0 - delta)))
                .opacity(delta)
        },
    )
}

/// Slides `element` in from the right over its last `distance` pixels, fading it in.
pub fn slide_in_right<E>(id: impl Into<ElementId>, element: E, distance: f32) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(
        id,
        Animation::new(SMOOTH).with_easing(ease_out_quint()),
        move |element, delta| {
            element
                .relative()
                .left(px(distance * (1.0 - delta)))
                .opacity(delta)
        },
    )
}
