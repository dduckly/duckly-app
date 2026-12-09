//! Presentation model of the addons screen: the grid of installed addons and the page
//! of one addon (design screens 03 and 04). Pure.
//!
//! Installing is two steps (spec section 5.1): the manifest is fetched and shown in a
//! preview, and only an explicit Confirm installs it.

use duckly::model::{CatalogRole, ProviderId, ResourceKind, Url};
use duckly::protocol::{AddonsView, Command, HealthState, InstallPreview, OverlapWarning};

use crate::action::Action;

/// One installed addon, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonRow {
    /// Engine id.
    pub id: ProviderId,
    /// Display name.
    pub name: String,
    /// Version text.
    pub version: String,
    /// Switched on.
    pub enabled: bool,
    /// Runs on the user's machine or LAN.
    pub local: bool,
    /// How it is doing.
    pub health: HealthState,
    /// Recent success rate in percent.
    pub success_percent: u8,
    /// Smoothed latency in milliseconds.
    pub latency_ms: u64,
    /// Resources it may receive requests for; `None` is all.
    pub scopes: Option<Vec<ResourceKind>>,
    /// May receive the video file hash (subtitle matching).
    pub send_video_hash: bool,
    /// Short description from the manifest.
    pub description: Option<String>,
    /// Logo address; the image itself comes from the engine.
    pub logo: Option<Url>,
    /// What it serves, in manifest order.
    pub resources: Vec<ResourceKind>,
    /// Content types it handles, as people say them: `Movies`, `Series`.
    pub types: Vec<String>,
    /// Its catalogs that are rows on Home: `Popular · Movies`.
    pub home_rows: Vec<String>,
    /// Its settings page, if it has one.
    pub configure: Configure,
}

/// An addon's settings page (a Stremio `/configure` page, opened in the browser).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Configure {
    /// No settings page.
    #[default]
    None,
    /// Has one; it works without it.
    Optional(Url),
    /// Does not work until it is set up there.
    Required(Url),
}

/// Longest description a card shows; the page shows all of it.
const CARD_DESCRIPTION: usize = 140;

impl AddonRow {
    /// The description for a card: at most [`CARD_DESCRIPTION`] characters, cut at a
    /// word with "…", so every card in the grid has the same height.
    pub fn short_description(&self) -> Option<String> {
        let text = self.description.as_deref()?;
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() <= CARD_DESCRIPTION {
            return Some(text);
        }
        let cut: String = text.chars().take(CARD_DESCRIPTION).collect();
        let cut = match cut.rfind(' ') {
            Some(space) if space > CARD_DESCRIPTION / 2 => &cut[..space],
            _ => cut.as_str(),
        };
        let cut = cut.trim_end_matches([',', '.', ';', ':', '-', ' ']);
        Some(format!("{cut}…"))
    }

    /// What it serves, as the card writes it: `Catalogs`, `Streams`, …
    pub fn provides(&self) -> Vec<String> {
        self.resources.iter().map(resource_label).collect()
    }

    /// True when it serves `kind`.
    pub fn serves(&self, kind: &ResourceKind) -> bool {
        self.resources.contains(kind)
    }

    /// True when the addon may receive requests for `kind`.
    pub fn allows(&self, kind: &ResourceKind) -> bool {
        self.scopes
            .as_ref()
            .is_none_or(|scopes| scopes.contains(kind))
    }
}

/// A resource as a card or a pill writes it.
pub fn resource_label(kind: &ResourceKind) -> String {
    match kind {
        ResourceKind::Catalog => "Catalogs".to_owned(),
        ResourceKind::Meta => "Details".to_owned(),
        ResourceKind::Stream => "Streams".to_owned(),
        ResourceKind::Subtitles => "Subtitles".to_owned(),
        ResourceKind::AddonCatalog => "Addon lists".to_owned(),
        ResourceKind::Unknown(name) => name.clone(),
    }
}

