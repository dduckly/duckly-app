//! Keyboard shortcuts (spec A6.1): Cmd+F search, Esc or Cmd+[ back, Cmd+R reload the
//! screen, Cmd+Q quit. Ctrl+F, Esc or Alt+Left, Ctrl+R or F5, and Ctrl+Q elsewhere.

use gpui::{App, KeyBinding, actions};

actions!(duckly, [FocusSearch, GoBack, Refresh, Quit]);

/// Registers the shortcuts and the app-wide Quit. Called once, before the window opens.
pub fn register(cx: &mut App) {
    let bindings = if cfg!(target_os = "macos") {
        vec![
            KeyBinding::new("cmd-f", FocusSearch, None),
            KeyBinding::new("escape", GoBack, None),
            KeyBinding::new("cmd-[", GoBack, None),
            KeyBinding::new("cmd-r", Refresh, None),
            KeyBinding::new("cmd-q", Quit, None),
        ]
    } else {
        vec![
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
