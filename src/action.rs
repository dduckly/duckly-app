//! What a screen asks the root to do. The Command pattern, one level above the engine's own.

use duckly::protocol::{Command, InstallPreview};

use crate::navigator::Route;

/// The result of a user input, returned by a screen model and executed by the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Nothing to do.
    None,
    /// Go to another place.
    Navigate(Route),
    /// Fetch an addon manifest and show what it would install. Installs nothing.
    Install {
        /// The manifest URL as typed.
        url: String,
        /// The user says it runs on their machine or LAN.
        local: bool,
    },
    /// Install what the preview showed, after the user confirmed.
    ConfirmInstall(InstallPreview),
    /// Search every addon for this text (already trimmed, never empty).
    Search(String),
    /// Drop the current search.
    ClearSearch,
    /// Load the next page of row `n` of the home feed.
    LoadMoreRow(u32),
    /// Send a command to the engine.
    Dispatch(Command),
}