/// "Alpha and Beta both serve movie streams for ids starting with tt. …"
fn overlap_text(warning: &OverlapWarning, rows: &[AddonRow]) -> String {
    let names: Vec<String> = warning
        .providers
        .iter()
        .map(|id| {
            rows.iter()
                .find(|row| &row.id == id)
                .map_or_else(|| id.to_string(), |row| row.name.clone())
        })
        .collect();
    let who = match names.as_slice() {
        [one, two] => format!("{one} and {two} both serve"),
        _ => format!("{} all serve", names.join(", ")),
    };
    let ids = if warning.prefix == "*" {
        String::new()
    } else {
        format!(" for ids starting with {}", warning.prefix)
    };
    format!(
        "{who} {} streams{ids}. Switching one off avoids duplicate results.",
        warning.content_type
    )
}

/// The resources a user can allow or block per addon (decision 030 in the engine).
pub fn scope_kinds() -> [ResourceKind; 4] {
    [
        ResourceKind::Catalog,
        ResourceKind::Meta,
        ResourceKind::Stream,
        ResourceKind::Subtitles,
    ]
}

/// Display name of a scope.
pub fn scope_label(kind: &ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Catalog => "Catalogs",
        ResourceKind::Meta => "Details",
        ResourceKind::Stream => "Streams",
        ResourceKind::Subtitles => "Subtitles",
        _ => "Other",
    }
}

/// `current` with `kind` switched. Allowing everything again gives `None`.
fn toggled(current: Option<&[ResourceKind]>, kind: ResourceKind) -> Option<Vec<ResourceKind>> {
    let all = scope_kinds();
    let mut list: Vec<ResourceKind> = current.map_or_else(|| all.to_vec(), <[_]>::to_vec);
    match list.iter().position(|item| *item == kind) {
        Some(index) => {
            list.remove(index);
        }
        None => list.push(kind),
    }
    if list.len() == all.len() && all.iter().all(|item| list.contains(item)) {
        return None;
    }
    list.sort_by_key(|item| all.iter().position(|a| a == item).unwrap_or(all.len()));
    Some(list)
}

/// Where the install flow is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Install {
    /// Nothing going on.
    #[default]
    Idle,
    /// The manifest is being fetched.
    Fetching,
    /// The user decides.
    Preview(Box<InstallPreview>),
    /// Confirmed; the engine installs it.
    Installing(Box<InstallPreview>),
    /// Something went wrong; the text is shown under the field.
    Failed(String),
    /// Installed; carries the addon name.
    Installed(String),
}

/// Which addons the grid shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    /// Every installed addon.
    #[default]
    All,
    /// Serves catalogs (Home rows, search).
    Catalogs,
    /// Serves streams.
    Streams,
    /// Serves subtitles.
    Subtitles,
    /// Switched off.
    Off,
}

impl Filter {
    /// The pills, in order: the design's four, plus the switched-off ones.
    pub const ALL: [Filter; 5] = [
        Filter::All,
        Filter::Catalogs,
        Filter::Streams,
        Filter::Subtitles,
        Filter::Off,
    ];

    /// Pill text.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Catalogs => "Catalogs",
            Self::Streams => "Streams",
            Self::Subtitles => "Subtitles",
            Self::Off => "Off",
        }
    }

    fn keeps(self, row: &AddonRow) -> bool {
        match self {
            Self::All => true,
            Self::Catalogs => row.serves(&ResourceKind::Catalog),
            Self::Streams => row.serves(&ResourceKind::Stream),
            Self::Subtitles => row.serves(&ResourceKind::Subtitles),
            Self::Off => !row.enabled,
        }
    }
}

