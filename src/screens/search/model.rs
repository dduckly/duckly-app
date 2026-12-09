//! Presentation model of the search screen. Pure.
//!
//! Debounce (spec 5.3): typing only bumps a generation and asks the view for a timer;
//! the timer comes back as `Msg::Debounced(generation)`, and only the newest one searches.
//! No sleeping, no clock: tests drive it with messages.

use std::collections::BTreeMap;
use std::time::Duration;

use duckly::model::{MediaRef, ProviderId, Url};
use duckly::protocol::SearchView;

use crate::action::Action;
use crate::navigator::Route;
use crate::outcomes::{self, Status};

/// Quiet time after the last keystroke before a search starts.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

/// Results drawn at first, and added per "Show more".
pub const PAGE: usize = 48;

/// Recent searches kept (in memory only: the app writes nothing to disk, spec 10).
pub const RECENT_MAX: usize = 8;

/// One result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// What it opens.
    pub media: MediaRef,
    /// Display title.
    pub title: String,
    /// Year text as the addon sent it, trimmed; the caption inside a group.
    pub year: Option<String>,
    /// Name of the addon that found it (its id while the name is unknown).
    pub addon: String,
    /// Name of that addon's catalog it came from, e.g. `Popular`.
    pub catalog: String,
    /// The kind as a heading reads it, e.g. `Movies`, `Series`.
    pub kind: String,
    /// Poster address; the image itself comes from the engine.
    pub poster: Option<Url>,
}

/// Results of one catalog of one addon, and one kind, as the design groups them
/// ("Cinemeta · Popular").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<'a> {
    /// Addon name.
    pub addon: &'a str,
    /// Catalog name.
    pub catalog: &'a str,
    /// Kind heading.
    pub kind: &'a str,
    /// The results, each with its index in `SearchModel::visible`.
    pub hits: Vec<(usize, &'a Hit)>,
}

/// What the line under the field says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// Nothing searched yet.
    Idle,
    /// Asked, nothing back yet.
    Searching,
    /// Some results; more addons may still answer.
    Results {
        /// Number of results.
        count: usize,
        /// Every addon has answered.
        complete: bool,
    },
    /// Every addon answered, none found anything.
    NothingFound(String),
}

/// User input and timer ticks on the search screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// The field changed.
    TextChanged(String),
    /// The debounce timer of this generation fired.
    Debounced(u64),
    /// Enter: search now.
    Submit,
    /// A result was clicked.
    Open(usize),
    /// "Show more" was clicked.
    ShowMore,
    /// A recent search was clicked.
    UseRecent(usize),
    /// A kind pill was clicked; `None` is "All".
    Filter(Option<String>),
}

/// State of the search screen.
#[derive(Debug)]
pub struct SearchModel {
    text: String,
    generation: u64,
    timer: Option<u64>,
    searched: Option<String>,
    hits: Vec<Hit>,
    statuses: Vec<Status>,
    complete: bool,
    limit: usize,
    /// Only results of this kind are drawn; `None` draws all.
    filter: Option<String>,
    names: BTreeMap<ProviderId, String>,
    /// Searches the user meant (Enter, or a result opened), newest first.
    recent: Vec<String>,
}

impl Default for SearchModel {
    fn default() -> Self {
        Self {
            text: String::new(),
            generation: 0,
            timer: None,
            searched: None,
            hits: Vec::new(),
            statuses: Vec::new(),
            complete: false,
            limit: PAGE,
            filter: None,
            names: BTreeMap::new(),
            recent: Vec::new(),
        }
    }
}

