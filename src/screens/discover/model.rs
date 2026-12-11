//! Presentation model of the Discover screen. Pure: it reads the engine's views.
//!
//! The catalogs come from the enabled addons; the user picks a kind (movies, series, …),
//! one of its catalogs and, when the catalog offers them, a genre. The titles are one
//! long grid that asks for the next page when its end comes into sight.

use duckly::model::{CatalogRole, ContentType, Extras, MediaRef, ProviderId, Url};
use duckly::protocol::{AddonsView, Loadable, ShelfView};

use crate::action::Action;
use crate::navigator::Route;

/// One catalog the user can browse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    /// The addon.
    pub provider: ProviderId,
    /// The addon's name.
    pub addon: String,
    /// The catalog's id.
    pub id: String,
    /// The catalog's name.
    pub name: String,
    /// What it lists.
    pub content_type: ContentType,
    /// Genres it can be filtered by.
    pub genres: Vec<String>,
    /// It lists nothing without a genre.
    pub genre_required: bool,
}

/// One title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// What it opens.
    pub media: MediaRef,
    /// Display title.
    pub title: String,
    /// Year text as the addon sent it.
    pub year: Option<String>,
    /// Poster address; the image itself comes from the engine.
    pub poster: Option<Url>,
}

/// The titles of the picked catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Titles {
    /// Nothing picked yet (no catalogs).
    #[default]
    Idle,
    /// Waiting for the addon.
    Loading,
    /// The addon failed; its reason.
    Failed(String),
    /// What arrived so far.
    Ready(Vec<Card>),
}

/// One line of the page, as its lazy list draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The title and the pickers.
    Header,
    /// One line of the grid, from this title.
    Cards(usize),
    /// What is under the grid: loading, the end, a failure or nothing to show.
    Footer,
}

/// User input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// A kind pill.
    Kind(ContentType),
    /// A catalog pill, by its index among all catalogs.
    Catalog(usize),
    /// A genre; `None` is "All".
    Genre(Option<String>),
    /// A title was clicked.
    Open(usize),
    /// The end of the grid came into sight.
    More,
}

/// State of the Discover screen.
#[derive(Debug, Default)]
pub struct DiscoverModel {
    catalogs: Vec<Catalog>,
    kind: Option<ContentType>,
    catalog: Option<usize>,
    genre: Option<String>,
    titles: Titles,
    next_page: bool,
    loading_more: bool,
}

impl DiscoverModel {
    /// The addons changed. Keeps the picked catalog when it is still there; otherwise
    /// picks the first one. Returns the query to start when the pick changed.
    pub fn set_addons(&mut self, view: &AddonsView) -> Action {
        let picked = self
            .selected()
            .map(|c| (c.provider.clone(), c.id.clone(), c.content_type.clone()));
        self.catalogs = catalogs(view);
        let kept = picked.and_then(|(provider, id, kind)| {
            self.catalogs
                .iter()
                .position(|c| c.provider == provider && c.id == id && c.content_type == kind)
        });
        match kept {
            Some(at) => {
                self.catalog = Some(at);
                Action::None
            }
            None => {
                self.catalog = None;
                self.kind = None;
                let first = self.catalogs.first().map(|c| c.content_type.clone());
                match first {
                    Some(kind) => self.pick_kind(kind),
                    None => {
                        self.titles = Titles::Idle;
                        Action::None
                    }
                }
            }
        }
    }

    /// The kinds the catalogs list, in the order they first appear.
    pub fn kinds(&self) -> Vec<&ContentType> {
        let mut kinds: Vec<&ContentType> = Vec::new();
        for catalog in &self.catalogs {
            if !kinds.contains(&&catalog.content_type) {
                kinds.push(&catalog.content_type);
            }
        }
        kinds
    }

    /// The picked kind.
    pub fn kind(&self) -> Option<&ContentType> {
        self.kind.as_ref()
    }

    /// The catalogs of the picked kind, with their index among all catalogs.
    pub fn kind_catalogs(&self) -> Vec<(usize, &Catalog)> {
        self.catalogs
            .iter()
            .enumerate()
            .filter(|(_, c)| Some(&c.content_type) == self.kind.as_ref())
            .collect()
    }

    /// The picked catalog.
    pub fn selected(&self) -> Option<&Catalog> {
        self.catalog.and_then(|at| self.catalogs.get(at))
    }

    /// The picked catalog's index among all catalogs.
    pub fn selected_index(&self) -> Option<usize> {
        self.catalog
    }

    /// The picked genre; `None` is "All".
    pub fn genre(&self) -> Option<&str> {
        self.genre.as_deref()
    }

    /// The titles so far.
    pub fn titles(&self) -> &Titles {
        &self.titles
    }

    /// The catalog has a next page.
    pub fn has_more(&self) -> bool {
        self.next_page
    }

    /// A next page is on its way.
    pub fn loading_more(&self) -> bool {
        self.loading_more
    }

