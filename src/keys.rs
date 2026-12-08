//! Keyboard shortcuts (spec A6.1): Cmd+K or Cmd+F search, Esc or Cmd+[ back, Cmd+R reload
//! the screen, Cmd+Q quit. Ctrl+K or Ctrl+F, Esc or Alt+Left, Ctrl+R or F5, and Ctrl+Q
//! elsewhere. The top bar shows the search shortcut as the design does.

use gpui::{App, KeyBinding, actions};

actions!(duckly, [FocusSearch, GoBack, Refresh, Quit]);

/// The search shortcut as the top bar prints it.
pub fn search_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        // The space keeps the ⌘ glyph (from a fallback font) off the K.
        "⌘ K"
    } else {
        "Ctrl K"
    }
}

/// Every shortcut with what it does, for the Settings screen.
pub fn listing() -> Vec<(&'static str, &'static str)> {
    if cfg!(target_os = "macos") {
        vec![
            ("⌘K or ⌘F", "Search"),
            ("Esc or ⌘[", "Back"),
            ("⌘R", "Reload the screen"),
            ("⌘Q", "Quit"),
        ]
    } else {
        vec![
            ("Ctrl K or Ctrl F", "Search"),
            ("Esc or Alt ←", "Back"),
            ("Ctrl R or F5", "Reload the screen"),
            ("Ctrl Q", "Quit"),
        ]
    }
}

/// Registers the shortcuts and the app-wide Quit. Called once, before the window opens.
pub fn register(cx: &mut App) {
    let bindings = if cfg!(target_os = "macos") {
        vec![
            KeyBinding::new("cmd-k", FocusSearch, None),
            KeyBinding::new("cmd-f", FocusSearch, None),
            KeyBinding::new("escape", GoBack, None),
            KeyBinding::new("cmd-[", GoBack, None),
            KeyBinding::new("cmd-r", Refresh, None),
            KeyBinding::new("cmd-q", Quit, None),
        ]
    } else {
        vec![
            KeyBinding::new("ctrl-k", FocusSearch, None),
            KeyBinding::new("ctrl-f", FocusSearch, None),
            KeyBinding::new("escape", GoBack, None),
            KeyBinding::new("alt-left", GoBack, None),
            KeyBinding::new("ctrl-r", Refresh, None),
            KeyBinding::new("f5", Refresh, None),
            KeyBinding::new("ctrl-q", Quit, None),
        ]
    };
    cx.bind_keys(bindings);
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
}