/// User input and async answers on the addons screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// The URL field changed.
    UrlChanged(String),
    /// The "local addon" switch was clicked.
    ToggleLocal,
    /// Install was clicked or Enter pressed.
    Submit,
    /// The engine answered the manifest fetch.
    PreviewArrived(Result<InstallPreview, String>),
    /// Confirm in the preview.
    Confirm,
    /// Cancel in the preview.
    Cancel,
    /// The engine answered the confirmed install.
    Installed(Result<(), String>),
    /// On/Off of a row.
    ToggleEnabled(usize),
    /// Remove of a row was clicked: ask first.
    AskRemove(usize),
    /// The user confirmed the removal.
    ConfirmRemove,
    /// The user kept the addon.
    CancelRemove,
    /// A card was clicked: open that addon's page.
    Open(usize),
    /// Back to the grid ("← Addons", Esc).
    Close,
    /// Fetch the manifest of a row again.
    Refresh(usize),
    /// Allow or block one resource for a row.
    ToggleScope(usize, ResourceKind),
    /// Allow or stop sending the video file hash to a row.
    ToggleHash(usize),
    /// Give a row a higher priority (towards the top).
    MoveUp(usize),
    /// Give a row a lower priority.
    MoveDown(usize),
    /// Open a row's settings page in the browser.
    Configure(usize),
    /// A filter pill was clicked.
    Filter(Filter),
}

/// State of the addons screen.
#[derive(Debug, Default)]
pub struct AddonsModel {
    /// A list from the engine has arrived. Before that, "no addons" would be a lie.
    loaded: bool,
    rows: Vec<AddonRow>,
    url: String,
    local: bool,
    install: Install,
    removing: Option<ProviderId>,
    expanded: Option<ProviderId>,
    /// Engine hints that several enabled addons serve the same streams.
    overlap: Vec<String>,
    /// Which addons the grid shows.
    filter: Filter,
}