    /// The titles from `start`, at most `count`.
    pub fn cards(&self, start: usize, count: usize) -> &[Card] {
        match &self.titles {
            Titles::Ready(cards) => {
                let end = start.saturating_add(count).min(cards.len());
                cards.get(start..end).unwrap_or_default()
            }
            _ => &[],
        }
    }

    /// The page as lines for a grid of `columns`.
    pub fn lines(&self, columns: usize) -> Vec<Line> {
        let mut lines = vec![Line::Header];
        if let Titles::Ready(cards) = &self.titles {
            lines.extend((0..cards.len()).step_by(columns.max(1)).map(Line::Cards));
        }
        lines.push(Line::Footer);
        lines
    }

    /// Takes a new snapshot of the picked catalog. Returns true when it changed.
    pub fn apply(&mut self, view: &ShelfView) -> bool {
        let titles = match &view.state {
            Loadable::Idle | Loadable::Loading => Titles::Loading,
            Loadable::Failed(error) => Titles::Failed(error.message.clone()),
            Loadable::Ready(items) => Titles::Ready(
                items
                    .iter()
                    .map(|item| Card {
                        media: item.media.clone(),
                        title: item.title.clone(),
                        year: item.year_text.clone(),
                        poster: item.poster.clone(),
                    })
                    .collect(),
            ),
        };
        let next_page = view.next_skip.is_some();
        let changed = titles != self.titles
            || next_page != self.next_page
            || view.loading_more != self.loading_more;
        self.titles = titles;
        self.next_page = next_page;
        self.loading_more = view.loading_more;
        changed
    }

    /// Answers a user input.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::Kind(kind) => {
                if self.kind.as_ref() == Some(&kind) {
                    return Action::None;
                }
                self.pick_kind(kind)
            }
            Msg::Catalog(at) => {
                if self.catalog == Some(at) || self.catalogs.get(at).is_none() {
                    return Action::None;
                }
                self.pick_catalog(at)
            }
            Msg::Genre(genre) => {
                if self.genre == genre {
                    return Action::None;
                }
                let required = self.selected().is_some_and(|c| c.genre_required);
                if genre.is_none() && required {
                    return Action::None;
                }
                self.genre = genre;
                self.query()
            }
            Msg::Open(index) => match &self.titles {
                Titles::Ready(cards) => cards.get(index).map_or(Action::None, |card| {
                    Action::Navigate(Route::Detail(card.media.clone()))
                }),
                _ => Action::None,
            },
            Msg::More => {
                if !self.next_page || self.loading_more || !matches!(self.titles, Titles::Ready(_))
                {
                    return Action::None;
                }
                // Asked once, even if the end is reported again before the page comes.
                self.loading_more = true;
                Action::DiscoverMore
            }
        }
    }

    fn pick_kind(&mut self, kind: ContentType) -> Action {
        let first = self.catalogs.iter().position(|c| c.content_type == kind);
        self.kind = Some(kind);
        match first {
            Some(at) => self.pick_catalog(at),
            None => Action::None,
        }
    }

    fn pick_catalog(&mut self, at: usize) -> Action {
        self.catalog = Some(at);
        let catalog = self.catalogs.get(at);
        self.kind = catalog.map(|c| c.content_type.clone());
        // A catalog that needs a genre starts with its first one.
        self.genre = catalog
            .filter(|c| c.genre_required)
            .and_then(|c| c.genres.first().cloned());
        self.query()
    }

    /// The picked catalog asked for again from its first page ("Try again", reload).
    pub fn requery(&mut self) -> Action {
        self.query()
    }

    /// The query for the picked catalog and genre, from its first page.
    fn query(&mut self) -> Action {
        let Some(catalog) = self.selected() else {
            return Action::None;
        };
        let action = Action::DiscoverQuery {
            provider: catalog.provider.clone(),
            content_type: catalog.content_type.clone(),
            catalog_id: catalog.id.clone(),
            extras: Extras {
                genre: self.genre.clone(),
                ..Extras::default()
            },
        };
        self.titles = Titles::Loading;
        self.next_page = false;
        self.loading_more = false;
        action
    }
}

