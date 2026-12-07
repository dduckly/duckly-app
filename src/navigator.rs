//! Where the user is. Pure: no windows, no engine, no I/O.

use duckly::model::{MediaRef, VideoRef};

/// A place the user can be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// Feed rows.
    Home,
    /// Search across addons.
    Search,
    /// Installed addons.
    Addons,
    /// Details of one title.
    Detail(MediaRef),
    /// Ranked streams of one video.
    Streams {
        /// The video.
        video: VideoRef,
        /// What to call it in the header, e.g. `Show · S1E2 Pilot`.
        title: String,
    },
}

impl Route {
    /// Root routes are the sidebar entries. Going to one clears the history.
    pub fn is_root(&self) -> bool {
        !matches!(self, Self::Detail(_) | Self::Streams { .. })
    }

    /// Short name for the top bar.
    pub fn title(&self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Search => "Search",
            Self::Addons => "Addons",
            Self::Detail(_) => "Details",
            Self::Streams { .. } => "Streams",
        }
    }
}

/// Current route plus the routes the user can go back to.
#[derive(Debug)]
pub struct Navigator {
    current: Route,
    history: Vec<Route>,
}

impl Navigator {
    /// Starts on `start` with no history.
    pub fn new(start: Route) -> Self {
        Self {
            current: start,
            history: Vec::new(),
        }
    }

    /// Where the user is now.
    pub fn current(&self) -> &Route {
        &self.current
    }

    /// The sidebar entry this place belongs to (a detail belongs to where it was opened from).
    pub fn active_root(&self) -> &Route {
        self.history.first().unwrap_or(&self.current)
    }

    /// True when `back` would go somewhere.
    pub fn can_back(&self) -> bool {
        !self.history.is_empty()
    }

    /// Root routes replace the stack; other routes are pushed on it.
    pub fn navigate(&mut self, route: Route) {
        if route.is_root() {
            self.history.clear();
            self.current = route;
        } else {
            let previous = std::mem::replace(&mut self.current, route);
            self.history.push(previous);
        }
    }

    /// Goes back one step. Returns false when there is nowhere to go.
    pub fn back(&mut self) -> bool {
        match self.history.pop() {
            Some(previous) => {
                self.current = previous;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use duckly::model::ContentType;

    use super::*;

    fn detail(id: &str) -> Route {
        Route::Detail(MediaRef::new(ContentType::movie(), id))
    }

    #[test]
    fn starts_without_history() {
        let nav = Navigator::new(Route::Home);
        assert_eq!(nav.current(), &Route::Home);
        assert!(!nav.can_back());
    }

    #[test]
    fn detail_is_pushed_and_back_returns() {
        let mut nav = Navigator::new(Route::Home);
        nav.navigate(detail("a"));
        assert_eq!(nav.current(), &detail("a"));
        assert!(nav.can_back());
        assert!(nav.back());
        assert_eq!(nav.current(), &Route::Home);
        assert!(!nav.can_back());
    }

    #[test]
    fn back_at_the_root_does_nothing() {
        let mut nav = Navigator::new(Route::Addons);
        assert!(!nav.back());
        assert_eq!(nav.current(), &Route::Addons);
    }

    #[test]
    fn a_root_route_clears_the_history() {
        let mut nav = Navigator::new(Route::Home);
        nav.navigate(detail("a"));
        nav.navigate(Route::Search);
        assert_eq!(nav.current(), &Route::Search);
        assert!(!nav.can_back());
    }

    #[test]
    fn streams_stack_on_top_of_a_detail() {
        let mut nav = Navigator::new(Route::Home);
        nav.navigate(detail("a"));
        nav.navigate(Route::Streams {
            video: VideoRef::new(ContentType::movie(), "a"),
            title: "A".to_owned(),
        });
        assert!(nav.back());
        assert_eq!(nav.current(), &detail("a"));
        assert!(nav.back());
        assert_eq!(nav.current(), &Route::Home);
    }

    #[test]
    fn a_detail_belongs_to_the_section_it_was_opened_from() {
        let mut nav = Navigator::new(Route::Home);
        nav.navigate(Route::Search);
        nav.navigate(detail("a"));
        assert_eq!(nav.active_root(), &Route::Search);
    }
}