impl AddonsModel {
    /// Takes a new snapshot from the engine. The install flow is left alone.
    /// Returns false when nothing visible changed, so the view can skip a redraw.
    pub fn apply(&mut self, view: &AddonsView) -> bool {
        let first = !self.loaded;
        self.loaded = true;
        let before = (
            self.rows.clone(),
            self.removing.clone(),
            self.expanded.clone(),
            self.overlap.clone(),
        );
        self.rows = view
            .providers
            .iter()
            .map(|addon| AddonRow {
                id: addon.id.clone(),
                name: addon.name.clone(),
                version: addon.version.clone(),
                enabled: addon.enabled,
                local: addon.local,
                health: addon.health.state,
                success_percent: addon.health.success_percent,
                latency_ms: u64::try_from(addon.health.latency.as_millis()).unwrap_or(u64::MAX),
                scopes: addon.scopes.clone(),
                send_video_hash: addon.send_video_hash,
                description: addon
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned),
                logo: addon.logo.clone(),
                resources: addon.resources.clone(),
                types: addon
                    .types
                    .iter()
                    .map(|kind| crate::screens::home::type_label(kind.as_str()))
                    .collect(),
                home_rows: addon
                    .catalogs
                    .iter()
                    .filter(|catalog| {
                        matches!(catalog.role, CatalogRole::Feed | CatalogRole::Searchable)
                    })
                    .map(|catalog| {
                        format!(
                            "{} · {}",
                            catalog.name,
                            crate::screens::home::type_label(catalog.content_type.as_str())
                        )
                    })
                    .collect(),
                configure: match (&addon.configure_url, addon.configuration_required) {
                    (Some(url), true) => Configure::Required(url.clone()),
                    (Some(url), false) => Configure::Optional(url.clone()),
                    (None, _) => Configure::None,
                },
            })
            .collect();
        let still_there = |id: &ProviderId| self.rows.iter().any(|row| &row.id == id);
        if !self.removing.as_ref().is_some_and(still_there) {
            self.removing = None;
        }
        if !self.expanded.as_ref().is_some_and(still_there) {
            self.expanded = None;
        }
        self.overlap = view
            .overlap
            .iter()
            .map(|warning| overlap_text(warning, &self.rows))
            .collect();
        first
            || before.0 != self.rows
            || before.1 != self.removing
            || before.2 != self.expanded
            || before.3 != self.overlap
    }

    /// Installed addons in priority order.
    pub fn rows(&self) -> &[AddonRow] {
        &self.rows
    }

    /// The rows the grid shows, each with its index in `rows`, which messages carry.
    pub fn shown(&self) -> Vec<(usize, &AddonRow)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| self.filter.keeps(row))
            .collect()
    }

    /// The selected filter.
    pub fn filter(&self) -> Filter {
        self.filter
    }

    /// True once the engine has sent the list.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// True on the first run: the engine answered and nothing is installed.
    pub fn is_empty(&self) -> bool {
        self.loaded && self.rows.is_empty()
    }

    /// The URL as typed.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The "local addon" switch.
    pub fn local(&self) -> bool {
        self.local
    }

    /// Where the install flow is.
    pub fn install(&self) -> &Install {
        &self.install
    }

    /// The addon waiting for "really remove?".
    pub fn removing(&self) -> Option<&ProviderId> {
        self.removing.as_ref()
    }

    /// "These addons serve the same streams" hints, ready to show.
    pub fn overlap(&self) -> &[String] {
        &self.overlap
    }

    /// The addon whose page is open, with its index in `rows`.
    pub fn opened(&self) -> Option<(usize, &AddonRow)> {
        let id = self.expanded.as_ref()?;
        self.rows.iter().enumerate().find(|(_, row)| &row.id == id)
    }

    /// How many addons a filter pill keeps.
    pub fn count(&self, filter: Filter) -> usize {
        self.rows.iter().filter(|row| filter.keeps(row)).count()
    }

    /// True while the engine works on an install; the form is locked.
    pub fn busy(&self) -> bool {
        matches!(self.install, Install::Fetching | Install::Installing(_))
    }

    /// Answers a user input or an async answer.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::UrlChanged(text) => {
                self.url = text;
                if matches!(self.install, Install::Failed(_) | Install::Installed(_)) {
                    self.install = Install::Idle;
                }
                Action::None
            }
            Msg::ToggleLocal => {
                if !self.busy() {
                    self.local = !self.local;
                }
                Action::None
            }
            Msg::Submit => self.submit(),
            Msg::PreviewArrived(result) => {
                if self.install == Install::Fetching {
                    self.install = match result {
                        Ok(preview) => Install::Preview(Box::new(preview)),
                        Err(message) => Install::Failed(message),
                    };
                }
                Action::None
            }
            Msg::Confirm => match &self.install {
                Install::Preview(preview) if preview.errors.is_empty() => {
                    let preview = preview.clone();
                    self.install = Install::Installing(preview.clone());
                    Action::ConfirmInstall(*preview)
                }
                _ => Action::None,
            },
            Msg::Cancel => {
                if matches!(self.install, Install::Preview(_)) {
                    self.install = Install::Idle;
                }
                Action::None
            }
            Msg::Installed(result) => {
                if let Install::Installing(preview) = &self.install {
                    self.install = match result {
                        Ok(()) => {
                            self.url.clear();
                            Install::Installed(preview.name.clone())
                        }
                        Err(message) => Install::Failed(message),
                    };
                }
                Action::None
            }
            Msg::ToggleEnabled(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Dispatch(Command::EnableAddon(row.id.clone(), !row.enabled))
            }),
            Msg::AskRemove(index) => {
                self.removing = self.rows.get(index).map(|row| row.id.clone());
                Action::None
            }
            Msg::ConfirmRemove => self.removing.take().map_or(Action::None, |id| {
                Action::Dispatch(Command::RemoveAddon(id))
            }),
            Msg::CancelRemove => {
                self.removing = None;
                Action::None
            }
            Msg::Open(index) => {
                if let Some(row) = self.rows.get(index) {
                    self.expanded = Some(row.id.clone());
                    self.removing = None;
                }
                Action::None
            }
            Msg::Close => {
                self.expanded = None;
                self.removing = None;
                Action::None
            }
            Msg::Configure(index) => match self.rows.get(index).map(|row| &row.configure) {
                Some(Configure::Optional(url) | Configure::Required(url)) => {
                    Action::OpenLink(url.clone())
                }
                _ => Action::None,
            },
            Msg::Refresh(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Dispatch(Command::RefreshAddon(row.id.clone()))
            }),
            Msg::ToggleScope(index, kind) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Dispatch(Command::SetAddonScopes {
                    provider: row.id.clone(),
                    scopes: toggled(row.scopes.as_deref(), kind),
                })
            }),
            Msg::MoveUp(index) => match index.checked_sub(1) {
                Some(above) => self.reorder(index, above),
                None => Action::None,
            },
            Msg::MoveDown(index) => self.reorder(index, index.saturating_add(1)),
            Msg::Filter(filter) => {
                self.filter = filter;
                Action::None
            }
            Msg::ToggleHash(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Dispatch(Command::SetSendVideoHash {
                    provider: row.id.clone(),
                    allowed: !row.send_video_hash,
                })
            }),
        }
    }

    /// Swaps two rows and sends the whole new priority order.
    fn reorder(&self, from: usize, to: usize) -> Action {
        if from == to || from >= self.rows.len() || to >= self.rows.len() {
            return Action::None;
        }
        let mut order: Vec<ProviderId> = self.rows.iter().map(|row| row.id.clone()).collect();
        order.swap(from, to);
        Action::Dispatch(Command::ReorderAddons(order))
    }

    fn submit(&mut self) -> Action {
        if self.busy() || matches!(self.install, Install::Preview(_)) {
            return Action::None;
        }
        let url = self.url.trim();
        if url.is_empty() {
            self.install = Install::Failed("Enter the address of an addon manifest.".to_owned());
            return Action::None;
        }
        let url = web_address(url, self.local);
        self.install = Install::Fetching;
        Action::Install {
            url,
            local: self.local,
        }
    }
}

