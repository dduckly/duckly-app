//! Keyboard shortcuts (spec A6.1): Cmd+F search, Esc or Cmd+[ back, Cmd+Q quit.
//! Ctrl+F, Esc or Alt+Left, and Ctrl+Q on Windows and Linux.

use gpui::{App, KeyBinding, actions};

actions!(duckly, [FocusSearch, GoBack, Quit]);

/// Registers the shortcuts and the app-wide Quit. Called once, before the window opens.
pub fn register(cx: &mut App) {
    let bindings = if cfg!(target_os = "macos") {
        vec![
            KeyBinding::new("cmd-f", FocusSearch, None),
            KeyBinding::new("escape", GoBack, None),
            KeyBinding::new("cmd-[", GoBack, None),
            KeyBinding::new("cmd-q", Quit, None),
        ]
    } else {
        vec![
            KeyBinding::new("ctrl-f", FocusSearch, None),
            KeyBinding::new("escape", GoBack, None),
            KeyBinding::new("alt-left", GoBack, None),
            KeyBinding::new("ctrl-q", Quit, None),
        ]
    };
    cx.bind_keys(bindings);
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
}
