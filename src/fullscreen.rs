//! Full screen for the built-in player.
//!
//! On macOS the window goes "simple" full screen: it covers the screen in place, with the
//! menu bar and Dock hidden, instead of moving to its own Space. macOS' own full screen
//! flips the title bar to opaque when it starts and, when the switch fails (the system
//! beeps), GPUI never turns it back, which left a grey bar over the app. Elsewhere the
//! platform's full screen is used.

use gpui::Window;

/// True while the window fills the screen, either way.
pub fn is_on(window: &Window) -> bool {
    window.is_fullscreen() || window.is_simple_fullscreen()
}

/// Into full screen, or back out of it.
pub fn toggle(window: &Window) {
    if cfg!(target_os = "macos") && !window.is_fullscreen() {
        window.toggle_simple_fullscreen();
    } else {
        // Also takes a window out of macOS' own full screen (the green button).
        window.toggle_fullscreen();
    }
}