/// Install links shared as `stremio:` addresses point at the same manifest over the web:
/// https, or http for an addon on this computer or the LAN. Anything else stays as typed.
fn web_address(url: &str, local: bool) -> String {
    match url.strip_prefix("stremio:") {
        Some(rest) if rest.starts_with("//") => {
            let scheme = if local { "http:" } else { "https:" };
            format!("{scheme}{rest}")
        }
        _ => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use duckly::model::{CatalogDescriptor, ContentType, ExtraDef};
    use duckly::protocol::{AddonView, HealthView};

    use super::*;

    fn addon(name: &str, enabled: bool) -> AddonView {
        AddonView {
            id: ProviderId::new(format!("id:{name}")),
            name: name.to_owned(),
            version: "1.2.3".to_owned(),
            enabled,
            position: 0,
            local: true,
            scopes: None,
            send_video_hash: false,
            health: HealthView {
                state: HealthState::Degraded,
                success_percent: 80,
                latency: Duration::from_millis(250),
                last_failure: None,
            },
            description: None,
            logo: None,
            resources: Vec::new(),
            types: Vec::new(),
            catalogs: Vec::new(),
            configurable: false,
            configuration_required: false,
            configure_url: None,
        }
    }

    #[test]
    fn the_filter_keeps_indexes_into_all_rows() {
        let mut streams = addon("B", true);
        streams.resources = vec![ResourceKind::Stream];
        let mut catalogs = addon("C", false);
        catalogs.resources = vec![ResourceKind::Catalog, ResourceKind::Meta];
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("A", true), streams, catalogs]));
        assert_eq!(model.shown().len(), 3);
        let names = |model: &AddonsModel| -> Vec<(usize, String)> {
            model
                .shown()
                .into_iter()
                .map(|(index, row)| (index, row.name.clone()))
                .collect()
        };
        model.update(Msg::Filter(Filter::Streams));
        assert_eq!(names(&model), [(1, "B".to_owned())]);
        model.update(Msg::Filter(Filter::Catalogs));
        assert_eq!(names(&model), [(2, "C".to_owned())]);
        model.update(Msg::Filter(Filter::Off));
        assert_eq!(names(&model), [(2, "C".to_owned())]);
        assert_eq!(model.filter(), Filter::Off);
        assert_eq!(Filter::ALL.map(Filter::label)[3], "Subtitles");
    }

    #[test]
    fn details_come_from_the_manifest() {
        let mut full = addon("A", true);
        full.description = Some("  Movies and series  ".to_owned());
        full.resources = vec![ResourceKind::Catalog, ResourceKind::Stream];
        full.catalogs = vec![
            CatalogDescriptor::new("top", ContentType::movie(), "Popular", Vec::new()),
            CatalogDescriptor::new(
                "find",
                ContentType::series(),
                "Search",
                vec![ExtraDef::mandatory("search")],
            ),
        ];
        full.configurable = true;
        full.configuration_required = true;
        full.configure_url = Url::parse("https://addon.invalid/configure").ok();
        let mut model = AddonsModel::default();
        model.apply(&view(vec![full, addon("B", true)]));
        let row = &model.rows()[0];
        assert_eq!(row.description.as_deref(), Some("Movies and series"));
        assert_eq!(row.provides(), ["Catalogs", "Streams"]);
        assert_eq!(row.home_rows, ["Popular · Movies"]);
        assert!(matches!(row.configure, Configure::Required(_)));
        assert_eq!(model.rows()[1].configure, Configure::None);
        let page = Url::parse("https://addon.invalid/configure").unwrap();
        assert_eq!(model.update(Msg::Configure(0)), Action::OpenLink(page));
        assert_eq!(model.update(Msg::Configure(1)), Action::None);
    }

    fn view(addons: Vec<AddonView>) -> AddonsView {
        AddonsView {
            providers: addons,
            overlap: Vec::new(),
        }
    }

    fn preview(errors: Vec<String>) -> InstallPreview {
        InstallPreview {
            preview_id: 7,
            provider: ProviderId::new("id:new"),
            name: "New".to_owned(),
            version: "0.1.0".to_owned(),
            domain: "addon.test".to_owned(),
            resources: vec!["stream".to_owned()],
            types: vec!["movie".to_owned()],
            errors,
            warnings: Vec::new(),
        }
    }

    fn typed(url: &str) -> AddonsModel {
        let mut model = AddonsModel::default();
        model.update(Msg::UrlChanged(url.to_owned()));
        model
    }

    fn previewing(errors: Vec<String>) -> AddonsModel {
        let mut model = typed("https://addon.test/manifest.json");
        model.update(Msg::Submit);
        model.update(Msg::PreviewArrived(Ok(preview(errors))));
        model
    }

    #[test]
    fn nothing_installed_is_the_first_run_once_the_engine_answered() {
        let mut model = AddonsModel::default();
        assert!(!model.is_empty());
        assert!(!model.is_loaded());
        assert!(model.apply(&view(Vec::new())));
        assert!(model.is_empty());
    }

    #[test]
    fn an_addon_becomes_a_row() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        let row = &model.rows()[0];
        assert_eq!(row.name, "one");
        assert_eq!(row.health, HealthState::Degraded);
        assert_eq!(row.latency_ms, 250);
        assert!(row.local && row.enabled);
    }

    #[test]
    fn submit_asks_for_a_preview_with_the_trimmed_url() {
        let mut model = typed("  https://addon.test/manifest.json ");
        model.update(Msg::ToggleLocal);
        let action = model.update(Msg::Submit);
        assert_eq!(
            action,
            Action::Install {
                url: "https://addon.test/manifest.json".to_owned(),
                local: true,
            }
        );
        assert!(model.busy());
    }

    #[test]
    fn stremio_links_become_web_addresses() {
        let mut model = typed("stremio://addon.test/manifest.json");
        assert_eq!(
            model.update(Msg::Submit),
            Action::Install {
                url: "https://addon.test/manifest.json".to_owned(),
                local: false,
            }
        );
        let mut local = typed("stremio://192.168.1.5:7000/manifest.json");
        local.update(Msg::ToggleLocal);
        assert_eq!(
            local.update(Msg::Submit),
            Action::Install {
                url: "http://192.168.1.5:7000/manifest.json".to_owned(),
                local: true,
            }
        );
        assert_eq!(web_address("stremio:odd", false), "stremio:odd");
    }

    #[test]
    fn an_empty_url_is_not_sent() {
        let mut model = typed("   ");
        assert_eq!(model.update(Msg::Submit), Action::None);
        assert!(matches!(model.install(), Install::Failed(_)));
    }

    #[test]
    fn submit_twice_sends_once() {
        let mut model = typed("https://addon.test/manifest.json");
        model.update(Msg::Submit);
        assert_eq!(model.update(Msg::Submit), Action::None);
    }

    #[test]
    fn nothing_is_installed_without_confirm() {
        let model = previewing(Vec::new());
        assert!(matches!(model.install(), Install::Preview(_)));
    }

    #[test]
    fn confirm_installs_the_previewed_addon() {
        let mut model = previewing(Vec::new());
        assert_eq!(
            model.update(Msg::Confirm),
            Action::ConfirmInstall(preview(Vec::new()))
        );
        assert!(model.busy());
        model.update(Msg::Installed(Ok(())));
        assert_eq!(model.install(), &Install::Installed("New".to_owned()));
        assert_eq!(model.url(), "");
    }

    #[test]
    fn a_preview_with_errors_cannot_be_confirmed() {
        let mut model = previewing(vec!["no resources".to_owned()]);
        assert_eq!(model.update(Msg::Confirm), Action::None);
        assert!(matches!(model.install(), Install::Preview(_)));
    }

    #[test]
    fn cancel_closes_the_preview_and_keeps_the_url() {
        let mut model = previewing(Vec::new());
        model.update(Msg::Cancel);
        assert_eq!(model.install(), &Install::Idle);
        assert_eq!(model.url(), "https://addon.test/manifest.json");
    }

    #[test]
    fn a_failed_fetch_shows_the_message_until_the_url_changes() {
        let mut model = typed("https://addon.test/manifest.json");
        model.update(Msg::Submit);
        model.update(Msg::PreviewArrived(Err("not a manifest".to_owned())));
        assert_eq!(
            model.install(),
            &Install::Failed("not a manifest".to_owned())
        );
        model.update(Msg::UrlChanged("https://addon.test/other.json".to_owned()));
        assert_eq!(model.install(), &Install::Idle);
    }

    #[test]
    fn a_late_preview_after_cancel_is_ignored() {
        let mut model = previewing(Vec::new());
        model.update(Msg::Cancel);
        model.update(Msg::PreviewArrived(Ok(preview(Vec::new()))));
        assert_eq!(model.install(), &Install::Idle);
    }

    #[test]
    fn toggle_sends_the_opposite_state() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(
            model.update(Msg::ToggleEnabled(0)),
            Action::Dispatch(Command::EnableAddon(ProviderId::new("id:one"), false))
        );
        assert_eq!(model.update(Msg::ToggleEnabled(9)), Action::None);
    }

    #[test]
    fn remove_asks_first() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(model.update(Msg::AskRemove(0)), Action::None);
        assert_eq!(model.removing(), Some(&ProviderId::new("id:one")));
        assert_eq!(
            model.update(Msg::ConfirmRemove),
            Action::Dispatch(Command::RemoveAddon(ProviderId::new("id:one")))
        );
        assert_eq!(model.removing(), None);
    }

    #[test]
    fn keeping_an_addon_sends_nothing() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        model.update(Msg::AskRemove(0));
        model.update(Msg::CancelRemove);
        assert_eq!(model.update(Msg::ConfirmRemove), Action::None);
    }

    #[test]
    fn overlapping_addons_are_named() {
        let mut model = AddonsModel::default();
        model.apply(&AddonsView {
            providers: vec![addon("Alpha", true), addon("Beta", true)],
            overlap: vec![OverlapWarning {
                content_type: "movie".to_owned(),
                prefix: "tt".to_owned(),
                providers: vec![ProviderId::new("id:Alpha"), ProviderId::new("id:Beta")],
            }],
        });
        assert_eq!(
            model.overlap(),
            [
                "Alpha and Beta both serve movie streams for ids starting with tt. \
              Switching one off avoids duplicate results."
            ]
        );
    }

    #[test]
    fn a_card_opens_its_page_and_back_closes_it() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true), addon("two", false)]));
        model.update(Msg::Open(1));
        let (index, row) = model.opened().unwrap();
        assert_eq!((index, row.name.as_str()), (1, "two"));
        model.update(Msg::Close);
        assert!(model.opened().is_none());
        model.update(Msg::Open(9));
        assert!(model.opened().is_none());
    }

    #[test]
    fn the_page_closes_when_its_addon_is_removed() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        model.update(Msg::Open(0));
        model.apply(&view(Vec::new()));
        assert!(model.opened().is_none());
    }

    #[test]
    fn cards_cut_long_descriptions_at_a_word() {
        let mut long = addon("A", true);
        long.description = Some(format!("Streams   from {}", "torrent sites, ".repeat(20)));
        let mut model = AddonsModel::default();
        model.apply(&view(vec![long, addon("B", true)]));
        let short = model.rows()[0].short_description().unwrap();
        assert!(short.starts_with("Streams from torrent"));
        assert!(short.ends_with("sites…"), "{short}");
        assert!(short.chars().count() <= CARD_DESCRIPTION + 1);
        assert_eq!(model.rows()[1].short_description(), None);
    }

    #[test]
    fn pills_count_what_they_keep() {
        let mut streams = addon("B", true);
        streams.resources = vec![ResourceKind::Stream];
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("A", false), streams]));
        assert_eq!(model.count(Filter::All), 2);
        assert_eq!(model.count(Filter::Streams), 1);
        assert_eq!(model.count(Filter::Off), 1);
        assert_eq!(model.count(Filter::Subtitles), 0);
    }

    #[test]
    fn refresh_asks_the_engine() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(
            model.update(Msg::Refresh(0)),
            Action::Dispatch(Command::RefreshAddon(ProviderId::new("id:one")))
        );
    }

    #[test]
    fn blocking_a_scope_lists_the_rest_and_allowing_it_again_gives_none() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(
            model.update(Msg::ToggleScope(0, ResourceKind::Stream)),
            Action::Dispatch(Command::SetAddonScopes {
                provider: ProviderId::new("id:one"),
                scopes: Some(vec![
                    ResourceKind::Catalog,
                    ResourceKind::Meta,
                    ResourceKind::Subtitles
                ]),
            })
        );
        let mut narrowed = addon("one", true);
        narrowed.scopes = Some(vec![
            ResourceKind::Catalog,
            ResourceKind::Meta,
            ResourceKind::Subtitles,
        ]);
        model.apply(&view(vec![narrowed]));
        assert!(!model.rows()[0].allows(&ResourceKind::Stream));
        assert_eq!(
            model.update(Msg::ToggleScope(0, ResourceKind::Stream)),
            Action::Dispatch(Command::SetAddonScopes {
                provider: ProviderId::new("id:one"),
                scopes: None,
            })
        );
    }

    #[test]
    fn moving_sends_the_whole_new_order() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![
            addon("a", true),
            addon("b", true),
            addon("c", true),
        ]));
        let ids = |names: &[&str]| -> Vec<ProviderId> {
            names
                .iter()
                .map(|n| ProviderId::new(format!("id:{n}")))
                .collect()
        };
        assert_eq!(
            model.update(Msg::MoveUp(2)),
            Action::Dispatch(Command::ReorderAddons(ids(&["a", "c", "b"])))
        );
        assert_eq!(
            model.update(Msg::MoveDown(0)),
            Action::Dispatch(Command::ReorderAddons(ids(&["b", "a", "c"])))
        );
    }

    #[test]
    fn moving_past_the_ends_does_nothing() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("a", true), addon("b", true)]));
        assert_eq!(model.update(Msg::MoveUp(0)), Action::None);
        assert_eq!(model.update(Msg::MoveDown(1)), Action::None);
        assert_eq!(model.update(Msg::MoveDown(7)), Action::None);
    }

    #[test]
    fn the_hash_toggle_sends_the_opposite() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(
            model.update(Msg::ToggleHash(0)),
            Action::Dispatch(Command::SetSendVideoHash {
                provider: ProviderId::new("id:one"),
                allowed: true,
            })
        );
    }

    #[test]
    fn a_pending_removal_is_dropped_when_the_addon_disappears() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        model.update(Msg::AskRemove(0));
        model.apply(&view(Vec::new()));
        assert_eq!(model.removing(), None);
    }
}
