//! What a screen asks the root to do. The Command pattern, one level above the engine's own.

use crate::navigator::Route;

/// The result of a user input, returned by a screen model and executed by the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Nothing to do.
    None,
    /// Go to another place.
    Navigate(Route),
}