impl SearchModel {
    /// Which addon is called what, for status lines.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>) {
        self.names = names;
    }

    /// A timer the view must start: fire `Msg::Debounced(generation)` after `DEBOUNCE`.
    /// Taking it clears it, so each request is started once.
    pub fn take_timer(&mut self) -> Option<u64> {
        self.timer.take()
    }

    /// Takes a new snapshot from the engine. Snapshots of an older search are ignored.
    /// Returns false when nothing changed.
    pub fn apply(&mut self, view: &SearchView) -> bool {
        if self.searched.as_deref() != Some(view.query.as_str()) {
            return false;
        }
        let hits: Vec<Hit> = view
            .hits
            .iter()
            .map(|hit| Hit {
                media: hit.media.clone(),
                title: hit.title.clone(),
                year: hit
                    .year_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|year| !year.is_empty())
                    .map(str::to_owned),
                addon: self
                    .names
                    .get(&hit.provider)
                    .cloned()
                    .unwrap_or_else(|| hit.provider.to_string()),
                catalog: if hit.catalog_name.trim().is_empty() {
                    hit.catalog_id.clone()
                } else {
                    hit.catalog_name.trim().to_owned()
                },
                kind: crate::screens::home::type_label(hit.media.content_type.as_str()),
                poster: hit.poster.clone(),
            })
            .collect();
        let statuses = outcomes::statuses(&view.outcomes, &self.names);
        if hits == self.hits && statuses == self.statuses && view.complete == self.complete {
            return false;
        }
        self.hits = hits;
        self.statuses = statuses;
        self.complete = view.complete;
        true
    }

    /// What the line under the field says.
    pub fn phase(&self) -> Phase {
        match &self.searched {
            None => Phase::Idle,
            Some(query) if self.hits.is_empty() && self.complete => {
                Phase::NothingFound(query.clone())
            }
            Some(_) if self.hits.is_empty() => Phase::Searching,
            Some(_) => Phase::Results {
                count: self.hits.len(),
                complete: self.complete,
            },
        }
    }

    /// True while typed text waits for its search (the debounce is running).
    pub fn typing(&self) -> bool {
        let query = self.text.trim();
        !query.is_empty() && self.searched.as_deref() != Some(query)
    }

    /// True while something is on its way: typed text not searched yet, or addons that
    /// have not answered.
    pub fn busy(&self) -> bool {
        self.typing() || (self.searched.is_some() && !self.complete)
    }

    /// The query of the current search, if one runs.
    pub fn searched(&self) -> Option<&str> {
        self.searched.as_deref()
    }

    /// The text as typed (or set from a recent search).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Recent searches, newest first.
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// Results of the selected kind (all of them under "All").
    fn shown(&self) -> impl Iterator<Item = &Hit> {
        self.hits
            .iter()
            .filter(|hit| self.filter.as_ref().is_none_or(|kind| &hit.kind == kind))
    }

    /// Results to draw.
    pub fn visible(&self) -> Vec<&Hit> {
        self.shown().take(self.limit).collect()
    }

    /// Results not drawn yet.
    pub fn hidden(&self) -> usize {
        self.shown().count().saturating_sub(self.limit)
    }

    /// The kinds among the results, in the order they first appear: the filter pills.
    pub fn kinds(&self) -> Vec<&str> {
        let mut kinds: Vec<&str> = Vec::new();
        for hit in &self.hits {
            if !kinds.contains(&hit.kind.as_str()) {
                kinds.push(&hit.kind);
            }
        }
        kinds
    }

    /// How many results a kind pill keeps; `None` is "All".
    pub fn kind_count(&self, kind: Option<&str>) -> usize {
        self.hits
            .iter()
            .filter(|hit| kind.is_none_or(|kind| hit.kind == kind))
            .count()
    }

    /// The selected kind; `None` is "All".
    pub fn filter(&self) -> Option<&str> {
        self.filter.as_deref()
    }

    /// The drawn results grouped by addon and kind, groups in the order of their first
    /// result (the engine ranks results; the best group comes first).
    pub fn groups(&self) -> Vec<Group<'_>> {
        let mut groups: Vec<Group<'_>> = Vec::new();
        for (index, hit) in self.visible().into_iter().enumerate() {
            let found = groups.iter().position(|group| {
                group.addon == hit.addon && group.catalog == hit.catalog && group.kind == hit.kind
            });
            match found.and_then(|at| groups.get_mut(at)) {
                Some(group) => group.hits.push((index, hit)),
                None => groups.push(Group {
                    addon: &hit.addon,
                    catalog: &hit.catalog,
                    kind: &hit.kind,
                    hits: vec![(index, hit)],
                }),
            }
        }
        groups
    }

    /// Titles, groups (catalogs) and addons among all results: "21 titles from 3
    /// catalogs across 2 addons".
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut groups: Vec<(&str, &str, &str)> = Vec::new();
        let mut addons: Vec<&str> = Vec::new();
        for hit in &self.hits {
            let group = (hit.addon.as_str(), hit.catalog.as_str(), hit.kind.as_str());
            if !groups.contains(&group) {
                groups.push(group);
            }
            if !addons.contains(&hit.addon.as_str()) {
                addons.push(&hit.addon);
            }
        }
        (self.hits.len(), groups.len(), addons.len())
    }

    /// One line per addon of the current search.
    pub fn statuses(&self) -> &[Status] {
        &self.statuses
    }

    /// Answers a user input or a timer tick.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::TextChanged(text) => {
                if text != self.text {
                    self.text = text;
                    self.generation = self.generation.wrapping_add(1);
                    self.timer = Some(self.generation);
                }
                Action::None
            }
            Msg::Debounced(generation) => {
                if generation == self.generation {
                    self.run()
                } else {
                    Action::None
                }
            }
            Msg::Submit => {
                // A pending tick must not search a second time.
                self.generation = self.generation.wrapping_add(1);
                self.timer = None;
                let action = self.run();
                let text = self.text.clone();
                self.remember(&text);
                action
            }
            Msg::Open(index) => {
                let Some(media) = self.visible().get(index).map(|hit| hit.media.clone()) else {
                    return Action::None;
                };
                if let Some(query) = self.searched.clone() {
                    self.remember(&query);
                }
                Action::Navigate(Route::Detail(media))
            }
            Msg::UseRecent(index) => {
                let Some(query) = self.recent.get(index).cloned() else {
                    return Action::None;
                };
                self.text = query.clone();
                self.generation = self.generation.wrapping_add(1);
                self.timer = None;
                self.remember(&query);
                self.run()
            }
            Msg::ShowMore => {
                self.limit = self.limit.saturating_add(PAGE);
                Action::None
            }
            Msg::Filter(kind) => {
                self.filter = kind;
                self.limit = PAGE;
                Action::None
            }
        }
    }

    fn run(&mut self) -> Action {
        let query = self.text.trim();
        if query.is_empty() {
            if self.searched.take().is_some() {
                self.reset_results();
                return Action::ClearSearch;
            }
            return Action::None;
        }
        if self.searched.as_deref() == Some(query) {
            return Action::None;
        }
        let query = query.to_owned();
        self.searched = Some(query.clone());
        self.reset_results();
        Action::Search(query)
    }

    /// Puts a query first in the recent list, once, ignoring case.
    fn remember(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let lower = query.to_lowercase();
        self.recent.retain(|item| item.to_lowercase() != lower);
        self.recent.insert(0, query.to_owned());
        self.recent.truncate(RECENT_MAX);
    }

    fn reset_results(&mut self) {
        self.hits.clear();
        self.statuses.clear();
        self.complete = false;
        self.limit = PAGE;
        self.filter = None;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use duckly::model::ContentType;
    use duckly::protocol::{AddonOutcome, SearchHit, TargetOutcome};

    use super::*;

    fn typed(text: &str) -> (SearchModel, u64) {
        let mut model = SearchModel::default();
        model.update(Msg::TextChanged(text.to_owned()));
        let generation = model.take_timer().expect("a timer");
        (model, generation)
    }

    fn hit(id: &str) -> SearchHit {
        SearchHit {
            media: MediaRef::new(ContentType::movie(), id),
            title: format!("Title {id}"),
            poster: None,
            year_text: None,
            provider: ProviderId::new("p"),
            catalog_id: "test".to_owned(),
            catalog_name: "Test".to_owned(),
            also_from: Vec::new(),
        }
    }

    fn view(query: &str, hits: Vec<SearchHit>, complete: bool) -> SearchView {
        SearchView {
            query: query.to_owned(),
            outcomes: vec![TargetOutcome {
                provider: ProviderId::new("p"),
                target: "*".to_owned(),
                outcome: AddonOutcome::Ok {
                    count: hits.len(),
                    elapsed: Duration::from_millis(5),
                },
            }],
            hits,
            complete,
        }
    }

    fn searching(text: &str) -> SearchModel {
        let (mut model, generation) = typed(text);
        model.update(Msg::Debounced(generation));
        model
    }

    #[test]
    fn typing_does_not_search_before_the_timer() {
        let mut model = SearchModel::default();
        assert_eq!(
            model.update(Msg::TextChanged("ha".to_owned())),
            Action::None
        );
        assert!(model.take_timer().is_some());
        assert!(model.take_timer().is_none());
        assert_eq!(model.phase(), Phase::Idle);
    }

    #[test]
    fn the_timer_searches_the_trimmed_text() {
        let (mut model, generation) = typed("  harbor ");
        assert_eq!(
            model.update(Msg::Debounced(generation)),
            Action::Search("harbor".to_owned())
        );
        assert_eq!(model.phase(), Phase::Searching);
    }

    #[test]
    fn only_the_newest_timer_counts() {
        let (mut model, old) = typed("har");
        model.update(Msg::TextChanged("harbor".to_owned()));
        let new = model.take_timer().expect("a timer");
        assert_eq!(model.update(Msg::Debounced(old)), Action::None);
        assert_eq!(
            model.update(Msg::Debounced(new)),
            Action::Search("harbor".to_owned())
        );
    }

    #[test]
    fn enter_searches_at_once_and_the_late_timer_does_nothing() {
        let (mut model, generation) = typed("harbor");
        assert_eq!(
            model.update(Msg::Submit),
            Action::Search("harbor".to_owned())
        );
        assert_eq!(model.update(Msg::Debounced(generation)), Action::None);
    }

    #[test]
    fn the_same_text_is_not_searched_twice() {
        let mut model = searching("harbor");
        model.update(Msg::TextChanged("harbor ".to_owned()));
        let generation = model.take_timer().expect("a timer");
        assert_eq!(model.update(Msg::Debounced(generation)), Action::None);
    }

    #[test]
    fn clearing_the_field_drops_the_search() {
        let mut model = searching("harbor");
        model.update(Msg::TextChanged(String::new()));
        let generation = model.take_timer().expect("a timer");
        assert_eq!(
            model.update(Msg::Debounced(generation)),
            Action::ClearSearch
        );
        assert_eq!(model.phase(), Phase::Idle);
    }

    #[test]
    fn results_arrive_progressively() {
        let mut model = searching("t");
        assert!(model.apply(&view("t", vec![hit("a")], false)));
        assert_eq!(
            model.phase(),
            Phase::Results {
                count: 1,
                complete: false
            }
        );
        assert!(model.apply(&view("t", vec![hit("a"), hit("b")], true)));
        assert_eq!(
            model.phase(),
            Phase::Results {
                count: 2,
                complete: true
            }
        );
        assert_eq!(model.statuses().len(), 1);
    }

    #[test]
    fn busy_while_typing_and_while_addons_answer() {
        let (mut model, generation) = typed("harbor");
        assert!(model.typing());
        assert!(model.busy());
        model.update(Msg::Debounced(generation));
        assert!(!model.typing());
        assert!(model.busy());
        model.apply(&view("harbor", vec![hit("a")], true));
        assert!(!model.busy());
    }

    #[test]
    fn a_snapshot_of_an_older_search_is_ignored() {
        let mut model = searching("new");
        assert!(!model.apply(&view("old", vec![hit("a")], true)));
        assert_eq!(model.phase(), Phase::Searching);
    }

    #[test]
    fn nothing_found_names_the_query() {
        let mut model = searching("zzz");
        model.apply(&view("zzz", Vec::new(), true));
        assert_eq!(model.phase(), Phase::NothingFound("zzz".to_owned()));
    }

    #[test]
    fn a_result_opens_its_detail() {
        let mut model = searching("t");
        model.apply(&view("t", vec![hit("a")], true));
        assert_eq!(
            model.update(Msg::Open(0)),
            Action::Navigate(Route::Detail(MediaRef::new(ContentType::movie(), "a")))
        );
        assert_eq!(model.update(Msg::Open(5)), Action::None);
    }

    #[test]
    fn enter_and_opened_results_are_remembered_newest_first() {
        let (mut model, _) = typed("harbor");
        model.update(Msg::Submit);
        let mut model2 = searching("orchard");
        model2.apply(&view("orchard", vec![hit("a")], true));
        model2.update(Msg::Open(0));
        assert_eq!(model.recent(), ["harbor"]);
        assert_eq!(model2.recent(), ["orchard"]);
        model.update(Msg::TextChanged("Lantern".to_owned()));
        model.update(Msg::Submit);
        model.update(Msg::TextChanged("HARBOR".to_owned()));
        model.update(Msg::Submit);
        assert_eq!(model.recent(), ["HARBOR", "Lantern"]);
    }

    #[test]
    fn typing_alone_is_not_remembered() {
        let mut model = searching("har");
        model.apply(&view("har", vec![hit("a")], true));
        assert!(model.recent().is_empty());
    }

    #[test]
    fn the_recent_list_is_short() {
        let mut model = SearchModel::default();
        for n in 0..20 {
            model.update(Msg::TextChanged(format!("q{n}")));
            model.update(Msg::Submit);
        }
        assert_eq!(model.recent().len(), RECENT_MAX);
        assert_eq!(model.recent()[0], "q19");
    }

    #[test]
    fn a_recent_search_runs_again() {
        let mut model = SearchModel::default();
        model.update(Msg::TextChanged("harbor".to_owned()));
        model.update(Msg::Submit);
        model.update(Msg::TextChanged(String::new()));
        let generation = model.take_timer().expect("a timer");
        model.update(Msg::Debounced(generation));
        assert_eq!(
            model.update(Msg::UseRecent(0)),
            Action::Search("harbor".to_owned())
        );
        assert_eq!(model.text(), "harbor");
        assert_eq!(model.update(Msg::UseRecent(5)), Action::None);
    }

    #[test]
    fn years_are_trimmed_and_blank_ones_dropped() {
        let mut model = searching("t");
        let mut with_year = hit("a");
        with_year.year_text = Some(" 2010 ".to_owned());
        let mut blank = hit("b");
        blank.year_text = Some(" ".to_owned());
        model.apply(&view("t", vec![with_year, blank], true));
        let years: Vec<Option<&str>> = model
            .visible()
            .iter()
            .map(|hit| hit.year.as_deref())
            .collect();
        assert_eq!(years, [Some("2010"), None]);
    }

    fn hit_of(id: &str, provider: &str, kind: ContentType) -> SearchHit {
        let mut found = hit(id);
        found.media = MediaRef::new(kind, id);
        found.provider = ProviderId::new(provider);
        found
    }

    #[test]
    fn a_catalog_makes_its_own_group_and_a_blank_name_shows_the_id() {
        let mut model = searching("t");
        let mut top = hit("a");
        top.catalog_id = "top".to_owned();
        top.catalog_name = "Popular".to_owned();
        let mut blank = hit("b");
        blank.catalog_id = "new".to_owned();
        blank.catalog_name = " ".to_owned();
        model.apply(&view("t", vec![top, blank], true));
        let catalogs: Vec<&str> = model.groups().iter().map(|group| group.catalog).collect();
        assert_eq!(catalogs, ["Popular", "new"]);
        assert_eq!(model.counts(), (2, 2, 1));
    }

    #[test]
    fn results_group_by_addon_and_kind_in_rank_order() {
        let mut model = searching("t");
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("p"), "Alpha".to_owned());
        model.set_names(names);
        model.apply(&view(
            "t",
            vec![
                hit_of("a", "p", ContentType::movie()),
                hit_of("b", "q", ContentType::series()),
                hit_of("c", "p", ContentType::movie()),
                hit_of("d", "p", ContentType::series()),
            ],
            true,
        ));
        let groups = model.groups();
        let heads: Vec<(&str, &str, usize)> = groups
            .iter()
            .map(|group| (group.addon, group.kind, group.hits.len()))
            .collect();
        assert_eq!(
            heads,
            [
                ("Alpha", "Movies", 2),
                ("q", "Series", 1),
                ("Alpha", "Series", 1)
            ]
        );
        let first = groups.first().expect("a group");
        let indexes: Vec<usize> = first.hits.iter().map(|(index, _)| *index).collect();
        assert_eq!(indexes, [0, 2]);
        assert_eq!(model.counts(), (4, 3, 2));
    }

    #[test]
    fn a_kind_filter_narrows_the_results_and_a_new_search_clears_it() {
        let mut model = searching("t");
        model.apply(&view(
            "t",
            vec![
                hit_of("a", "p", ContentType::movie()),
                hit_of("b", "p", ContentType::series()),
            ],
            true,
        ));
        assert_eq!(model.kinds(), ["Movies", "Series"]);
        assert_eq!(model.kind_count(None), 2);
        assert_eq!(model.kind_count(Some("Series")), 1);
        model.update(Msg::Filter(Some("Series".to_owned())));
        assert_eq!(model.visible().len(), 1);
        assert_eq!(
            model.update(Msg::Open(0)),
            Action::Navigate(Route::Detail(MediaRef::new(ContentType::series(), "b")))
        );
        model.update(Msg::TextChanged("u".to_owned()));
        model.update(Msg::Submit);
        assert_eq!(model.filter(), None);
    }

    #[test]
    fn many_results_are_drawn_a_page_at_a_time() {
        let mut model = searching("t");
        let hits = (0..100).map(|i| hit(&i.to_string())).collect();
        model.apply(&view("t", hits, true));
        assert_eq!(model.visible().len(), PAGE);
        assert_eq!(model.hidden(), 100 - PAGE);
        model.update(Msg::ShowMore);
        assert_eq!(model.visible().len(), 2 * PAGE);
    }
}