/// The catalogs of the enabled addons that can be browsed: those that need nothing, and
/// those that need only a genre from a list.
fn catalogs(view: &AddonsView) -> Vec<Catalog> {
    let mut found = Vec::new();
    for addon in view.providers.iter().filter(|a| a.enabled) {
        for catalog in &addon.catalogs {
            let genre = catalog.extras.iter().find(|e| e.name == "genre");
            let genres = genre.map(|g| g.options.clone()).unwrap_or_default();
            let genre_required = genre.is_some_and(|g| g.required);
            let browsable = match catalog.role {
                CatalogRole::Feed | CatalogRole::Searchable => true,
                CatalogRole::NeedsInput => {
                    let others_required = catalog
                        .extras
                        .iter()
                        .any(|e| e.required && e.name != "genre");
                    !others_required && !genres.is_empty()
                }
                _ => false,
            };
            if browsable {
                found.push(Catalog {
                    provider: addon.id.clone(),
                    addon: addon.name.clone(),
                    id: catalog.catalog_id.clone(),
                    name: catalog.name.clone(),
                    content_type: catalog.content_type.clone(),
                    genres,
                    genre_required,
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use duckly::model::{CatalogDescriptor, ExtraDef, MediaPreview};
    use duckly::protocol::{AddonView, HealthState, HealthView};

    use super::*;

    fn addon(catalogs: Vec<CatalogDescriptor>) -> AddonsView {
        AddonsView {
            providers: vec![AddonView {
                id: ProviderId::new("p"),
                name: "Meta".to_owned(),
                version: "1.0.0".to_owned(),
                enabled: true,
                position: 0,
                local: false,
                scopes: None,
                send_video_hash: false,
                health: HealthView {
                    state: HealthState::Healthy,
                    success_percent: 100,
                    latency: Duration::from_millis(100),
                    last_failure: None,
                },
                description: None,
                logo: None,
                resources: Vec::new(),
                types: Vec::new(),
                catalogs,
                configurable: false,
                configuration_required: false,
                configure_url: None,
            }],
            overlap: Vec::new(),
        }
    }

    fn genres(required: bool) -> ExtraDef {
        let mut genre = if required {
            ExtraDef::mandatory("genre")
        } else {
            ExtraDef::optional("genre")
        };
        genre.options = vec!["Action".to_owned(), "Drama".to_owned()];
        genre
    }

    fn view() -> AddonsView {
        addon(vec![
            CatalogDescriptor::new("top", ContentType::movie(), "Popular", vec![genres(false)]),
            CatalogDescriptor::new("top", ContentType::series(), "Popular", Vec::new()),
            CatalogDescriptor::new(
                "by-genre",
                ContentType::series(),
                "By genre",
                vec![genres(true)],
            ),
            CatalogDescriptor::new(
                "search",
                ContentType::movie(),
                "Search",
                vec![ExtraDef::mandatory("search")],
            ),
        ])
    }

    fn query(model: &mut DiscoverModel, msg: Msg) -> Option<(String, String, Option<String>)> {
        match model.update(msg) {
            Action::DiscoverQuery {
                content_type,
                catalog_id,
                extras,
                ..
            } => Some((content_type.0, catalog_id, extras.genre)),
            _ => None,
        }
    }

    #[test]
    fn browsable_catalogs_are_offered_by_kind_and_the_first_is_picked() {
        let mut model = DiscoverModel::default();
        let first = model.set_addons(&view());
        assert!(
            matches!(first, Action::DiscoverQuery { ref catalog_id, .. } if catalog_id == "top")
        );
        assert_eq!(
            model.kinds(),
            [&ContentType::movie(), &ContentType::series()]
        );
        assert_eq!(
            model.kind_catalogs().len(),
            1,
            "the search-only catalog is left out"
        );
        assert_eq!(
            query(&mut model, Msg::Kind(ContentType::series())),
            Some(("series".to_owned(), "top".to_owned(), None))
        );
        assert_eq!(model.kind_catalogs().len(), 2);
        // A catalog that needs a genre starts with its first, and keeps one.
        assert_eq!(
            query(&mut model, Msg::Catalog(2)),
            Some((
                "series".to_owned(),
                "by-genre".to_owned(),
                Some("Action".to_owned())
            ))
        );
        assert_eq!(model.update(Msg::Genre(None)), Action::None);
        assert_eq!(
            query(&mut model, Msg::Genre(Some("Drama".to_owned()))),
            Some((
                "series".to_owned(),
                "by-genre".to_owned(),
                Some("Drama".to_owned())
            ))
        );
        // New addons keep the pick.
        assert_eq!(model.set_addons(&view()), Action::None);
        assert_eq!(model.selected().map(|c| c.id.as_str()), Some("by-genre"));
    }

    #[test]
    fn the_grid_asks_for_the_next_page_once() {
        let mut model = DiscoverModel::default();
        model.set_addons(&view());
        let preview = |id: &str| MediaPreview {
            media: MediaRef::new(ContentType::movie(), id),
            title: id.to_owned(),
            poster: None,
            poster_shape: None,
            year_text: None,
            provider: ProviderId::new("p"),
        };
        let shelf = ShelfView {
            title: "Popular".to_owned(),
            content_type: ContentType::movie(),
            provider: ProviderId::new("p"),
            state: Loadable::Ready((0..10).map(|i| preview(&i.to_string())).collect()),
            next_skip: Some(10),
            loading_more: false,
        };
        assert!(model.apply(&shelf));
        assert_eq!(
            model.lines(4),
            [
                Line::Header,
                Line::Cards(0),
                Line::Cards(4),
                Line::Cards(8),
                Line::Footer
            ]
        );
        assert_eq!(model.cards(8, 4).len(), 2);
        assert_eq!(model.update(Msg::More), Action::DiscoverMore);
        assert_eq!(model.update(Msg::More), Action::None, "asked once");
        assert!(matches!(
            model.update(Msg::Open(3)),
            Action::Navigate(Route::Detail(_))
        ));
    }
}
